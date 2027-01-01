#if canImport(AppKit)
import AppKit
#endif
import CoreAudio
import CoreGraphics
import CryptoKit
import Darwin
import Foundation
import ExeveryDriveSupport
import IOKit
import Metal

public struct MetalLaunchPlan: Equatable {
    public let wineExecutablePath: String
    public let arguments: [String]
    public let environment: [String: String]
    public let gameModeEnabled: Bool
    public let graphicsBackend: String

    public init(
        wineExecutablePath: String,
        arguments: [String],
        environment: [String: String],
        gameModeEnabled: Bool,
        graphicsBackend: String
    ) {
        self.wineExecutablePath = wineExecutablePath
        self.arguments = arguments
        self.environment = environment
        self.gameModeEnabled = gameModeEnabled
        self.graphicsBackend = graphicsBackend
    }
}

public enum MetalRunnerPlanner {
    /// Wine's `start /exec` waits for the child and ends it when the forwarding helper
    /// times out. The running session owns the child, so hand it off without waiting,
    /// in the working directory a cold launch would use.
    public static func forwardProgramArguments(_ arguments: [String]) -> [String] {
        guard let path = arguments.first else { return [] }
        let exe = path.replacingOccurrences(of: "/", with: "\\")
        guard let drive = exe.first, drive.isASCII, drive.isLetter, exe.dropFirst().hasPrefix(":\\"),
              exe.lowercased().hasSuffix(".exe"), let slash = exe.lastIndex(of: "\\") else {
            // Keep option parsing disabled for non-standard targets.
            return ["start", "/exec"] + arguments
        }
        let directory = slash == exe.index(exe.startIndex, offsetBy: 2)
            ? String(exe[...slash]) : String(exe[..<slash])
        return ["start", "/d", directory, exe] + Array(arguments.dropFirst())
    }

    private static let unownedCleanupLock = NSLock()
    /// A census that could not be read stays unresolved for the whole run.
    nonisolated(unsafe) private static var cleanupCensusUnreadable = false
    /// Processes seen in the prefix that this runner does not own. They are never
    /// signalled, only remembered until they exit: a Wine process can outlive the
    /// wineserver by a few seconds.
    nonisolated(unsafe) private static var unownedResidualPids: Set<pid_t> = []
    public static var hasUnownedCleanupResiduals: Bool {
        unownedCleanupLock.lock(); defer { unownedCleanupLock.unlock() }
        unownedResidualPids = unownedResidualPids.filter(processExists)
        return cleanupCensusUnreadable || !unownedResidualPids.isEmpty
    }
    /// Whether every unowned residual has exited, waiting up to `timeout` for
    /// late exits. Never signals anything.
    public static func unownedCleanupSettled(within timeout: TimeInterval) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while hasUnownedCleanupResiduals {
            if Date() >= deadline { return false }
            Thread.sleep(forTimeInterval: 0.25)
        }
        return true
    }
    static func noteUnownedResiduals(_ pids: [pid_t]) {
        unownedCleanupLock.lock(); unownedResidualPids.formUnion(pids); unownedCleanupLock.unlock()
    }
    /// Alive, or alive but not ours to signal. A reused pid reads as alive and
    /// so stays unresolved, which is the safe direction.
    public static func processExists(_ pid: pid_t) -> Bool {
        kill(pid, 0) == 0 || errno == EPERM
    }
    private static func markCleanupCensusUnreadable() {
        unownedCleanupLock.lock(); cleanupCensusUnreadable = true; unownedCleanupLock.unlock()
        fputs("EXEVERY_UNOWNED_RESIDUALS reason=census_read_failed action=none\n", stderr)
    }

    /// `compatibility-recipe.json` of an instance: how its program is launched. A value of
    /// another type is left out, not an error.
    public struct CompatibilityRecipeConfig: Decodable, Equatable {
        public var targetExe: String?
        public var launchArgs: [String]?
        public var workingDir: String?
        public var renderer: String?
        public var locale: String?
        public var codepage: String?

        private enum CodingKeys: String, CodingKey {
            case targetExe, launchArgs, workingDir, renderer, locale, codepage
        }

        public init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            self.targetExe = try? c.decodeIfPresent(String.self, forKey: .targetExe)
            self.launchArgs = try? c.decodeIfPresent([String].self, forKey: .launchArgs)
            self.workingDir = try? c.decodeIfPresent(String.self, forKey: .workingDir)
            self.renderer = try? c.decodeIfPresent(String.self, forKey: .renderer)
            self.locale = try? c.decodeIfPresent(String.self, forKey: .locale)
            self.codepage = try? c.decodeIfPresent(String.self, forKey: .codepage)
        }
    }

    @discardableResult
    public static func cloneOrCopyFile(from srcPath: String, to dstPath: String) -> Bool {
        if srcPath == dstPath {
            return FileManager.default.fileExists(atPath: dstPath)
        }
        let fm = FileManager.default
        let dstURL = URL(fileURLWithPath: dstPath)
        let parentURL = dstURL.deletingLastPathComponent()
        if !fm.fileExists(atPath: parentURL.path) {
            try? fm.createDirectory(at: parentURL, withIntermediateDirectories: true)
        }
        if fm.fileExists(atPath: dstPath) {
            try? fm.setAttributes([.posixPermissions: 0o644], ofItemAtPath: dstPath)
            try? fm.removeItem(atPath: dstPath)
        }
        if Darwin.clonefile(srcPath, dstPath, 0) == 0 {
            if let attrs = try? fm.attributesOfItem(atPath: dstPath),
               let perms = attrs[.posixPermissions] as? NSNumber {
                let mode = perms.uint16Value
                if (mode & 0o200) == 0 {
                    try? fm.setAttributes([.posixPermissions: NSNumber(value: mode | 0o200)], ofItemAtPath: dstPath)
                }
            }
            return true
        }
        do {
            try fm.copyItem(atPath: srcPath, toPath: dstPath)
            if let attrs = try? fm.attributesOfItem(atPath: dstPath),
               let perms = attrs[.posixPermissions] as? NSNumber {
                let mode = perms.uint16Value
                if (mode & 0o200) == 0 {
                    try? fm.setAttributes([.posixPermissions: NSNumber(value: mode | 0o200)], ofItemAtPath: dstPath)
                }
            }
            return true
        } catch {
            return false
        }
    }

    public static func loadCompatibilityRecipe(forPrefixPath prefixPath: String) -> CompatibilityRecipeConfig? {
        guard !prefixPath.isEmpty else { return nil }
        let instanceURL = URL(fileURLWithPath: prefixPath).standardizedFileURL.deletingLastPathComponent()
        let recipeURL = instanceURL.appendingPathComponent("compatibility-recipe.json")
        guard let data = try? Data(contentsOf: recipeURL) else { return nil }
        return try? JSONDecoder().decode(CompatibilityRecipeConfig.self, from: data)
    }

    public static func posixLocaleForRecipe(locale: String?, codepage: String?) -> String? {
        if let loc = locale?.trimmingCharacters(in: .whitespacesAndNewlines), !loc.isEmpty {
            let lower = loc.lowercased().replacingOccurrences(of: "-", with: "_")
            if lower.hasPrefix("ko") { return "ko_KR.UTF-8" }
            if lower.hasPrefix("ja") || lower == "jpn" { return "ja_JP.UTF-8" }
            if lower.hasPrefix("zh_tw") || lower.hasPrefix("zh_hk") || lower == "cht" { return "zh_TW.UTF-8" }
            if lower.hasPrefix("zh") || lower == "chs" { return "zh_CN.UTF-8" }
            if lower.hasPrefix("en") { return "en_US.UTF-8" }
            return loc
        }
        if let cp = codepage?.trimmingCharacters(in: .whitespacesAndNewlines), !cp.isEmpty {
            let clean = cp.lowercased().replacingOccurrences(of: "cp", with: "")
            switch clean {
            case "949": return "ko_KR.UTF-8"
            case "932": return "ja_JP.UTF-8"
            case "936": return "zh_CN.UTF-8"
            case "950": return "zh_TW.UTF-8"
            case "1252", "437", "65001": return "en_US.UTF-8"
            default: break
            }
        }
        return nil
    }

    /// The names of the `.dll` files beside a portable program (`shared/primary-asset` and
    /// `EXEVERY_DOSDEVICES_D_TARGET`), such as the hook DLLs of a translation patch, so that
    /// `WINEDLLOVERRIDES` gets `<name>=n,b` for each.
    public static func collectLocalSideBySideDllStems(
        prefixPath: String?,
        dTargetPath: String?,
        allowDdraw: Bool
    ) -> [String] {
        let fm = FileManager.default
        var candidateDirs: [URL] = []
        if let dPath = dTargetPath?.trimmingCharacters(in: .whitespacesAndNewlines), !dPath.isEmpty {
            candidateDirs.append(URL(fileURLWithPath: dPath))
        }
        if let pPath = prefixPath?.trimmingCharacters(in: .whitespacesAndNewlines), !pPath.isEmpty {
            let instURL = URL(fileURLWithPath: pPath).standardizedFileURL.deletingLastPathComponent()
            candidateDirs.append(instURL.appendingPathComponent("shared/primary-asset"))
        }
        let systemCoreBlocked: Set<String> = [
            "kernel32", "kernelbase", "ntdll", "user32", "gdi32", "advapi32",
            "win32u", "rpcrt4", "sechost", "ucrtbase", "msvcrt", "wow64",
            "wow64win", "wow64cpu", "wow64fex"
        ]
        var stems: [String] = []
        for dirURL in candidateDirs {
            guard let items = try? fm.contentsOfDirectory(atPath: dirURL.path) else { continue }
            for item in items {
                let lower = item.lowercased()
                guard lower.hasSuffix(".dll") else { continue }
                let fullURL = dirURL.appendingPathComponent(item)
                guard let attrs = try? fm.attributesOfItem(atPath: fullURL.path),
                      let size = attrs[.size] as? UInt64,
                      size > 0 else { continue }
                let stem = String(lower.dropLast(4))
                guard !stem.isEmpty, !systemCoreBlocked.contains(stem) else { continue }
                if stem == "ddraw" && !allowDdraw { continue }
                if !stems.contains(stem) {
                    stems.append(stem)
                }
            }
        }
        return stems.sorted()
    }

    /// The launch plan: `compatibility-recipe.json` and local DLL overrides applied to the
    /// environment, then what the ARM64 + FEX engine needs.
    public static func buildLaunchPlan(
        cliArgs: [String],
        baseEnvironment: [String: String]
    ) -> MetalLaunchPlan {
        var env = baseEnvironment
        var filteredArgs = cliArgs
        if filteredArgs.first == "wine64" || filteredArgs.first == "wine" {
            filteredArgs.removeFirst()
        }
        if let targetExe = filteredArgs.first,
           targetExe.lowercased().hasSuffix(RunnerPolicy.filteredClient) {
            filteredArgs.removeAll { $0.lowercased() == RunnerPolicy.omitFlag }
        }

        if let recipe = env["WINEPREFIX"].flatMap({ loadCompatibilityRecipe(forPrefixPath: $0) }) {
            if let recipeExe = recipe.targetExe?.trimmingCharacters(in: .whitespacesAndNewlines), !recipeExe.isEmpty {
                let firstNorm = (filteredArgs.first ?? "").replacingOccurrences(of: "\\", with: "/")
                let firstLower = firstNorm.lowercased()
                let recipeNormLower = recipeExe.replacingOccurrences(of: "\\", with: "/").lowercased()
                let isUtilityOrLauncherCall = ["reg.exe", "wineboot", "winecfg", "cmd.exe", "taskmgr.exe", "uninstaller.exe"].contains(firstLower)
                    || firstLower.hasSuffix("/" + RunnerPolicy.keepClient)
                    || firstLower == RunnerPolicy.keepClient
                let alreadyMatchesTargetSubpath = firstLower == recipeNormLower
                    || firstLower.hasSuffix("/\(recipeNormLower)")
                if !isUtilityOrLauncherCall && !alreadyMatchesTargetSubpath {
                    let resolvedExe: String
                    if recipeExe.hasPrefix("C:") || recipeExe.hasPrefix("c:")
                        || recipeExe.hasPrefix("D:") || recipeExe.hasPrefix("d:")
                        || recipeExe.hasPrefix("/") {
                        resolvedExe = recipeExe
                    } else if recipeExe.lowercased().hasPrefix(RunnerPolicy.libraryPrefix) {
                        let cleanRel = recipeExe.trimmingCharacters(in: CharacterSet(charactersIn: "/\\"))
                        resolvedExe = RunnerPolicy.libraryRoot + cleanRel
                    } else {
                        let cleanRel = recipeExe.trimmingCharacters(in: CharacterSet(charactersIn: "/\\"))
                        resolvedExe = "D:/\(cleanRel)"
                    }
                    if filteredArgs.isEmpty {
                        filteredArgs = [resolvedExe]
                    } else {
                        filteredArgs[0] = resolvedExe
                    }
                }
            }
            if let recipeArgs = recipe.launchArgs, !recipeArgs.isEmpty, !filteredArgs.isEmpty {
                let firstExe = filteredArgs[0]
                filteredArgs = [firstExe] + recipeArgs
            }
            if let rend = recipe.renderer?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
               !rend.isEmpty {
                env["EXEVERY_GRAPHICS_BACKEND"] = rend
                env["CX_ACTIVE_GRAPHICS_BACKEND"] = rend
                env["CX_GRAPHICS_BACKEND"] = rend
                if rend == "cnc-ddraw" {
                    env["EXEVERY_PE32_CLASSIC"] = "1"
                }
            }
            if let posixLoc = posixLocaleForRecipe(locale: recipe.locale, codepage: recipe.codepage) {
                env["LANG"] = posixLoc
                env["LC_ALL"] = posixLoc
            }
        }

        let graphicsBackend = (env["EXEVERY_GRAPHICS_BACKEND"] ?? "dxmt").lowercased()
        let allowDdrawOverride = graphicsBackend == "cnc-ddraw"
            || (env["WINEDLLOVERRIDES"]?.lowercased().contains("ddraw=") ?? false)
        let localDllStems = collectLocalSideBySideDllStems(
            prefixPath: env["WINEPREFIX"],
            dTargetPath: env["EXEVERY_DOSDEVICES_D_TARGET"],
            allowDdraw: allowDdrawOverride
        )
        var dllOverrideTokens: [String] = (env["WINEDLLOVERRIDES"] ?? "")
            .split(separator: ";")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        for stem in localDllStems {
            let prefix = "\(stem.lowercased())="
            if !dllOverrideTokens.contains(where: { $0.lowercased().hasPrefix(prefix) }) {
                dllOverrideTokens.append("\(stem)=n,b")
            }
        }
        if !dllOverrideTokens.isEmpty {
            env["WINEDLLOVERRIDES"] = dllOverrideTokens.joined(separator: ";")
        }

        let gameModeEnabled = (env["EXEVERY_GAME_MODE"] ?? "1") == "1"
        return buildArm64FexLaunchPlan(env: env, arguments: filteredArgs, gameModeEnabled: gameModeEnabled)
    }

    /// The engine's name in `EXEVERY_HOST_ENGINE`.
    public static let hostEngineArm64Fex = "arm64-fex"

    /// Why this runner refuses the launch's `EXEVERY_HOST_ENGINE`, or nil when it
    /// is unset or `arm64-fex`. There is no other engine to fall back to, so
    /// every entry point refuses rather than guess.
    public static func hostEngineRefusal(_ environment: [String: String]) -> String? {
        guard let engine = environment["EXEVERY_HOST_ENGINE"], engine != hostEngineArm64Fex else { return nil }
        return "EXEVERY_HOST_ENGINE=\(engine) is not supported: this runner runs only the ARM64 + FEX engine (EXEVERY_HOST_ENGINE unset or \(hostEngineArm64Fex))"
    }

    /// A saved bundle path may go through "current" while another revision is selected:
    /// take the file from the selected runtime. A path of the user's own is left alone.
    static func selectedModuleHost(_ env: [String: String]) -> String? {
        guard let root = env["EXEVERY_METAL_RUNTIME_DIR"], root.hasPrefix("/"),
              let saved = env["EXEVERY_LINUX_MODULE_HOST"] else { return nil }
        let path = saved.replacingOccurrences(of: "\\", with: "/")
        let suffix = "/wine/lib/linuxhost/x86_64-windows/linuxhost.dll"
        guard path.lowercased().hasPrefix("z:/"), path.hasSuffix(suffix) else { return nil }
        let parts = path.dropLast(suffix.count).split(separator: "/")
        guard parts.count >= 4, parts[parts.count - 3] == "runtimes",
              parts[parts.count - 2] == "exevery-macos-arm64-fex-wine-v1" else { return nil }
        return URL(fileURLWithPath: root, isDirectory: true).appendingPathComponent(String(suffix.dropFirst())).path
    }

    public static func missingSelectedModuleHost(_ env: [String: String]) -> Bool {
        guard let file = selectedModuleHost(env) else { return false }
        var directory: ObjCBool = false
        return !FileManager.default.fileExists(atPath: file, isDirectory: &directory) || directory.boolValue
    }

    /// The launch plan of the ARM64 + FEX engine. Its Wine loads FEX itself
    /// (`xtajit.dll`/`xtajit64.dll`) and carries its graphics (DXMT, mtld3d) in its
    /// own tree. So nothing is written into the runtime, and loader paths inherited
    /// from the caller (`HODLL`, `WINEDLLPATH`, `DYLD_*`) are dropped.
    static func buildArm64FexLaunchPlan(env baseEnv: [String: String], arguments: [String], gameModeEnabled: Bool) -> MetalLaunchPlan {
        var env = baseEnv
        if let file = selectedModuleHost(env) {
            env["EXEVERY_LINUX_MODULE_HOST"] = "Z:" + file.replacingOccurrences(of: "/", with: "\\")
        }
        for key in ["HODLL", "HODLL64", "WINEDLLPATH", "DYLD_LIBRARY_PATH", "DYLD_FALLBACK_LIBRARY_PATH",
                    "DYLD_FALLBACK_FRAMEWORK_PATH", "DYLD_INSERT_LIBRARIES"] {
            env.removeValue(forKey: key)
        }
        if env["WINEDEBUG"]?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true {
            env["WINEDEBUG"] = "err+all"
        }
        // Chromium checks the old protection VirtualProtect reports, which the bundle's
        // ntdll gives as Windows does with this set.
        if env["WINE_SIMULATE_WRITECOPY"] == nil {
            env["WINE_SIMULATE_WRITECOPY"] = "1"
        }
        // Direct3D 12 is a tree of its own in the bundle; without this ntdll finds only a
        // placeholder, and a program that imports d3d12.dll does not start. Set here
        // because installers and programs started in a running session need it as games do.
        if env["WINE_D3D12_IMPL"] == nil, let rt = env["EXEVERY_METAL_RUNTIME_DIR"], !rt.isEmpty,
           FileManager.default.fileExists(atPath: "\(rt)/wine/lib/wine/d3d12/dxmt/aarch64-windows/d3d12.dll") {
            env["WINE_D3D12_IMPL"] = "dxmt"
        }
        for key in RunnerPolicy.removeEnvironment { env.removeValue(forKey:key) }
        var wineBin = env["EXEVERY_HOST_WINE_BIN"] ?? ""
        if wineBin.isEmpty, let rt = env["EXEVERY_METAL_RUNTIME_DIR"], !rt.isEmpty,
           FileManager.default.isExecutableFile(atPath: "\(rt)/wine/bin/wine") {
            wineBin = "\(rt)/wine/bin/wine"
        }
        if wineBin.isEmpty, env["EXEVERY_ALLOW_STUB_RUNTIME"] == "1" { wineBin = "wine" }
        // Each program is started through a link to wine.app named after it; see namedLoaderPath.
        if env["WINE_NAMED_LOADER_DIR"] == nil, let prefix = env["WINEPREFIX"], !prefix.isEmpty {
            env["WINE_NAMED_LOADER_DIR"] = "\(prefix)/.exevery-runtime-links/loaders"
        }
        return MetalLaunchPlan(
            wineExecutablePath: wineBin,
            arguments: arguments,
            environment: env,
            gameModeEnabled: gameModeEnabled,
            graphicsBackend: (env["EXEVERY_GRAPHICS_BACKEND"] ?? "mach9").lowercased()
        )
    }

    /// The loader path the primary program is started through. The Dock names an app after
    /// its bundle's folder, and the engine's loader is the signed one inside `wine.app`. So
    /// with `WINE_NAMED_LOADER_DIR` set, the program starts through `<dir>/<name>.app`, a link
    /// to that `wine.app` named after the Windows executable; Wine does the same for the
    /// processes the program starts. Anything that does not fit falls back to
    /// `wineExecutablePath`, which helpers (wineboot, the server) always use.
    public static func namedLoaderPath(plan: MetalLaunchPlan) -> String {
        let tail = "/Contents/MacOS/wine"
        guard let dir = plan.environment["WINE_NAMED_LOADER_DIR"], !dir.isEmpty,
              let first = plan.arguments.first, !plan.wineExecutablePath.isEmpty else {
            return plan.wineExecutablePath
        }
        let real = URL(fileURLWithPath: plan.wineExecutablePath).resolvingSymlinksInPath().path
        guard real.hasSuffix(".app" + tail) else { return plan.wineExecutablePath }
        let bundle = String(real.dropLast(tail.count))
        var name = first.replacingOccurrences(of: "\\", with: "/").split(separator: "/").last.map(String.init) ?? ""
        if name.lowercased().hasSuffix(".exe") { name = String(name.dropLast(4)) }
        guard !name.isEmpty, !name.hasPrefix("."), !name.contains(":"),
              name.unicodeScalars.allSatisfy({ $0.value >= 0x20 }) else { return plan.wineExecutablePath }
        let fm = FileManager.default
        try? fm.createDirectory(atPath: dir, withIntermediateDirectories: true)
        let app = "\(dir)/\(name).app"
        if (try? fm.destinationOfSymbolicLink(atPath: app)) != bundle {
            let tmp = "\(dir)/.\(name).app.\(getpid())"
            try? fm.removeItem(atPath: tmp)
            guard (try? fm.createSymbolicLink(atPath: tmp, withDestinationPath: bundle)) != nil,
                  rename(tmp, app) == 0 else {
                try? fm.removeItem(atPath: tmp)
                return plan.wineExecutablePath
            }
        }
        let loader = app + tail
        return fm.isExecutableFile(atPath: loader) ? loader : plan.wineExecutablePath
    }

    // MARK: - Microphone of Bluetooth headphones

    private static func coreAudioUInt32Property(
        objectID: AudioObjectID,
        selector: AudioObjectPropertySelector
    ) -> UInt32 {
        var address = AudioObjectPropertyAddress(
            mSelector: selector,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var value: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        let status = AudioObjectGetPropertyData(objectID, &address, 0, nil, &size, &value)
        return status == noErr ? value : 0
    }

    private static func isMacClamshellClosed() -> Bool {
        let matching = IOServiceMatching("IOPMrootDomain")
        let domain = IOServiceGetMatchingService(kIOMainPortDefault, matching)
        guard domain != 0 else { return false }
        defer { IOObjectRelease(domain) }
        guard let prop = IORegistryEntryCreateCFProperty(
            domain,
            "AppleClamshellState" as CFString,
            kCFAllocatorDefault,
            0
        )?.takeRetainedValue() else {
            return false
        }
        if CFGetTypeID(prop) == CFBooleanGetTypeID() {
            return CFBooleanGetValue((prop as! CFBoolean))
        }
        return false
    }

    /// With a Bluetooth headset as the Mac's default input and the lid open, the CoreAudio UID of the
    /// built-in microphone: opening the headset's own would drop it to the hands-free profile.
    public static func detectBluetoothVoiceFallbackBuiltinMicUID() -> String? {
        let defaultInput = coreAudioUInt32Property(
            objectID: AudioObjectID(kAudioObjectSystemObject),
            selector: kAudioHardwarePropertyDefaultInputDevice
        )
        guard defaultInput != 0 else { return nil }
        let transport = coreAudioUInt32Property(
            objectID: defaultInput,
            selector: kAudioDevicePropertyTransportType
        )
        guard transport == kAudioDeviceTransportTypeBluetooth || transport == kAudioDeviceTransportTypeBluetoothLE else {
            return nil
        }
        if isMacClamshellClosed() {
            return nil
        }

        var devicesAddress = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDevices,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        var dataSize: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(
            AudioObjectID(kAudioObjectSystemObject),
            &devicesAddress,
            0,
            nil,
            &dataSize
        ) == noErr, dataSize > 0 else {
            return nil
        }

        let count = Int(dataSize) / MemoryLayout<AudioObjectID>.size
        var deviceIDs = [AudioObjectID](repeating: 0, count: count)
        guard AudioObjectGetPropertyData(
            AudioObjectID(kAudioObjectSystemObject),
            &devicesAddress,
            0,
            nil,
            &dataSize,
            &deviceIDs
        ) == noErr else {
            return nil
        }

        for devID in deviceIDs {
            let devTransport = coreAudioUInt32Property(objectID: devID, selector: kAudioDevicePropertyTransportType)
            let isAlive = coreAudioUInt32Property(objectID: devID, selector: kAudioDevicePropertyDeviceIsAlive)
            guard devTransport == kAudioDeviceTransportTypeBuiltIn && isAlive != 0 else { continue }

            var streamsAddress = AudioObjectPropertyAddress(
                mSelector: kAudioDevicePropertyStreams,
                mScope: kAudioObjectPropertyScopeInput,
                mElement: kAudioObjectPropertyElementMain
            )
            var streamSize: UInt32 = 0
            guard AudioObjectGetPropertyDataSize(devID, &streamsAddress, 0, nil, &streamSize) == noErr,
                  streamSize > 0 else {
                continue
            }

            var uidAddress = AudioObjectPropertyAddress(
                mSelector: kAudioDevicePropertyDeviceUID,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain
            )
            var uidRef: CFString?
            var uidSize = UInt32(MemoryLayout<CFString?>.size)
            let status = withUnsafeMutablePointer(to: &uidRef) { ptr in
                AudioObjectGetPropertyData(devID, &uidAddress, 0, nil, &uidSize, ptr)
            }
            if status == noErr, let uid = uidRef as String?, !uid.isEmpty {
                return uid
            }
        }
        return nil
    }

    /// Format Wine's `mmdevapi` capture endpoint ID for a 16-byte GUID (`{0.0.1.00000000}.{...}`).
    public static func wineCaptureEndpointID(guidBytes b: [UInt8]) -> String {
        precondition(b.count == 16)
        let d1 = UInt32(b[0]) | (UInt32(b[1]) << 8) | (UInt32(b[2]) << 16) | (UInt32(b[3]) << 24)
        let d2 = UInt16(b[4]) | (UInt16(b[5]) << 8)
        let d3 = UInt16(b[6]) | (UInt16(b[7]) << 8)
        return String(
            format: "{0.0.1.00000000}.{%08X-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}",
            d1, d2, d3,
            b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
        )
    }

    // MARK: - Registry and microphone settings

    /// Encodes a `Windows Registry Editor Version 5.00` file as UTF-16LE with a byte order mark.
    /// Without one, Wine's `reg.exe import` reads it in the ANSI code page, which breaks
    /// non-ASCII names such as Korean font names.
    public static func encodeRegFileUTF16LEWithBOM(_ text: String) -> Data {
        let normalized = text
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
            .replacingOccurrences(of: "\n", with: "\r\n")
        var data = Data([0xFF, 0xFE])
        if let body = normalized.data(using: .utf16LittleEndian) {
            data.append(body)
        }
        return data
    }

    /// Applies `EXEVERY_HOST_METAL_REG_FILE` and the microphone choice to the prefix whenever
    /// their content changed. `run` starts Wine with these arguments under the session's
    /// owner, a launch's or an installer's, and says whether it succeeded.
    @discardableResult public static func applyHostMetalRegistryIfNeeded(plan: MetalLaunchPlan, run: ([String]) -> Bool) -> Bool {
        guard let regFilePath = plan.environment["EXEVERY_HOST_METAL_REG_FILE"],
              !regFilePath.isEmpty,
              let baseRegText = try? String(contentsOfFile: regFilePath, encoding: .utf8) else {
            return true
        }

        var fullRegText = baseRegText
        fullRegText += "\r\n[HKEY_CURRENT_USER\\Software\\Wine\\Drivers]\r\n"
        fullRegText += "\"Audio\"=\"coreaudio\"\r\n"
        let audioKey = "HKEY_CURRENT_USER\\Software\\Wine\\Drivers\\winecoreaudio.drv"
        if let builtinMicUID = detectBluetoothVoiceFallbackBuiltinMicUID() {
            let digest = Array(SHA256.hash(data: Data("exevery-coreaudio-\(builtinMicUID)".utf8)))
            let guidBytes = Array(digest[0..<16])
            let guidHex = guidBytes.map { String(format: "%02x", $0) }.joined(separator: ",")
            let endpointId = wineCaptureEndpointID(guidBytes: guidBytes)
            fullRegText += "\r\n[\(audioKey)\\devices\\1,\(builtinMicUID)]\r\n"
            fullRegText += "\"guid\"=hex:\(guidHex)\r\n\r\n"
            fullRegText += "[\(audioKey)]\r\n"
            fullRegText += "\"DefaultInput\"=\"\(endpointId)\"\r\n"
            fullRegText += "\"DefaultVoiceInput\"=\"\(endpointId)\"\r\n\r\n"
        } else {
            fullRegText += "\r\n[\(audioKey)]\r\n"
            fullRegText += "\"DefaultInput\"=-\r\n"
            fullRegText += "\"DefaultVoiceInput\"=-\r\n\r\n"
        }

        let digestHex = SHA256.hash(data: Data(("utf16le-v2:\n" + fullRegText).utf8))
            .map { String(format: "%02x", $0) }
            .joined()
        let stampPath = "\(regFilePath).applied-sha256"
        let utf16RegFilePath = "\(regFilePath).utf16.reg"
        let prefixDir = plan.environment["WINEPREFIX"] ?? ""
        let userRegPath = "\(prefixDir)/user.reg"

        if FileManager.default.fileExists(atPath: userRegPath),
           let applied = try? String(contentsOfFile: stampPath, encoding: .utf8),
           applied.trimmingCharacters(in: .whitespacesAndNewlines) == digestHex {
            return true
        }

        try? fullRegText.write(toFile: regFilePath, atomically: true, encoding: .utf8)
        let utf16Data = encodeRegFileUTF16LEWithBOM(fullRegText)
        try? utf16Data.write(to: URL(fileURLWithPath: utf16RegFilePath), options: .atomic)
        guard FileManager.default.isExecutableFile(atPath: plan.wineExecutablePath) else {
            return false
        }

        // The owner runs the import, so a stop can cancel it and the prefix's identity is
        // checked. A failure never resets the server or retries without an owner.
        do {
            guard run(["reg.exe", "import", utf16RegFilePath]) else { return false }
            try digestHex.write(toFile: stampPath, atomically: true, encoding: .utf8)
            ensureDosdevicesDriveLinks(plan: plan)
            return true
        } catch { return false }
    }

    /// Wine Mono's .NET registration (`NET Framework Setup\NDP\v4\Full`), which programs
    /// look for, in a prefix that was made without it. Installs the runtime's Wine Mono
    /// support package once; a prefix that has the registration, or a runtime without
    /// Mono, is left alone.
    public static func ensureWineMonoRegistered(plan: MetalLaunchPlan, ownership: OwnedLaunch) {
        let prefixDir = plan.environment["WINEPREFIX"] ?? ""
        guard !prefixDir.isEmpty else { return }
        let systemReg = URL(fileURLWithPath: prefixDir).appendingPathComponent("system.reg")
        guard let reg = try? Data(contentsOf: systemReg, options: .alwaysMapped) else { return }
        if reg.range(of: Data("NET Framework Setup\\\\NDP\\\\v4\\\\Full".utf8)) != nil { return }
        let dataDir = plan.environment["WINEDATADIR"]
            ?? URL(fileURLWithPath: plan.wineExecutablePath).deletingLastPathComponent()
                .deletingLastPathComponent().appendingPathComponent("share/wine").path
        guard WineAddonPolicy.sharedMono(in: dataDir),
              let monoDir = try? FileManager.default.contentsOfDirectory(atPath: dataDir + "/mono")
                .first(where: { $0.hasPrefix("wine-mono-") }) else { return }
        let msi = "\(dataDir)/mono/\(monoDir)/support/winemono-support.msi"
        // One attempt per runtime's Mono: a failure is not retried every launch.
        let stamp = URL(fileURLWithPath: prefixDir).appendingPathComponent(".exevery-wine-mono-support")
        if (try? String(contentsOf: stamp, encoding: .utf8)) == msi { return }
        let windowsPath = "Z:" + msi.replacingOccurrences(of: "/", with: "\\")
        fputs("EXEVERY_WINE_MONO_REGISTER msi=\(msi)\n", stderr)
        _ = ownership.runHelper(executable: plan.wineExecutablePath,
            arguments: ["msiexec.exe", "/i", windowsPath, "/qn"], environment: plan.environment, timeout: 180)
        try? msi.write(to: stamp, atomically: true, encoding: .utf8)
    }

    private static let essentialWineBuiltinFiles: [String] = [
        "kernel32.dll",
        "kernelbase.dll",
        "ntdll.dll",
        "apisetschema.dll",
        "wow64.dll",
        "wow64win.dll",
        "wow64cpu.dll",
        "advapi32.dll",
        "user32.dll",
        "gdi32.dll",
        "win32u.dll",
        "ucrtbase.dll",
        "msvcrt.dll",
        "sechost.dll",
        "rpcrt4.dll",
        "combase.dll",
        "ole32.dll",
        "oleaut32.dll",
        "shlwapi.dll",
        "shell32.dll",
        "comctl32.dll",
        "comdlg32.dll",
        "imm32.dll",
        "winmm.dll",
        "msacm32.dll",
        "dsound.dll",
        "dinput.dll",
        "dinput8.dll",
        "ddraw.dll",
        "wined3d.dll",
        "opengl32.dll",
        "ws2_32.dll",
        "iphlpapi.dll",
        "crypt32.dll",
        "bcrypt.dll",
        "version.dll",
        "setupapi.dll",
        "cfgmgr32.dll",
        "winemac.drv",
        "mountmgr.sys",
        "winebus.sys",
        "wineboot.exe",
        "services.exe",
        "explorer.exe",
        "rpcss.exe",
        "svchost.exe",
        "plugplay.exe",
        "csrss.exe",
        "smss.exe",
        "wininit.exe",
        "winlogon.exe",
        "winedevice.exe",
        "conhost.exe",
        "rundll32.exe",
        "reg.exe",
        "cmd.exe",
        "start.exe"
    ]

    /// Makes `<prefix>/drive_c` and the drive links `c:`, `z:` and, for a portable game, `d:`
    /// point where they should, also when Wine's mountmgr took `d:` for a mounted disk image.
    public static func ensureDosdevicesDriveLinks(plan: MetalLaunchPlan) {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty else {
            return
        }
        let fm = FileManager.default
        let prefixURL = URL(fileURLWithPath: prefixDir, isDirectory: true)
        let driveCURL = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
        let dosdevicesURL = prefixURL.appendingPathComponent("dosdevices", isDirectory: true)
        guard let links = DriveLinks(prefixURL), links.base() else { return }
        // ARM64 Wine creates the prefix skeleton (`C:\windows\system32`) only when
        // `dosdevices` does not exist yet, and without it the first wineboot registers no
        // services. So make the skeleton here, before `dosdevices`.
        try? fm.createDirectory(
            at: driveCURL.appendingPathComponent("windows/system32", isDirectory: true),
            withIntermediateDirectories: true)

        syncExternalDrivesForPrefix(prefixPath: prefixDir)
        ensureCJKFonts(prefixPath: prefixDir)

        let explicitDTarget = plan.environment["EXEVERY_DOSDEVICES_D_TARGET"]?
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let targetArg = plan.arguments.first ?? ""
        let normalizedTarget = targetArg.replacingOccurrences(of: "\\", with: "/")
        let isDTargetArg = normalizedTarget.lowercased().hasPrefix("d:/")
        let relAfterD = isDTargetArg
            ? String(normalizedTarget.dropFirst(3)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            : ""
        let relDirAfterD = (relAfterD as NSString).deletingLastPathComponent
        let linkDPath = dosdevicesURL.appendingPathComponent("d:").path
        let existingDTarget = try? fm.destinationOfSymbolicLink(atPath: linkDPath)

        var resolvedDTargetDir: String? = nil
        if let exp = explicitDTarget, !exp.isEmpty, exp != "/", fm.fileExists(atPath: exp) {
            resolvedDTargetDir = exp
        } else if isDTargetArg {
            if let existing = existingDTarget, !existing.isEmpty, existing != "/" {
                if !relAfterD.isEmpty, fm.fileExists(atPath: "\(existing)/\(relAfterD)") {
                    resolvedDTargetDir = existing
                } else if !relDirAfterD.isEmpty,
                          existing.lowercased().hasSuffix("/" + relDirAfterD.lowercased()) {
                    let stripped = String(existing.dropLast(relDirAfterD.count + 1))
                    if !stripped.isEmpty, stripped != "/", fm.fileExists(atPath: "\(stripped)/\(relAfterD)") {
                        resolvedDTargetDir = stripped
                    }
                }
            }
            if resolvedDTargetDir == nil {
                var candidateCwds: [String] = []
                if let recipeWd = loadCompatibilityRecipe(forPrefixPath: prefixDir)?.workingDir?.trimmingCharacters(in: .whitespacesAndNewlines),
                   !recipeWd.isEmpty {
                    candidateCwds.append(recipeWd)
                }
                if let envPwd = plan.environment["PWD"]?.trimmingCharacters(in: .whitespacesAndNewlines),
                   !envPwd.isEmpty {
                    candidateCwds.append(envPwd)
                }
                candidateCwds.append(fm.currentDirectoryPath)

                for cwd in candidateCwds where !cwd.isEmpty && cwd != "/" && fm.fileExists(atPath: cwd) {
                    if !relAfterD.isEmpty, fm.fileExists(atPath: "\(cwd)/\(relAfterD)") {
                        resolvedDTargetDir = cwd
                        break
                    } else if !relDirAfterD.isEmpty,
                              cwd.lowercased().hasSuffix("/" + relDirAfterD.lowercased()) {
                        let stripped = String(cwd.dropLast(relDirAfterD.count + 1))
                        if !stripped.isEmpty, stripped != "/", fm.fileExists(atPath: stripped) {
                            resolvedDTargetDir = stripped
                            break
                        }
                    }
                }
                if resolvedDTargetDir == nil, existingDTarget == nil || existingDTarget == "/" {
                    let fallbackCwd = candidateCwds.first(where: { !$0.isEmpty && $0 != "/" && fm.fileExists(atPath: $0) })
                    resolvedDTargetDir = fallbackCwd
                }
            }
        }

        if let dTargetDir = resolvedDTargetDir, links.portable(dTargetDir) {
            // Aliases only for child program names that are in the launched executable itself: an
            // embedded [A-Za-z]:[\ /]<Child>.exe or its OriginalFilename.
            let dDirURL = URL(fileURLWithPath: dTargetDir, isDirectory: true)
            ensureEmbeddedPEChildAliases(inDirectory: dDirURL, targetArgument: targetArg)
        }
    }

    private static func ensureEmbeddedPEChildAliases(inDirectory dDirURL: URL, targetArgument: String) {
        let fm = FileManager.default
        let normalizedTarget = targetArgument.replacingOccurrences(of: "\\", with: "/")
        let relExe: String
        if normalizedTarget.lowercased().hasPrefix("d:/") {
            relExe = String(normalizedTarget.dropFirst(3))
        } else {
            relExe = (normalizedTarget as NSString).lastPathComponent
        }
        guard !relExe.isEmpty else { return }
        let actualExeURL = dDirURL.appendingPathComponent(relExe)
        guard fm.fileExists(atPath: actualExeURL.path),
              let handle = FileHandle(forReadingAtPath: actualExeURL.path),
              let data = try? handle.read(upToCount: 4 * 1024 * 1024),
              data.count >= 2,
              data[0] == 0x4D, data[1] == 0x5A
        else { return }
        try? handle.close()

        var childNames: [String] = []
        let ignored: Set<String> = [
            "explorer.exe", "cmd.exe", "regedit.exe", "rundll32.exe", "wineboot.exe",
            "start.exe", "notepad.exe", "conhost.exe", "winedevice.exe", "services.exe",
            "svchost.exe", "setup.exe", "install.exe", "installer.exe", "autorun.exe",
            "primary-installer.exe"
        ]
        func addChild(_ raw: String) {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard trimmed.count >= 5, trimmed.count <= 64,
                  trimmed.lowercased().hasSuffix(".exe"),
                  !trimmed.contains("/"), !trimmed.contains("\\"), !trimmed.contains(":"),
                  !ignored.contains(trimmed.lowercased()),
                  trimmed.caseInsensitiveCompare(actualExeURL.lastPathComponent) != .orderedSame,
                  !childNames.contains(where: { $0.caseInsensitiveCompare(trimmed) == .orderedSame })
            else { return }
            childNames.append(trimmed)
        }

        let asciiText = String(decoding: data, as: UTF8.self)
        if let regex = try? NSRegularExpression(pattern: #"[A-Za-z]:[\\/]([A-Za-z0-9_.\-]{1,60}\.[eE][xX][eE])"#) {
            let nsRange = NSRange(asciiText.startIndex..<asciiText.endIndex, in: asciiText)
            for match in regex.matches(in: asciiText, range: nsRange) {
                if match.numberOfRanges > 1, let r = Range(match.range(at: 1), in: asciiText) {
                    addChild(String(asciiText[r]))
                }
            }
        }

        let origKeyBytes = Array("OriginalFilename\0".utf16).flatMap { [UInt8($0 & 0xff), UInt8($0 >> 8)] }
        if data.count > origKeyBytes.count {
            data.withUnsafeBytes { rawBuf in
                guard let base = rawBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
                let count = rawBuf.count
                let keyLen = origKeyBytes.count
                var pos = 0
                while pos + keyLen < count {
                    if memcmp(base + pos, origKeyBytes, keyLen) == 0 {
                        var cur = pos + keyLen
                        var pad = 0
                        while cur + 1 < count && base[cur] == 0 && base[cur + 1] == 0 && pad < 8 {
                            cur += 2
                            pad += 1
                        }
                        var chars: [UInt16] = []
                        while cur + 1 < count && chars.count <= 64 {
                            let u = UInt16(base[cur]) | (UInt16(base[cur + 1]) << 8)
                            if u == 0 { break }
                            if u >= 0x20 && u < 0x7f {
                                chars.append(u)
                                cur += 2
                            } else {
                                chars.removeAll()
                                break
                            }
                        }
                        if !chars.isEmpty {
                            let str = String(utf16CodeUnits: chars, count: chars.count)
                            if str.lowercased().hasSuffix(".exe") {
                                addChild(str)
                            }
                        }
                        pos = cur
                    } else {
                        pos += 1
                    }
                }
            }
        }

        for childName in childNames {
            let aliasURL = dDirURL.appendingPathComponent(childName)
            if !fm.fileExists(atPath: aliasURL.path) {
                try? fm.copyItem(at: actualExeURL, to: aliasURL)
            }
        }
    }

    // MARK: - Prefix architecture gate

    /// Leading token of the refusal, the same one exevery-core uses
    /// (`host_metal_policy::PREFIX_ARCH_INCOMPATIBLE`).
    public static let prefixArchitectureIncompatibleToken = "prefix_architecture_incompatible"
    public static let peMachineI386: UInt16 = 0x014c

    /// COFF machine of a PE image, or nil when `path` is not one.
    public static func peMachine(atPath path: String) -> UInt16? {
        guard let handle = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? handle.close() }
        guard let dosData = try? handle.read(upToCount: 64), dosData.count == 64 else { return nil }
        let dos = [UInt8](dosData)
        guard dos[0] == 0x4d, dos[1] == 0x5a else { return nil }
        let peOffset = UInt64(dos[60]) | UInt64(dos[61]) << 8 | UInt64(dos[62]) << 16 | UInt64(dos[63]) << 24
        guard (try? handle.seek(toOffset: peOffset)) != nil,
              let sigData = try? handle.read(upToCount: 6), sigData.count == 6 else { return nil }
        let sig = [UInt8](sigData)
        guard sig[0] == 0x50, sig[1] == 0x45, sig[2] == 0, sig[3] == 0 else { return nil }
        return UInt16(sig[4]) | UInt16(sig[5]) << 8
    }

    /// The `#arch=` tag in the head of `system.reg` (`win32`/`win64`), or nil. The tag sits in
    /// the header and a hive can be tens of MB, so only the first 8 KiB are read.
    static func systemRegArchTag(prefixDir: String) -> String? {
        guard let handle = FileHandle(forReadingAtPath: "\(prefixDir)/system.reg") else { return nil }
        defer { try? handle.close() }
        guard let head = try? handle.read(upToCount: 8192) else { return nil }
        for line in String(decoding: head, as: UTF8.self).split(separator: "\n", omittingEmptySubsequences: false) {
            switch line.trimmingCharacters(in: .whitespacesAndNewlines) {
            case "#arch=win32": return "win32"
            case "#arch=win64": return "win64"
            default: continue
            }
        }
        return nil
    }

    /// Why the prefix cannot run on this runtime, or nil when it can. Reads only.
    ///
    /// The runtime boots every prefix with its 64-bit WoW64 loader, which cannot load a `win32`
    /// prefix's i386 `system32` DLLs (`c000007b`). Nothing can repair that, so such a prefix is
    /// refused before anything writes to it. Either sign is enough, as in exevery-core:
    /// `#arch=win32` in `system.reg`, or a PE32 `system32/kernel32.dll`. A new prefix, with
    /// neither file, passes.
    public static func prefixArchitectureIncompatibility(prefixDir: String) -> String? {
        var evidence: [String] = []
        if systemRegArchTag(prefixDir: prefixDir) == "win32" {
            evidence.append("system.reg declares #arch=win32")
        }
        if peMachine(atPath: "\(prefixDir)/drive_c/windows/system32/kernel32.dll") == peMachineI386 {
            evidence.append("drive_c/windows/system32/kernel32.dll is a 32-bit (PE32 i386) image")
        }
        return evidence.isEmpty ? nil : evidence.joined(separator: "; ")
    }

    /// The diagnostic line a refusal prints, or nil when the plan's prefix is compatible.
    public static func prefixArchitectureRefusal(plan: MetalLaunchPlan) -> String? {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty,
              let evidence = prefixArchitectureIncompatibility(prefixDir: prefixDir) else { return nil }
        return "EXEVERY_PREFIX_ARCH_INCOMPATIBLE reason=\(prefixArchitectureIncompatibleToken) prefix=\(prefixDir) evidence=\(evidence); this runtime runs only 64-bit (WoW64) prefixes. The prefix was not modified; reinstall the app into a new prefix."
    }

    /// Prints the refusal to stderr and returns true when the plan's prefix is incompatible.
    public static func rejectIncompatiblePrefix(plan: MetalLaunchPlan) -> Bool {
        guard let refusal = prefixArchitectureRefusal(plan: plan) else { return false }
        fputs("\(refusal)\n", stderr)
        return true
    }

    /// Whether the prefix has a `system.reg`, its `c:` and `z:` links and kernel32.dll (also the
    /// 32-bit one when the runtime has it), and is not a 32-bit (`win32`) prefix, which this
    /// runtime cannot run.
    public static func isPrefixHealthy(plan: MetalLaunchPlan) -> Bool {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty else {
            return false
        }
        guard prefixArchitectureIncompatibility(prefixDir: prefixDir) == nil else {
            return false
        }
        let fm = FileManager.default
        let systemRegPath = "\(prefixDir)/system.reg"
        guard let regAttrs = try? fm.attributesOfItem(atPath: systemRegPath),
              let regSize = regAttrs[.size] as? UInt64,
              regSize > 0 else {
            return false
        }

        let driveCPath = "\(prefixDir)/drive_c"
        let linkC = "\(prefixDir)/dosdevices/c:"
        var isDirC: ObjCBool = false
        let cTarget = try? fm.destinationOfSymbolicLink(atPath: linkC)
        guard fm.fileExists(atPath: linkC, isDirectory: &isDirC),
              isDirC.boolValue,
              (cTarget == "../drive_c" || cTarget == driveCPath) else {
            return false
        }

        let linkZ = "\(prefixDir)/dosdevices/z:"
        var isDirZ: ObjCBool = false
        let zTarget = try? fm.destinationOfSymbolicLink(atPath: linkZ)
        guard fm.fileExists(atPath: linkZ, isDirectory: &isDirZ),
              isDirZ.boolValue,
              zTarget == "/" else {
            return false
        }

        let sys32Kernel32 = "\(driveCPath)/windows/system32/kernel32.dll"
        guard fm.fileExists(atPath: sys32Kernel32) else {
            return false
        }

        let runtimeDir = plan.environment["EXEVERY_METAL_RUNTIME_DIR"] ?? ""
        let requiresSyswow64: Bool
        if runtimeDir.isEmpty {
            requiresSyswow64 = true
        } else {
            requiresSyswow64 = fm.fileExists(atPath: "\(runtimeDir)/wine/lib/wine/i386-windows/kernel32.dll")
        }
        if requiresSyswow64 && !fm.fileExists(atPath: "\(driveCPath)/windows/syswow64/kernel32.dll") {
            return false
        }

        return true
    }

    /// Copies the builtin DLLs from the runtime when kernel32.dll is missing from `system32` or
    /// `syswow64` after `wineboot -u`, without overwriting anything. A 32-bit prefix gets nothing:
    /// 64-bit builtins beside its i386 ones would hide why it cannot boot.
    public static func populateFallbackBuiltinDllsIfNeeded(plan: MetalLaunchPlan) {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty,
              let runtimeDir = plan.environment["EXEVERY_METAL_RUNTIME_DIR"], !runtimeDir.isEmpty else {
            return
        }
        guard prefixArchitectureIncompatibility(prefixDir: prefixDir) == nil else {
            return
        }
        let fm = FileManager.default
        let validExts: Set<String> = ["dll", "exe", "drv", "sys", "tlb", "ocx", "cpl", "acm", "ax"]

        // An ARM64 prefix's system32 holds the ARM64X builtins; x86_64 ones do not work there.
        let win64Builtins = "wine/lib/wine/aarch64-windows"
        for (srcRel, dstRel) in [
            (win64Builtins, "drive_c/windows/system32"),
            ("wine/lib/wine/i386-windows", "drive_c/windows/syswow64")
        ] {
            let srcDir = "\(runtimeDir)/\(srcRel)"
            var isSrcDir: ObjCBool = false
            guard fm.fileExists(atPath: srcDir, isDirectory: &isSrcDir), isSrcDir.boolValue else {
                continue
            }
            let dstDir = "\(prefixDir)/\(dstRel)"
            try? fm.createDirectory(atPath: dstDir, withIntermediateDirectories: true)
            let kernel32Missing = !fm.fileExists(atPath: "\(dstDir)/kernel32.dll")

            for name in essentialWineBuiltinFiles {
                let srcFile = "\(srcDir)/\(name)"
                let dstFile = "\(dstDir)/\(name)"
                if fm.fileExists(atPath: srcFile) && !fm.fileExists(atPath: dstFile) {
                    try? fm.copyItem(atPath: srcFile, toPath: dstFile)
                }
            }

            if kernel32Missing, let entries = try? fm.contentsOfDirectory(atPath: srcDir) {
                for entry in entries {
                    let ext = (entry as NSString).pathExtension.lowercased()
                    guard validExts.contains(ext) else { continue }
                    let srcFile = "\(srcDir)/\(entry)"
                    let dstFile = "\(dstDir)/\(entry)"
                    if !fm.fileExists(atPath: dstFile) {
                        try? fm.copyItem(atPath: srcFile, toPath: dstFile)
                    }
                }
            }
        }

        let systemRegPath = "\(prefixDir)/system.reg"
        let hasSystemReg = ((try? fm.attributesOfItem(atPath: systemRegPath)[.size] as? UInt64) ?? 0) > 0
        if !hasSystemReg && fm.fileExists(atPath: "\(prefixDir)/drive_c/windows/system32/kernel32.dll") {
            let minimalReg = "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n#arch=win64\n"
            try? minimalReg.write(toFile: systemRegPath, atomically: true, encoding: .utf8)
        }
    }

    // MARK: - First boot of a seeded prefix

    private static let unbootedHiveStashName = ".exevery-unbooted-hive-seeds"
    private static let wineHiveNames = ["system.reg", "user.reg", "userdef.reg"]

    /// Wine writes `#arch=` every time it saves a hive, so its absence proves Wine never has.
    private static func hiveWasSavedByWine(atPath path: String) -> Bool {
        guard let data = FileManager.default.contents(atPath: path) else { return false }
        return data.starts(with: Data("#arch=".utf8)) || data.range(of: Data("\n#arch=".utf8)) != nil
    }

    /// A newly cloned template is already bootstrapped. Running `wineboot -u`
    /// again replaces the cloned builtin DLLs with separate copies.
    public static func canReuseSeededInstallPrefix(plan: MetalLaunchPlan) -> Bool {
        guard plan.environment["EXEVERY_DOTNET_SEEDED_PREFIX"] == "1",
              let prefixDir = plan.environment["WINEPREFIX"] else { return false }
        return isPrefixHealthy(plan: plan) && hiveWasSavedByWine(atPath: "\(prefixDir)/system.reg")
    }

    /// Core and the planner write settings into `system.reg` before Wine has ever run. A
    /// `system.reg` with no `#arch=` line makes wineserver choose a 32-bit prefix whatever WINEARCH
    /// says, and any existing one makes it skip the `CurrentControlSet` symlink. So these seeds
    /// wait outside the prefix until Wine has created its own hives. Returns whether seeds are
    /// waiting, including ones left by an interrupted earlier launch.
    public static func stashUnbootedHives(plan: MetalLaunchPlan) throws -> Bool {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty else { return false }
        let fm = FileManager.default
        let stashDir = "\(prefixDir)/\(unbootedHiveStashName)"
        if !hiveWasSavedByWine(atPath: "\(prefixDir)/system.reg") {
            for name in wineHiveNames where fm.fileExists(atPath: "\(prefixDir)/\(name)") {
                try fm.createDirectory(atPath: stashDir, withIntermediateDirectories: true)
                let stashed = "\(stashDir)/\(name)"
                if fm.fileExists(atPath: stashed) { try fm.removeItem(atPath: stashed) }
                try fm.moveItem(atPath: "\(prefixDir)/\(name)", toPath: stashed)
            }
        }
        return fm.fileExists(atPath: stashDir)
    }

    /// The registry entries of a seed, ready to append to a hive Wine has saved. Wine stores the
    /// control set under `ControlSet001`, and `CurrentControlSet` is a symlink it follows only at
    /// runtime, so keys loaded from a file beneath the symlink would be unreachable.
    public static func hiveSeedEntries(_ seed: Data, isSystemHive: Bool) -> Data {
        let newline = UInt8(ascii: "\n")
        let controlSetLink = Data("[System\\\\CurrentControlSet".utf8)
        let controlSet = Data("[System\\\\ControlSet001".utf8)
        var entries = Data()
        for line in seed.split(separator: newline, omittingEmptySubsequences: false) {
            if line.starts(with: Data("WINE REGISTRY".utf8))
                || line.starts(with: Data(";;".utf8))
                || line.starts(with: Data("#arch=".utf8)) {
                continue
            }
            if isSystemHive, line.starts(with: controlSetLink) {
                entries.append(controlSet)
                entries.append(line.dropFirst(controlSetLink.count))
            } else {
                entries.append(line)
            }
            entries.append(newline)
        }
        return entries
    }

    /// Append stashed seeds to the hives Wine created. The server must be stopped: it holds the
    /// registry in memory and would overwrite the files. Refuses unless Wine really saved
    /// `system.reg`, and each seed stays stashed until its entries are written, so a failure here
    /// is retried by the next launch.
    public static func mergeStashedHiveSeeds(plan: MetalLaunchPlan) -> Bool {
        guard let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty else { return false }
        guard hiveWasSavedByWine(atPath: "\(prefixDir)/system.reg") else {
            fputs("EXEVERY_PREFIX_FIRST_BOOT_UNRESOLVED reason=hive_not_saved_by_wine\n", stderr)
            return false
        }
        let fm = FileManager.default
        let stashDir = "\(prefixDir)/\(unbootedHiveStashName)"
        do {
            for name in wineHiveNames {
                let stashed = "\(stashDir)/\(name)"
                guard let seed = fm.contents(atPath: stashed) else { continue }
                let target = "\(prefixDir)/\(name)"
                if var hive = fm.contents(atPath: target) {
                    hive.append(UInt8(ascii: "\n"))
                    hive.append(hiveSeedEntries(seed, isSystemHive: name == "system.reg"))
                    try hive.write(to: URL(fileURLWithPath: target), options: .atomic)
                    try fm.removeItem(atPath: stashed)
                } else {
                    try fm.moveItem(atPath: stashed, toPath: target)
                }
            }
            try fm.removeItem(atPath: stashDir)
            return true
        } catch {
            fputs("EXEVERY_PREFIX_FIRST_BOOT_UNRESOLVED reason=seed_merge_failed error=\(error)\n", stderr)
            return false
        }
    }

    /// Sets up or repairs the prefix before Wine starts anything in it.
    ///
    /// `hiveSeedsWaiting` means the caller has already run `ensureDosdevicesDriveLinks` and stashed
    /// the hives. That call writes `system.reg`, and an owned server is ready before it has read the
    /// registry, so it must not run again here.
    ///
    /// A 32-bit prefix is refused first and left exactly as it was.
    @discardableResult public static func ensurePrefixInitializedAndHealthy(plan: MetalLaunchPlan, ownedServer: OwnedWineServer? = nil, ownership: OwnedLaunch? = nil, hiveSeedsWaiting: Bool = false) -> Bool {
        if rejectIncompatiblePrefix(plan: plan) { return false }
        let wasHealthy = isPrefixHealthy(plan: plan)
        if !hiveSeedsWaiting { ensureDosdevicesDriveLinks(plan: plan) }
        // Seeds still waiting mean the first boot never finished, however complete
        // the files it left look, so Wine sets the prefix up again.
        guard !wasHealthy || hiveSeedsWaiting,
              let prefixDir = plan.environment["WINEPREFIX"], !prefixDir.isEmpty else {
            return wasHealthy
        }

        let fm = FileManager.default
        if plan.environment["EXEVERY_ALLOW_STUB_RUNTIME"] != "1",
           fm.isExecutableFile(atPath: plan.wineExecutablePath) {
            let wineBinURL = URL(fileURLWithPath: plan.wineExecutablePath)
            guard let ownedServer, let ownership, ownedServer.matches(prefixPath: prefixDir), ownedServer.isReady else {
                fputs("EXEVERY_PREFIX_REPAIR_UNRESOLVED reason=no_owned_server\n", stderr)
                return false
            }

            try? fm.removeItem(atPath: "\(prefixDir)/.update-timestamp")
            try? fm.removeItem(atPath: "\(prefixDir)/.exevery-runtime-links/host-metal-compat.reg.applied-sha256")
            let sys32Kernel32 = "\(prefixDir)/drive_c/windows/system32/kernel32.dll"
            let sysRegSize = (try? fm.attributesOfItem(atPath: "\(prefixDir)/system.reg")[.size] as? UInt64) ?? 0
            if !fm.fileExists(atPath: sys32Kernel32) || sysRegSize < 65536 {
                for stale in ["system.reg", "user.reg", "userdef.reg"] {
                    try? fm.removeItem(atPath: "\(prefixDir)/\(stale)")
                }
            }

            if !hiveSeedsWaiting { ensureDosdevicesDriveLinks(plan: plan) }

            let bootEnv = WineAddonPolicy.bootstrapEnvironment(plan.environment)
            do {
                let boot = try ownership.spawnPrimary(executable: wineBinURL.path, arguments: WineAddonPolicy.bootstrapArguments(prefix: prefixDir), environment: bootEnv)
                let exited = boot.waitUntilExit(timeout: PrefixRegistrations.timeout)
                guard exited, boot.unresolved == nil, boot.terminationStatus == 0 else {
                    fputs("EXEVERY_PREFIX_REPAIR_UNRESOLVED reason=wineboot_wait exited=\(exited) status=\(boot.terminationStatus) errno=\(boot.unresolved ?? 0)\n", stderr)
                    _ = boot.stop()
                    return false
                }
                PrefixRegistrations.markCurrent(plan: plan)
            } catch {
                fputs("EXEVERY_PREFIX_REPAIR_UNRESOLVED reason=wineboot_spawn error=\(error)\n", stderr)
                return false
            }
        }

        populateFallbackBuiltinDllsIfNeeded(plan: plan)
        if !hiveSeedsWaiting { ensureDosdevicesDriveLinks(plan: plan) }
        if fm.fileExists(atPath: "\(prefixDir)/drive_c/windows/system32/kernel32.dll") {
            try? "disable\n".write(toFile: "\(prefixDir)/.update-timestamp", atomically: true, encoding: .utf8)
        }
        let healthy = isPrefixHealthy(plan: plan)
        if !healthy { fputs("EXEVERY_PREFIX_REPAIR_UNRESOLVED reason=prefix_still_unhealthy\n", stderr) }
        return healthy
    }

    // MARK: - DXMT pipeline cache

    /// Where the shader preparation pieces are for a launch: `exevery-dxmt-pipeline` (built with this
    /// runner), the runtime's tools it drives, and the root whose `cache/pipelines` is DXMT's
    /// pipeline cache. Nil when the launch has no such cache or a piece is missing; then nothing
    /// runs and DXMT keeps learning.
    public struct DxmtPipelinePreparation: Equatable {
        public let driver: String
        public let tools: String
        public let root: String
        public let warmTargets: [String]
    }

    public static func dxmtPipelinePreparation(
        environment: [String: String],
        driver: String? = nil
    ) -> DxmtPipelinePreparation? {
        let fm = FileManager.default
        guard let cachePath = environment["DXMT_PIPELINE_CACHE_PATH"], cachePath.hasPrefix("/"),
              let runtimeDir = environment["EXEVERY_METAL_RUNTIME_DIR"], runtimeDir.hasPrefix("/") else {
            return nil
        }
        let cacheURL = URL(fileURLWithPath: cachePath).standardizedFileURL
        guard cacheURL.lastPathComponent == "pipelines",
              cacheURL.deletingLastPathComponent().lastPathComponent == "cache" else { return nil }
        let root = cacheURL.deletingLastPathComponent().deletingLastPathComponent().path
        // Only the copy shipped next to this runner; never a path from the launch environment.
        let driverPath = driver
            ?? Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("exevery-dxmt-pipeline").path
        let tools = "\(runtimeDir)/wine/lib/wine/dxgi/dxmt/tools"
        guard let driverPath, fm.isExecutableFile(atPath: driverPath),
              fm.isExecutableFile(atPath: "\(tools)/pipeline-prepare") else { return nil }
        // Games run as Wine's loader, which has its own Metal shader cache. The ARM64 + FEX
        // loader is an app (wine.app), whose cache is named by its bundle identifier.
        var targets: [String] = []
        let loader = "\(runtimeDir)/wine/lib/wine/aarch64-unix/wine.app"
        if fm.fileExists(atPath: "\(loader)/Contents/Info.plist") { targets.append(loader) }
        return DxmtPipelinePreparation(driver: driverPath, tools: tools, root: root, warmTargets: targets)
    }

    /// A preparation still running from an earlier session holds its pid in
    /// `cache/preparing.pid`. It is stopped (SIGTERM; it keeps what it finished) before a
    /// launch, so it never competes with the game for the GPU or the cache's writer lock.
    /// Only a process that is this driver is signalled.
    public static func stopDxmtPipelinePreparation(_ prep: DxmtPipelinePreparation, timeout: TimeInterval = 5) {
        let record = "\(prep.root)/cache/preparing.pid"
        guard let text = try? String(contentsOfFile: record, encoding: .utf8),
              let pid = pid_t(text.trimmingCharacters(in: .whitespacesAndNewlines)), pid > 1 else { return }
        var buffer = [CChar](repeating: 0, count: 4 * Int(MAXPATHLEN))
        guard proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0,
              URL(fileURLWithPath: String(cString: buffer)).lastPathComponent == "exevery-dxmt-pipeline" else {
            try? FileManager.default.removeItem(atPath: record)
            return
        }
        kill(pid, SIGTERM)
        let end = Date().addingTimeInterval(timeout)
        while kill(pid, 0) == 0 && Date() < end { usleep(50_000) }
        if kill(pid, 0) == 0 { kill(pid, SIGKILL) }
        print("EXEVERY_DXMT_PIPELINE_PREPARATION_STOPPED pid=\(pid)"); fflush(stdout)
    }

    private static func dxmtPipelineArguments(_ mode: String, _ prep: DxmtPipelinePreparation) -> [String] {
        var args = [mode, "--root", prep.root, "--tools", prep.tools]
        if mode == "--after-session" { for target in prep.warmTargets { args += ["--warm", target] } }
        return args
    }

    private static func dxmtPipelineEnvironment(_ environment: [String: String]) -> [String: String] {
        var env = ["PATH": "/usr/bin:/bin"]
        env["DXMT_PIPELINE_CACHE_NAMESPACE"] = environment["DXMT_PIPELINE_CACHE_NAMESPACE"]
        return env
    }

    /// Before a launch: stop an earlier preparation, then fold the learned pipelines of
    /// earlier folders (macOS gives the GPU a new registry ID each restart, and DXMT keys its
    /// folder on it) into the one DXMT opens now. Waits at most `timeout` seconds.
    public static func consolidateDxmtPipelineCache(plan: MetalLaunchPlan) {
        consolidateDxmtPipelineCache(environment: plan.environment)
    }

    public static func consolidateDxmtPipelineCache(
        environment: [String: String],
        driver: String? = nil,
        timeout: TimeInterval = 30
    ) {
        guard let prep = dxmtPipelinePreparation(environment: environment, driver: driver) else { return }
        stopDxmtPipelinePreparation(prep)
        let process = Process()
        process.executableURL = URL(fileURLWithPath: prep.driver)
        process.arguments = dxmtPipelineArguments("--consolidate", prep)
        process.environment = dxmtPipelineEnvironment(environment)
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        guard (try? process.run()) != nil else { return }
        let end = Date().addingTimeInterval(timeout)
        while process.isRunning && Date() < end { usleep(50_000) }
        if process.isRunning { process.terminate() }
    }

    /// After the game exits: prepare what it learned (archives for the shader pack, and the
    /// game programs' Metal caches) in the background. The driver detaches into its own
    /// session and the next launch stops it, so it never delays or overlaps play.
    @discardableResult
    public static func startDxmtPipelinePreparation(plan: MetalLaunchPlan) -> Bool {
        guard let prep = dxmtPipelinePreparation(environment: plan.environment) else { return false }
        let log = URL(fileURLWithPath: "\(prep.root)/cache/prepare.log")
        FileManager.default.createFile(atPath: log.path, contents: nil)
        guard let handle = try? FileHandle(forWritingTo: log) else { return false }
        defer { try? handle.close() }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: prep.driver)
        process.arguments = dxmtPipelineArguments("--after-session", prep)
        process.environment = dxmtPipelineEnvironment(plan.environment)
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = handle
        process.standardError = handle
        guard (try? process.run()) != nil else { return false }
        print("EXEVERY_DXMT_PIPELINE_PREPARATION_STARTED pid=\(process.processIdentifier)"); fflush(stdout)
        return true
    }

    // MARK: - Running processes and their priority

    /// When the plan's program already runs in the prefix: brings its window to the front and
    /// returns true, because a second copy of a single-instance program would only exit. Returns
    /// false when it has no window, so that the launch goes on.
    public static func focusRunningProgram(plan: MetalLaunchPlan) -> Bool {
        guard let firstArg = plan.arguments.first else { return false }
        let baseLower = firstArg
            .replacingOccurrences(of: "\\", with: "/")
            .split(separator: "/")
            .last
            .map { String($0).lowercased() } ?? firstArg.lowercased()
        guard baseLower.hasSuffix(".exe") else { return false }
        let skipSingleInstanceCheck: Set<String> = [
            "start.exe", "explorer.exe", "winecfg.exe", "regedit.exe",
            "cmd.exe", "taskmgr.exe", "uninstaller.exe", "msiexec.exe",
        ]
        if skipSingleInstanceCheck.contains(baseLower) || RunnerPolicy.clients.contains(baseLower) {
            return false
        }

        guard let output = runCommandCapturingOutput(
            executablePath: "/bin/ps",
            arguments: ["-axo", "pid=,args="]
        ) else {
            return false
        }

        let selfPid = getpid()
        let parentPid = getppid()
        var matchingPids: [pid_t] = []
        for rawLine in output.split(separator: "\n") {
            let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            guard let spaceIdx = line.firstIndex(where: { $0.isWhitespace }),
                  let pid = pid_t(line[..<spaceIdx]),
                  pid != selfPid,
                  pid != parentPid else {
                continue
            }
            let argsLine = String(line[spaceIdx...]).trimmingCharacters(in: .whitespacesAndNewlines)
            let procBase = extractProcessExecutableBase(fromCommandLine: argsLine)
            if procBase == baseLower {
                matchingPids.append(pid)
            }
        }

        if let rawPrefix = plan.environment["WINEPREFIX"], !rawPrefix.isEmpty {
            let prefixSnapshot = inspectPrefixProcesses(
                prefixPath: rawPrefix,
                backgroundOnlyExes: defaultBackgroundOnlyExes
            )
            let prefixPidSet = Set(prefixSnapshot.foregroundPids + prefixSnapshot.backgroundPids)
            matchingPids = matchingPids.filter { prefixPidSet.contains($0) }
            if !isWineServerLockHeld(prefixPath: rawPrefix) {
                noteLeftoverProcesses(Array(prefixPidSet.union(matchingPids)))
                return false
            }
        }

        guard !matchingPids.isEmpty else { return false }

        var focusedAny = false
        for pid in matchingPids {
            if processHasMainOnScreenWindow(pid: pid) {
                activateProcess(pid: pid)
                focusedAny = true
            }
        }
        if focusedAny {
            return true
        }
        // No window on screen: note it as left over and let the new launch go on.
        noteLeftoverProcesses(matchingPids)
        return false
    }

    /// Notes processes this runner does not own as left over in the prefix. It signals
    /// nothing: only an OwnedChild is ever stopped.
    public static func noteLeftoverProcesses(_ pids: [pid_t]) {
        let residuals = Array(Set(pids)).filter { $0 > 1 && $0 != getpid() }
        if !residuals.isEmpty {
            noteUnownedResiduals(residuals)
            fputs("EXEVERY_UNOWNED_RESIDUALS count=\(residuals.count) action=none\n", stderr)
        }
    }

    public static func isWineServerLockHeld(prefixPath: String) -> Bool {
        wineServerLockOwner(prefixPath: prefixPath) != nil
    }

    /// Whether the session in the prefix has started its Windows services. The first
    /// client of a server starts them, with its own environment: a helper that came
    /// before the app would give the drivers its settings instead of the app's.
    public static func windowsServicesRun(prefixPath: String) -> Bool {
        guard let server = wineServerLockOwner(prefixPath: prefixPath),
              let processes = runCommandCapturingOutput(executablePath: "/bin/ps", arguments: ["-axo", "pid=,args="]) else { return false }
        let services = pids(ofProgram: "services.exe", in: processes)
        guard !services.isEmpty else { return false }
        let sockets = WineServerConnections.clientSockets(serverPID: server)
        return services.contains { WineServerConnections.contains(clientPID: $0, in: sockets) }
    }

    /// The processes that run the program, in the output of `ps -axo pid=,args=`.
    public static func pids(ofProgram name: String, in processes: String) -> [pid_t] {
        processes.split(separator: "\n").compactMap { raw in
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard let space = line.firstIndex(where: \.isWhitespace), let pid = pid_t(line[..<space]),
                  extractProcessExecutableBase(fromCommandLine: String(line[space...])) == name else { return nil }
            return pid
        }
    }

    private static func wineServerLockOwner(prefixPath: String) -> pid_t? {
        guard !prefixPath.isEmpty else { return nil }
        let resolvedPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.resolvingSymlinksInPath().path
        var prefix = stat()
        guard stat(resolvedPrefix, &prefix) == 0, prefix.st_uid == getuid(),
              let dir = WineDeviceNumber.wineServerDirectoryName(dev: prefix.st_dev, ino: prefix.st_ino) else { return nil }
        let lockPath = "/private/tmp/.wine-\(getuid())/\(dir)/lock"
        let fd = open(lockPath, O_RDONLY | O_NOFOLLOW)
        guard fd >= 0 else { return nil }
        defer { close(fd) }
        var fl = flock()
        fl.l_type = Int16(F_WRLCK)
        fl.l_whence = Int16(SEEK_SET)
        fl.l_start = 0
        fl.l_len = 0
        guard fcntl(fd, F_GETLK, &fl) != -1, fl.l_type != Int16(F_UNLCK), fl.l_pid > 1 else { return nil }
        return fl.l_pid
    }

    public static func extractProcessExecutableBase(fromCommandLine rawCommand: String) -> String {
        let trimmed = rawCommand.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }

        let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")
        let lowerNormalized = normalized.lowercased()

        if lowerNormalized.hasSuffix("/wineserver")
            || lowerNormalized.contains("/wineserver ")
            || lowerNormalized == "wineserver"
            || lowerNormalized.hasPrefix("wineserver ") {
            return "wineserver"
        }

        // A shell, a script interpreter or this app's own tool is not a Windows program, even when
        // its arguments name an .exe.
        let firstTokenLower = String(lowerNormalized.prefix(while: { !$0.isWhitespace }))
            .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
        let hostWrapperBasenames: Set<String> = [
            "zsh", "bash", "sh", "dash", "fish", "csh", "tcsh",
            "python", "python3", "ruby", "perl", "node", "swift",
            "exevery-metal-runner", "exevery-core", "env", "nohup", "sudo"
        ]
        if let firstBase = firstTokenLower.split(separator: "/").last.map(String.init),
           hostWrapperBasenames.contains(firstBase) || firstBase.hasPrefix("python3.") {
            return firstBase
        }

        // `ps` can show a 32-bit program as `/path/to/wine D:/GAME.EXE`, where the path on the Mac
        // may have spaces. Take the loader off before looking for the .exe.
        var candidateCommand = normalized
        let loaderMarkers = [
            "/wine64-preloader ",
            "/wine-preloader ",
            "/wine64 ",
            "/wine "
        ]
        for marker in loaderMarkers {
            if let range = candidateCommand.range(of: marker, options: [.caseInsensitive]) {
                candidateCommand = String(candidateCommand[range.upperBound...])
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                break
            }
        }
        for prefixMarker in ["wine64-preloader ", "wine-preloader ", "wine64 ", "wine "] {
            if candidateCommand.lowercased().hasPrefix(prefixMarker) {
                candidateCommand = String(candidateCommand.dropFirst(prefixMarker.count))
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                break
            }
        }

        if !candidateCommand.lowercased().contains("://"),
           let exeRange = candidateCommand.range(of: ".exe", options: [.caseInsensitive]) {
            let upToExe = String(candidateCommand[..<exeRange.upperBound])
                .trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
            if let lastSegment = upToExe.split(separator: "/").last {
                return String(lastSegment)
                    .trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
                    .lowercased()
            }
            return upToExe.lowercased()
        }

        let firstToken = String(candidateCommand.prefix(while: { !$0.isWhitespace }))
            .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
        return firstToken
            .split(separator: "/")
            .last
            .map { String($0).lowercased() } ?? firstToken.lowercased()
    }

    /// Whether a process may run in macOS's background class, which slows its disk reads too.
    /// macOS hands the class down to every process it starts, so none that starts programs is
    /// here: explorer.exe (launchers start their windows through it), services.exe, svchost.exe
    /// (scheduled tasks) and rpcss.exe (COM servers). Nor winedevice.exe: it reads the game
    /// controllers, and their input would come late.
    public static func runsInBackgroundClass(_ executable: String) -> Bool {
        ["plugplay.exe", "csrss.exe", "conhost.exe"].contains(executable)
            || RunnerPolicy.background.contains(executable)
    }

    public static func startPerformanceGovernor(
        plan: MetalLaunchPlan,
        primaryProcessProvider: (() -> OwnedChild?)? = nil
    ) -> DispatchSourceTimer {
        var gameExeList: [String] = []
        for envKey in ["WINE_GAME_MODE", "EXEVERY_FOCUS_EXECUTABLES"] {
            if let raw = plan.environment[envKey], !raw.isEmpty {
                for item in raw.split(separator: ",") {
                    let cleaned = item.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
                    if !cleaned.isEmpty {
                        gameExeList.append(cleaned)
                    }
                }
            }
        }
        for arg in plan.arguments {
            let base = arg
                .replacingOccurrences(of: "\\", with: "/")
                .split(separator: "/")
                .last
                .map { String($0).trimmingCharacters(in: .whitespacesAndNewlines).lowercased() } ?? ""
            if base.hasSuffix(".exe") && base != "start.exe" && base != "explorer.exe" && base != "reg.exe" {
                gameExeList.append(base)
            }
        }
        let gameExeSet: Set<String> = Set(gameExeList)

        let queue = DispatchQueue(label: "com.exevery.metal.governor", qos: .utility)
        let timer = DispatchSource.makeTimerSource(queue: queue)
        let governorStart = Date()
        var gameFirstSeenAt: Date? = nil
        var sawWineServerLocked = false
        var consecutiveUnlockedTicks = 0

        timer.schedule(deadline: .now() + 0.5, repeating: 1.2)
        timer.setEventHandler {
            autoreleasepool {
                capInheritedLogFileDescriptors(maxBytes: 16 * 1024 * 1024)
                stageClientShimIfNeeded(plan: plan)

                if let rawPrefix = plan.environment["WINEPREFIX"], !rawPrefix.isEmpty {
                    if Self.isWineServerLockHeld(prefixPath: rawPrefix) {
                        sawWineServerLocked = true
                        consecutiveUnlockedTicks = 0
                    } else if sawWineServerLocked || Date().timeIntervalSince(governorStart) >= 10.0 {
                        consecutiveUnlockedTicks += 1
                        if consecutiveUnlockedTicks >= 2 {
                            if let primary = primaryProcessProvider?(), primary.isRunning {
                                _ = primary.stop()
                            }
                            let snapshot = Self.inspectPrefixProcesses(
                                prefixPath: rawPrefix,
                                backgroundOnlyExes: defaultBackgroundOnlyExes
                            )
                            Self.noteLeftoverProcesses(snapshot.foregroundPids + snapshot.backgroundPids)
                            return
                        }
                    }
                }

                guard let output = runCommandCapturingOutput(
                    executablePath: "/bin/ps",
                    arguments: ["-axo", "pid=,args="]
                ) else {
                    return
                }

                var activeGamePids: [pid_t] = []
                var delayedHelperPids: [pid_t] = []
                var gameHelperPids: [pid_t] = []

                for rawLine in output.split(separator: "\n") {
                    let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard let spaceIdx = line.firstIndex(where: { $0.isWhitespace }),
                          let pid = pid_t(line[..<spaceIdx]) else {
                        continue
                    }
                    let argsLine = String(line[spaceIdx...]).trimmingCharacters(in: .whitespacesAndNewlines)
                    let baseLower = Self.extractProcessExecutableBase(fromCommandLine: argsLine)

                    if gameExeSet.contains(baseLower) {
                        activeGamePids.append(pid)
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), 0)
                        _ = setpriority(PRIO_PROCESS, id_t(pid), -10)
                    } else if baseLower == "winedevice.exe" {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), 0)
                    } else if baseLower == "wineserver" {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), 0)
                        _ = setpriority(PRIO_PROCESS, id_t(pid), -10)
                    } else if Self.runsInBackgroundClass(baseLower) {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), PRIO_DARWIN_BG)
                    } else if baseLower == RunnerPolicy.delayedHelper {
                        delayedHelperPids.append(pid)
                    } else if baseLower == RunnerPolicy.gameHelper {
                        gameHelperPids.append(pid)
                    }
                }

                if !activeGamePids.isEmpty {
                    let now = Date()
                    if gameFirstSeenAt == nil {
                        gameFirstSeenAt = now
                    }
                    let runningSecs = gameFirstSeenAt.map { now.timeIntervalSince($0) } ?? 0
                    for pid in gameHelperPids {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), PRIO_DARWIN_BG)
                    }
                    let delayedPriority: Int32 = Self.shouldThrottleBackgroundHelper(
                        executableName: RunnerPolicy.delayedHelper,
                        activeGameRunningSeconds: runningSecs
                    ) ? PRIO_DARWIN_BG : 0
                    for pid in delayedHelperPids {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), delayedPriority)
                    }
                } else {
                    gameFirstSeenAt = nil
                    for pid in gameHelperPids {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), 0)
                    }
                    for pid in delayedHelperPids {
                        _ = setpriority(PRIO_DARWIN_PROCESS, id_t(pid), 0)
                    }
                }
            }
        }
        timer.resume()
        return timer
    }

    /// Runs a short host command (`/bin/ps`, `/usr/sbin/lsof`) and returns its output. The pool and
    /// the explicit closes keep the timers that call this from leaking file descriptors.
    public static func runCommandCapturingOutput(
        executablePath: String,
        arguments: [String],
        requireSuccess: Bool = false
    ) -> String? {
        return autoreleasepool {
            let proc = Process()
            proc.executableURL = URL(fileURLWithPath: executablePath)
            proc.arguments = arguments
            let pipe = Pipe()
            defer {
                try? pipe.fileHandleForReading.close()
                try? pipe.fileHandleForWriting.close()
            }
            proc.standardOutput = pipe
            proc.standardError = FileHandle.nullDevice
            do {
                try proc.run()
            } catch {
                return nil
            }
            try? pipe.fileHandleForWriting.close()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()
            if requireSuccess && proc.terminationStatus != 0 { return nil }
            return String(data: data, encoding: .utf8)
        }
    }

    public static func shouldThrottleBackgroundHelper(
        executableName: String,
        activeGameRunningSeconds: TimeInterval?
    ) -> Bool {
        let lower = executableName
            .replacingOccurrences(of: "\\", with: "/")
            .split(separator: "/")
            .last
            .map { String($0).trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
            ?? executableName.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let alwaysBackgroundExes: Set<String> = [
            "plugplay.exe", "rpcss.exe", "csrss.exe",
            "svchost.exe", "conhost.exe",
            "explorer.exe"
        ]
        if RunnerPolicy.background.contains(lower) || alwaysBackgroundExes.contains(lower) || lower.hasPrefix("explorer.exe ") {
            return true
        }
        if lower == RunnerPolicy.delayedHelper {
            guard let secs = activeGameRunningSeconds else { return false }
            return secs >= Double(RunnerPolicy.throttleAfter)
        }
        if lower == RunnerPolicy.gameHelper {
            return activeGameRunningSeconds != nil
        }
        return false
    }

    /// Puts the runtime's `compat/steam-cef/dwmapi.dll` beside Steam's web helper. Called
    /// repeatedly, because Steam unpacks that folder while it updates itself.
    public static func stageClientShimIfNeeded(plan: MetalLaunchPlan) {
        guard let rawPrefix = plan.environment["WINEPREFIX"], !rawPrefix.isEmpty,
              let runtimeDir = plan.environment["EXEVERY_METAL_RUNTIME_DIR"], !runtimeDir.isEmpty else {
            return
        }
        let fm = FileManager.default
        let clientDir = URL(fileURLWithPath: rawPrefix)
            .appendingPathComponent(RunnerPolicy.shimRoot)
        guard fm.fileExists(atPath: clientDir.path) else {
            return
        }
        let cefDir = clientDir.appendingPathComponent(RunnerPolicy.shimDirectory)
        let srcDwmapi = URL(fileURLWithPath: runtimeDir)
            .appendingPathComponent(RunnerPolicy.shimSource)
        if fm.fileExists(atPath: srcDwmapi.path) {
            try? fm.createDirectory(at: cefDir, withIntermediateDirectories: true)
            let dstDwmapi = cefDir.appendingPathComponent(srcDwmapi.lastPathComponent)
            let srcSize = (try? fm.attributesOfItem(atPath: srcDwmapi.path)[.size] as? NSNumber)?.int64Value ?? -1
            let dstSize = (try? fm.attributesOfItem(atPath: dstDwmapi.path)[.size] as? NSNumber)?.int64Value ?? -2
            if srcSize > 0 && srcSize != dstSize {
                try? fm.removeItem(at: dstDwmapi)
                try? fm.copyItem(at: srcDwmapi, to: dstDwmapi)
            }
        }
    }

    public static func isSelfUpdatingLauncherTarget(arguments: [String]) -> Bool {
        let launcherExes = RunnerPolicy.clients
        for arg in arguments {
            let base = arg
                .replacingOccurrences(of: "\\", with: "/")
                .split(separator: "/")
                .last
                .map { String($0).trimmingCharacters(in: .whitespacesAndNewlines).lowercased() } ?? ""
            if launcherExes.contains(base) {
                return true
            }
        }
        return false
    }

    public static func didCompleteClientUpdate(
        prefixPath: String,
        since launchStart: Date
    ) -> Bool {
        let logURL = URL(fileURLWithPath: prefixPath)
            .appendingPathComponent(RunnerPolicy.updateLog)
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: logURL.path),
              let mtime = attrs[.modificationDate] as? Date,
              mtime >= launchStart.addingTimeInterval(-2.0),
              let data = try? Data(contentsOf: logURL),
              let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) else {
            return false
        }
        let lines = text
            .split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        let tail = Array(lines.suffix(8))
        guard let lastLine = tail.last, lastLine.hasSuffix("] " + RunnerPolicy.updateEnd) || lastLine == RunnerPolicy.updateEnd else {
            return false
        }
        return tail.contains { line in
            RunnerPolicy.updateMarkers.contains { line.contains($0) }
        }
    }

    private static let defaultBackgroundOnlyExes: Set<String> = Set([
        "explorer.exe", "winedevice.exe", "services.exe", "plugplay.exe",
        "csrss.exe", "smss.exe", "wininit.exe", "winlogon.exe",
        "rpcss.exe", "svchost.exe", "lsass.exe", "conhost.exe", "winmgmt.exe",
        "mscorsvw.exe",
        "crashpad_handler.exe", "winecfg.exe"
    ] + RunnerPolicy.hidden)

    public static func shouldRelaunchAfterClientUpdate(
        plan: MetalLaunchPlan,
        launchStart: Date
    ) -> Bool {
        let shouldRestart = plan.arguments.contains { arg in
            arg.replacingOccurrences(of: "\\", with: "/")
                .split(separator: "/")
                .last
                .map { String($0).lowercased() } == RunnerPolicy.restartClient
        }
        guard shouldRestart,
              let rawPrefix = plan.environment["WINEPREFIX"], !rawPrefix.isEmpty else {
            return false
        }
        let prefixPath = URL(fileURLWithPath: rawPrefix).standardizedFileURL.resolvingSymlinksInPath().path
        guard didCompleteClientUpdate(prefixPath: prefixPath, since: launchStart) else {
            return false
        }
        stageClientShimIfNeeded(plan: plan)
        Thread.sleep(forTimeInterval: 3.0)
        let snapshot = inspectPrefixProcesses(
            prefixPath: prefixPath,
            backgroundOnlyExes: defaultBackgroundOnlyExes
        )
        return snapshot.foregroundPids.isEmpty
    }

    /// Programs an installer left running when it ended that have a window on screen: the
    /// user still has them, as on Windows. Those without a window are not counted, so one
    /// that never exits (a tray agent) cannot hold the install open.
    public static func installerProgramsWithWindows(prefixPath: String) -> [pid_t] {
        let snapshot = inspectPrefixProcesses(prefixPath: prefixPath, backgroundOnlyExes: defaultBackgroundOnlyExes)
        guard !snapshot.foregroundPids.isEmpty,
              let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] else {
            return []
        }
        var withWindows = Set<pid_t>()
        let pids = Set(snapshot.foregroundPids)
        for w in list {
            guard let ownerPid = w[kCGWindowOwnerPID as String] as? Int, pids.contains(pid_t(ownerPid)),
                  let bounds = w[kCGWindowBounds as String] as? [String: Any] else { continue }
            let width = (bounds["Width"] as? NSNumber)?.doubleValue ?? 0
            let height = (bounds["Height"] as? NSNumber)?.doubleValue ?? 0
            if width >= 80 && height >= 40 { withWindows.insert(pid_t(ownerPid)) }
        }
        return withWindows.sorted()
    }

    /// Whether the prefix still runs a program other than Wine's background
    /// services.
    public static func prefixHasForegroundPrograms(prefixPath: String) -> Bool {
        !inspectPrefixProcesses(prefixPath: prefixPath, backgroundOnlyExes: defaultBackgroundOnlyExes).foregroundPids.isEmpty
    }

    private static func processHasMainOnScreenWindow(pid: pid_t) -> Bool {
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] else {
            return false
        }
        for w in list {
            guard let ownerPid = w[kCGWindowOwnerPID as String] as? Int,
                  ownerPid == Int(pid),
                  let bounds = w[kCGWindowBounds as String] as? [String: Any] else {
                continue
            }
            let width = (bounds["Width"] as? NSNumber)?.doubleValue ?? 0
            let height = (bounds["Height"] as? NSNumber)?.doubleValue ?? 0
            if width >= 200 && height >= 200 {
                return true
            }
        }
        return false
    }

    /// Which app comes to the front when a program starts is for the app
    /// (`ShellGameHandoff`) and Wine to decide, so this only asks the program itself.
    public static func activateProcess(pid: pid_t) {
        #if canImport(AppKit)
        if let app = NSRunningApplication(processIdentifier: pid) {
            _ = app.activate()
        }
        #endif
    }

    /// Waits after the primary program exited until nothing the user started is left in the
    /// prefix. Process lists only tell when that is; the owned server is stopped by its owner.
    @discardableResult public static func waitForForegroundExitAndCleanupPrefix(
        plan: MetalLaunchPlan, ownedServer: OwnedWineServer? = nil
    ) -> Bool {
        guard let prefix = plan.environment["WINEPREFIX"],
              let ownedServer, ownedServer.matches(prefixPath: prefix) else {
            fputs("EXEVERY_PREFIX_CLEANUP_UNRESOLVED reason=no_owned_server\n", stderr)
            return false
        }
        let prefixPath = URL(fileURLWithPath: prefix).standardizedFileURL.resolvingSymlinksInPath().path
        let backgroundOnlyExes = defaultBackgroundOnlyExes
        let isLauncher = isSelfUpdatingLauncherTarget(arguments: plan.arguments)
        let initialGrace: TimeInterval = isLauncher ? 3.0 : 1.5
        let maxIdlePolls = isLauncher ? 6 : 2
        let idlePollSleep: TimeInterval = isLauncher ? 1.5 : 1.0

        stageClientShimIfNeeded(plan: plan)
        // A launcher may hand over to another process (Battle.net Launcher.exe to Battle.net.exe, Steam after an update).
        Thread.sleep(forTimeInterval: initialGrace)

        var consecutiveIdlePolls = 0
        var consecutiveUnlockedPolls = 0
        while consecutiveIdlePolls < maxIdlePolls {
            let (isIdle, lockHeld): (Bool, Bool) = autoreleasepool {
                capInheritedLogFileDescriptors(maxBytes: 16 * 1024 * 1024)
                stageClientShimIfNeeded(plan: plan)
                let locked = isWineServerLockHeld(prefixPath: prefixPath)
                let snapshot = inspectPrefixProcesses(
                    prefixPath: prefixPath, backgroundOnlyExes: backgroundOnlyExes, wineLoaderPath: plan.wineExecutablePath
                )
                let open = WindowsServices.withoutServices(
                    snapshot.foregroundPids, prefixPath: prefixPath, wineLoaderPath: plan.wineExecutablePath)
                return (open.isEmpty, locked)
            }
            if !lockHeld {
                consecutiveUnlockedPolls += 1
                if consecutiveUnlockedPolls >= 2 {
                    break
                }
            } else {
                consecutiveUnlockedPolls = 0
            }
            if isIdle {
                consecutiveIdlePolls += 1
                if consecutiveIdlePolls < maxIdlePolls {
                    Thread.sleep(forTimeInterval: idlePollSleep)
                }
            } else {
                consecutiveIdlePolls = 0
                Thread.sleep(forTimeInterval: 2.5)
            }
        }

        return ownedServer.stop()
    }

    public static func allowedWorkingDirectoryPrefixes(forPrefixPath prefixPath: String) -> [String] {
        guard !prefixPath.isEmpty else { return [] }
        let rawPrefixURL = URL(fileURLWithPath: prefixPath).standardizedFileURL
        let stdPrefixURL = rawPrefixURL.resolvingSymlinksInPath()
        var prefixes: [String] = []
        func addAllowed(_ raw: String) {
            let trimmed = raw.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            guard !trimmed.isEmpty else { return }
            let normalized = "/" + trimmed
            let forbidden: Set<String> = [
                "/", "/Users", "/Volumes", "/System", "/Library", "/private", "/var", "/tmp"
            ]
            if forbidden.contains(normalized) {
                return
            }
            if !prefixes.contains(normalized) {
                prefixes.append(normalized)
            }
        }

        addAllowed(rawPrefixURL.path)
        addAllowed(stdPrefixURL.path)

        let rawInstanceURL = rawPrefixURL.deletingLastPathComponent()
        let stdInstanceURL = stdPrefixURL.deletingLastPathComponent()
        if rawInstanceURL.deletingLastPathComponent().lastPathComponent == "instances" {
            addAllowed(rawInstanceURL.path)
        }
        if stdInstanceURL.deletingLastPathComponent().lastPathComponent == "instances" {
            addAllowed(stdInstanceURL.path)
        }

        // A mapped drive can be used by multiple environments. Only the
        // prefix and its own instance directory identify a process by cwd.
        return prefixes
    }

    public static func pathMatchesAllowedPrefix(_ candidatePath: String, allowedPrefixes: [String]) -> Bool {
        guard !candidatePath.isEmpty, !allowedPrefixes.isEmpty else { return false }
        let rawNorm = URL(fileURLWithPath: candidatePath).standardizedFileURL.path
        let resolvedNorm = URL(fileURLWithPath: candidatePath).standardizedFileURL.resolvingSymlinksInPath().path
        for allowed in allowedPrefixes {
            if rawNorm == allowed || rawNorm.hasPrefix(allowed + "/")
                || resolvedNorm == allowed || resolvedNorm.hasPrefix(allowed + "/") {
                return true
            }
        }
        return false
    }

    public static func extractWinePrefix(fromPsEwwLine line: String) -> String? {
        guard let range = line.range(of: "WINEPREFIX=") else { return nil }
        let after = String(line[range.upperBound...])
        guard !after.isEmpty else { return nil }
        let bytes = Array(after.utf8)
        var endIndex = bytes.count
        var i = 0
        while i < bytes.count {
            if bytes[i] == UInt8(ascii: " ") {
                var j = i + 1
                while j < bytes.count && bytes[j] == UInt8(ascii: " ") {
                    j += 1
                }
                var k = j
                while k < bytes.count {
                    let b = bytes[k]
                    let isUpper = (b >= UInt8(ascii: "A") && b <= UInt8(ascii: "Z"))
                    let isDigit = (b >= UInt8(ascii: "0") && b <= UInt8(ascii: "9"))
                    let isUnderscore = (b == UInt8(ascii: "_"))
                    if isUpper || isDigit || isUnderscore {
                        k += 1
                    } else {
                        break
                    }
                }
                if k > j && k < bytes.count && bytes[k] == UInt8(ascii: "=") {
                    endIndex = i
                    break
                }
            }
            i += 1
        }
        let rawVal = String(decoding: bytes[0..<endIndex], as: UTF8.self)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return rawVal.isEmpty ? nil : rawVal
    }

    /// Facts about a list of PIDs from `ps -p` or `lsof -p`. Both exit nonzero when a listed
    /// PID has gone, though what they print about the rest is complete. A strict read
    /// therefore asks again about the PIDs still alive, and fails only when the tool keeps
    /// failing for processes that do exist.
    public static func pidFacts(
        executablePath: String, pids: [pid_t], requireReadable: Bool,
        arguments: (String) -> [String],
        exists: (pid_t) -> Bool = processExists
    ) -> String? {
        let csv = { (list: [pid_t]) in list.map(String.init).joined(separator: ",") }
        guard requireReadable else {
            return runCommandCapturingOutput(executablePath: executablePath, arguments: arguments(csv(pids)))
        }
        var remaining = pids
        for attempt in 0..<4 {
            if attempt > 0 { usleep(150_000) }
            if let text = runCommandCapturingOutput(
                executablePath: executablePath, arguments: arguments(csv(remaining)), requireSuccess: true
            ) { return text }
            let alive = remaining.filter(exists)
            if alive.isEmpty { return "" }
            // Nothing exited, so the failure was not a vanished PID; a zombie
            // still answers kill(0), so give its parent a moment to reap it.
            remaining = alive
        }
        return nil
    }

    public static func inspectPrefixProcesses(
        prefixPath: String,
        backgroundOnlyExes: Set<String>? = nil,
        requireReadable: Bool = false,
        wineLoaderPath: String? = nil
    ) -> (foregroundPids: [pid_t], backgroundPids: [pid_t]) {
        return autoreleasepool {
            guard !prefixPath.isEmpty,
                  let output = runCommandCapturingOutput(
                      executablePath: "/bin/ps",
                      arguments: ["-axo", "pid=,args="], requireSuccess: requireReadable
                  ) else {
                if requireReadable { markCleanupCensusUnreadable() }
                return ([], [])
            }

            let selfPid = getpid()
            let loaderImage = wineLoaderPath.flatMap { path in
                path.hasPrefix("/") ? canonicalPath(path) : nil
            }
            var wineCandidates: [(pid: pid_t, baseLower: String)] = []
            for rawLine in output.split(separator: "\n") {
                let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                guard let spaceIdx = line.firstIndex(where: { $0.isWhitespace }),
                      let pid = pid_t(line[..<spaceIdx]),
                      pid != selfPid else {
                    continue
                }
                let comm = String(line[spaceIdx...]).trimmingCharacters(in: .whitespacesAndNewlines)
                let lower = comm.lowercased()
                if lower.contains("exevery-metal-runner") {
                    continue
                }
                let isWineBinary = lower.hasSuffix(".exe")
                    || lower.contains(".exe ")
                    || lower.contains(".exe\"")
                    || lower.contains("wine64")
                    || lower.contains("/wine ")
                    || lower.hasSuffix("/wine")
                // Wine may set argv[0] to a Windows image without an .exe suffix.
                // Match the native loader from the launch plan before checking prefix membership.
                guard isWineBinary || processRunsImage(pid: pid, path: loaderImage) else {
                    continue
                }
                let cleanExe = extractProcessExecutableBase(fromCommandLine: comm)
                guard !cleanExe.isEmpty, cleanExe != "wineserver" else {
                    continue
                }
                wineCandidates.append((pid: pid, baseLower: cleanExe))
            }

            guard !wineCandidates.isEmpty else {
                return ([], [])
            }

            let candidatePids = wineCandidates.map(\.pid)
            let rawPrefixNorm = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
            let stdPrefixNorm = URL(fileURLWithPath: prefixPath).standardizedFileURL.resolvingSymlinksInPath().path

            var envPrefixByPid: [pid_t: String] = [:]
            if let psEwwText = pidFacts(
                executablePath: "/bin/ps", pids: candidatePids, requireReadable: requireReadable,
                arguments: { ["eww", "-o", "pid=,command=", "-p", $0] }
            ) {
                for raw in psEwwText.split(separator: "\n") {
                    let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard let spaceIdx = line.firstIndex(where: { $0.isWhitespace }),
                          let p = pid_t(line[..<spaceIdx]) else {
                        continue
                    }
                    if let wp = extractWinePrefix(fromPsEwwLine: line) {
                        envPrefixByPid[p] = wp
                    }
                }
            } else if requireReadable { markCleanupCensusUnreadable() }

            var cwdByPid: [pid_t: String] = [:]
            if let lsofText = pidFacts(
                executablePath: "/usr/sbin/lsof", pids: candidatePids, requireReadable: requireReadable,
                arguments: { ["-a", "-p", $0, "-d", "cwd", "-Fn"] }
            ) {
                var currentPid: pid_t? = nil
                for raw in lsofText.split(separator: "\n") {
                    if raw.hasPrefix("p"), let p = pid_t(raw.dropFirst()) {
                        currentPid = p
                    } else if raw.hasPrefix("n"), let p = currentPid {
                        cwdByPid[p] = String(raw.dropFirst())
                    }
                }
            } else if requireReadable { markCleanupCensusUnreadable() }

            let allowedPrefixes = allowedWorkingDirectoryPrefixes(forPrefixPath: prefixPath)
            let serverSockets = wineServerLockOwner(prefixPath: prefixPath)
                .map { WineServerConnections.clientSockets(serverPID: $0) } ?? []
            let backgroundOnlyExes = backgroundOnlyExes ?? defaultBackgroundOnlyExes

            var fg: [pid_t] = []
            var bg: [pid_t] = []
            for cand in wineCandidates {
                var inPrefix = false
                if let wp = envPrefixByPid[cand.pid] {
                    let wpNorm = URL(fileURLWithPath: wp).standardizedFileURL.path
                    let wpResolved = URL(fileURLWithPath: wp).standardizedFileURL.resolvingSymlinksInPath().path
                    if wpNorm == rawPrefixNorm || wpNorm == stdPrefixNorm
                        || wpResolved == rawPrefixNorm || wpResolved == stdPrefixNorm {
                        inPrefix = true
                    } else {
                        // Explicitly belongs to a different WINEPREFIX.
                        continue
                    }
                }
                if !inPrefix, let cwd = cwdByPid[cand.pid] {
                    inPrefix = pathMatchesAllowedPrefix(cwd, allowedPrefixes: allowedPrefixes)
                }
                if !inPrefix {
                    inPrefix = WineServerConnections.contains(clientPID: cand.pid, in: serverSockets)
                }
                guard inPrefix else {
                    continue
                }
                // steamwebhelper.exe belongs to steam.exe; left alone, it counts as background.
                if backgroundOnlyExes.contains(cand.baseLower) || cand.baseLower == RunnerPolicy.gameHelper {
                    bg.append(cand.pid)
                } else {
                    fg.append(cand.pid)
                }
            }
            return (fg, bg)
        }
    }

    /// The path the kernel reports for a running image. Foundation's
    /// `resolvingSymlinksInPath` drops `/private` from `/private/tmp` and
    /// `/private/var`, which would never match.
    public static func canonicalPath(_ path: String) -> String {
        guard let real = realpath(path, nil) else { return path }
        defer { free(real) }
        return String(cString: real)
    }

    private static func processRunsImage(pid: pid_t, path: String?) -> Bool {
        guard let path else { return false }
        var buffer = [UInt8](repeating: 0, count: 4 * Int(MAXPATHLEN))
        guard proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0 else { return false }
        return String(decoding: buffer.prefix(while: { $0 != 0 }), as: UTF8.self) == path
    }

    /// Truncates stdout and stderr when they are regular files larger than `maxBytes`, as when a
    /// Wine process repeats an error endlessly.
    public static func capInheritedLogFileDescriptors(maxBytes: off_t) {
        for fd in [STDOUT_FILENO, STDERR_FILENO] {
            var st = stat()
            if fstat(fd, &st) == 0, (st.st_mode & S_IFMT) == S_IFREG, st.st_size > maxBytes {
                _ = ftruncate(fd, 0)
                _ = lseek(fd, 0, SEEK_SET)
            }
        }
    }

    // MARK: - External drives and fonts

    public typealias PersistedExternalDriveRecord = ExternalDriveRecord

    public static func isExcludedSystemOrDmgVolumeName(_ name: String) -> Bool {
        VolumePolicy.excluded(name)
    }

    private static func inferDataDirFromPrefixPath(_ prefixPath: String) -> URL {
        if let dataDirectory = ProcessInfo.processInfo.environment["EXEVERY_DATA_DIR"], !dataDirectory.isEmpty {
            return URL(fileURLWithPath: dataDirectory, isDirectory: true).standardizedFileURL
        }
        let prefixURL = URL(fileURLWithPath: prefixPath).standardizedFileURL
        let parent = prefixURL.deletingLastPathComponent()
        let gp = parent.deletingLastPathComponent()
        if gp.lastPathComponent == "instances" {
            return gp.deletingLastPathComponent()
        }
        if parent.lastPathComponent == "prefixes" || parent.lastPathComponent == "store-prefixes" {
            return gp
        }
        // A prefix kept somewhere of its own: what belongs to it stays beside it.
        return parent
    }

    public static func syncExternalDrivesForPrefix(prefixPath: String) {
        guard !prefixPath.isEmpty else { return }
        let fm = FileManager.default
        let prefixURL = URL(fileURLWithPath: prefixPath, isDirectory: true)
        guard let links = DriveLinks(prefixURL) else { return }

        let dataDirURL = inferDataDirFromPrefixPath(prefixPath)
        let extJsonURL = dataDirURL.appendingPathComponent("external-drives.json")
        let volumesRootPath = ProcessInfo.processInfo.environment["EXEVERY_EXTERNAL_VOLUMES_ROOT"]
            .flatMap { $0.isEmpty ? nil : $0 } ?? "/Volumes"
        let volumesRootURL = URL(fileURLWithPath: volumesRootPath, isDirectory: true)
        let entries = (try? fm.contentsOfDirectory(atPath: volumesRootURL.path)) ?? []
        var detected: [(name: String, hostPath: String)] = []
        for rawName in entries.sorted() {
            let name = rawName.precomposedStringWithCanonicalMapping
            if isExcludedSystemOrDmgVolumeName(name) { continue }
            let url = volumesRootURL.appendingPathComponent(rawName)
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: url.path, isDirectory: &isDir), isDir.boolValue,
                  url.resolvingSymlinksInPath().path != "/",
                  volumesRootPath != "/Volumes" || VolumePolicy.isMounted(url.path, in: volumesRootPath),
                  !fm.fileExists(atPath: url.appendingPathComponent(".exevery-storage.json").path) else { continue }
            detected.append((name, url.path))
        }
        guard let persisted = try? VolumePolicy.update(at: extJsonURL, edit: { records in
            VolumePolicy.pin(&records, detected: detected, root: volumesRootURL)
            return records
        }) else { return }
        var activeMounts: [(letter: String, name: String, hostPath: String)] = []
        for item in persisted where item.autoMount {
            var isDir: ObjCBool = false
            guard let letter = VolumePolicy.letter(item.driveLetter), !item.hostPath.isEmpty,
                  fm.fileExists(atPath: item.hostPath, isDirectory: &isDir), isDir.boolValue else { continue }
            activeMounts.append((letter: letter, name: item.name, hostPath: item.hostPath))
        }

        var driveRegLines: [(String, String)] = []
        for mount in activeMounts {
            let letterLow = mount.letter.lowercased()
            if links.mount(letter: letterLow, name: mount.name, path: mount.hostPath, records: persisted) {
                driveRegLines.append((letterLow, "hd"))
            }
        }
        if !driveRegLines.isEmpty {
            links.updateRegistry([("c", "hd"), ("z", "hd")] + driveRegLines)
        }
    }

    private static func readUInt16BE(_ data: Data, _ offset: Int) -> UInt16 {
        return (UInt16(data[offset]) << 8) | UInt16(data[offset + 1])
    }

    private static func readUInt32BE(_ data: Data, _ offset: Int) -> UInt32 {
        return (UInt32(data[offset]) << 24)
            | (UInt32(data[offset + 1]) << 16)
            | (UInt32(data[offset + 2]) << 8)
            | UInt32(data[offset + 3])
    }

    private static func writeUInt16BE(_ data: inout Data, _ offset: Int, _ val: UInt16) {
        data[offset] = UInt8((val >> 8) & 0xFF)
        data[offset + 1] = UInt8(val & 0xFF)
    }

    private static func writeUInt32BE(_ data: inout Data, _ offset: Int, _ val: UInt32) {
        data[offset] = UInt8((val >> 24) & 0xFF)
        data[offset + 1] = UInt8((val >> 16) & 0xFF)
        data[offset + 2] = UInt8((val >> 8) & 0xFF)
        data[offset + 3] = UInt8(val & 0xFF)
    }

    private static func sfntTableChecksum(_ data: Data) -> UInt32 {
        var sum: UInt32 = 0
        var padded = data
        let rem = padded.count % 4
        if rem != 0 {
            padded.append(Data( count: 4 - rem))
        }
        let count = padded.count
        var idx = 0
        while idx < count {
            let word = readUInt32BE(padded, idx)
            sum = sum &+ word
            idx += 4
        }
        return sum
    }

    private static func encodeKoreanMacCP949Bytes(_ s: String) -> Data {
        var out = Data()
        for ch in s {
            switch ch {
            case "맑": out.append(contentsOf: [0xB8, 0xBC])
            case "은": out.append(contentsOf: [0xC0, 0xBA])
            case "고": out.append(contentsOf: [0xB0, 0xED])
            case "딕": out.append(contentsOf: [0xB5, 0xF1])
            case "굴": out.append(contentsOf: [0xB1, 0xBC])
            case "림": out.append(contentsOf: [0xB8, 0xB2])
            case "체": out.append(contentsOf: [0xC3, 0xBC])
            case "돋": out.append(contentsOf: [0xB5, 0xB8])
            case "움": out.append(contentsOf: [0xBF, 0xF2])
            case "바": out.append(contentsOf: [0xB9, 0xD9])
            case "탕": out.append(contentsOf: [0xC5, 0xC1])
            default:
                if let ascii = ch.asciiValue {
                    out.append(ascii)
                } else {
                    out.append(UInt8(ascii: "?"))
                }
            }
        }
        return out
    }

    public static func synthesizeKoreanSfntFontData(
        sourceData raw: Data,
        faceIndex: Int,
        enFamily: String,
        koFamily: String,
        psName: String,
        fixedPitch: Bool,
        isBold: Bool
    ) -> Data? {
        guard raw.count >= 12 else { return nil }
        let faceOffset: Int
        if raw.subdata(in: 0..<4) == Data("ttcf".utf8) {
            guard raw.count >= 16 else { return nil }
            let numFonts = Int(readUInt32BE(raw, 8))
            guard numFonts > 0 else { return nil }
            let idx = min(max(0, faceIndex), numFonts - 1)
            let offPos = 12 + idx * 4
            guard offPos + 4 <= raw.count else { return nil }
            faceOffset = Int(readUInt32BE(raw, offPos))
        } else {
            faceOffset = 0
        }
        guard faceOffset + 12 <= raw.count else { return nil }
        let sfntVersion = raw.subdata(in: faceOffset..<(faceOffset + 4))
        let numTables = Int(readUInt16BE(raw, faceOffset + 4))
        guard faceOffset + 12 + numTables * 16 <= raw.count else { return nil }

        let stripTags: Set<String> = [
            "bdat", "bloc", "EBDT", "EBLC", "EBSC", "sbix", "CBDT", "CBLC", "hdmx", "VDMX", "DSIG"
        ]
        var tables: [String: Data] = [:]
        for i in 0..<numTables {
            let rec = faceOffset + 12 + i * 16
            let tagData = raw.subdata(in: rec..<(rec + 4))
            guard let tag = String(data: tagData, encoding: .isoLatin1), !stripTags.contains(tag) else {
                continue
            }
            let tOff = Int(readUInt32BE(raw, rec + 8))
            let tLen = Int(readUInt32BE(raw, rec + 12))
            guard tOff + tLen <= raw.count else { return nil }
            tables[tag] = raw.subdata(in: tOff..<(tOff + tLen))
        }

        guard var head = tables["head"], head.count >= 54 else { return nil }
        let parsedUpem = readUInt16BE(head, 18)
        let upem: UInt16 = parsedUpem > 0 ? parsedUpem : 1000
        writeUInt32BE(&head, 4, 0x00630000)
        writeUInt32BE(&head, 8, 0)
        if fixedPitch {
            writeUInt16BE(&head, 36, 0)
            writeUInt16BE(&head, 40, upem)
        }
        writeUInt16BE(&head, 44, isBold ? 1 : 0)
        tables["head"] = head

        let halfUpem: UInt16 = upem / 2
        let winAsc: UInt16 = UInt16((UInt32(upem) * 856) / 1000)
        let winDesc: UInt16 = upem > winAsc ? (upem - winAsc) : 144
        let negDesc = UInt16(bitPattern: -Int16(winDesc))
        let weightClass: UInt16 = isBold ? 700 : 400
        let fsSelection: UInt16 = isBold ? 0x0020 : 0x0040

        var os2 = tables["OS/2"] ?? Data()
        if os2.count < 96 {
            var synth = Data(count: 96)
            writeUInt16BE(&synth, 0, 3)
            writeUInt16BE(&synth, 2, halfUpem)
            writeUInt16BE(&synth, 4, weightClass)
            writeUInt16BE(&synth, 6, 5)
            writeUInt16BE(&synth, 10, halfUpem)
            writeUInt16BE(&synth, 12, halfUpem)
            writeUInt16BE(&synth, 18, halfUpem)
            writeUInt16BE(&synth, 20, halfUpem)
            writeUInt16BE(&synth, 24, upem / 3)
            writeUInt16BE(&synth, 26, upem / 20)
            writeUInt16BE(&synth, 28, upem / 3)
            let panose: [UInt8] = [2, 11, isBold ? 8 : 5, fixedPitch ? 9 : 2, 2, 2, 3, 2, 2, 7]
            for (idx, b) in panose.enumerated() { synth[32 + idx] = b }
            writeUInt32BE(&synth, 42, 0xA00000FF)
            writeUInt32BE(&synth, 46, 0x10000000)
            synth.replaceSubrange(58..<62, with: Data("PRFX".utf8))
            writeUInt16BE(&synth, 62, fsSelection)
            writeUInt16BE(&synth, 64, 0x0020)
            writeUInt16BE(&synth, 66, 0xFFFF)
            writeUInt16BE(&synth, 68, winAsc)
            writeUInt16BE(&synth, 70, negDesc)
            writeUInt16BE(&synth, 74, winAsc)
            writeUInt16BE(&synth, 76, winDesc)
            writeUInt32BE(&synth, 78, 0x003F01FF)
            writeUInt16BE(&synth, 86, halfUpem)
            writeUInt16BE(&synth, 88, (upem * 7) / 10)
            writeUInt16BE(&synth, 92, 0x0020)
            writeUInt16BE(&synth, 94, 2)
            os2 = synth
        } else {
            writeUInt16BE(&os2, 4, weightClass)
            if fixedPitch {
                writeUInt16BE(&os2, 2, halfUpem)
                os2[35] = 9
                writeUInt16BE(&os2, 68, winAsc)
                writeUInt16BE(&os2, 70, negDesc)
                writeUInt16BE(&os2, 72, 0)
                writeUInt16BE(&os2, 74, winAsc)
                writeUInt16BE(&os2, 76, winDesc)
                if var hhea = tables["hhea"], hhea.count >= 10 {
                    writeUInt16BE(&hhea, 4, winAsc)
                    writeUInt16BE(&hhea, 6, negDesc)
                    writeUInt16BE(&hhea, 8, 0)
                    tables["hhea"] = hhea
                }
            } else {
                os2[35] = 2
            }
            let cp1 = readUInt32BE(os2, 78) | 0x003F01FF
            writeUInt32BE(&os2, 78, cp1)
            writeUInt16BE(&os2, 62, fsSelection)
        }
        tables["OS/2"] = os2

        if var post = tables["post"], post.count >= 16 {
            writeUInt32BE(&post, 12, fixedPitch ? 1 : 0)
            tables["post"] = post
        }

        if let cmap = tables["cmap"], cmap.count >= 4 {
            let numSub = Int(readUInt16BE(cmap, 2))
            if 4 + numSub * 8 <= cmap.count {
                var has3_1 = false
                var fmt4Off: UInt32? = nil
                for i in 0..<numSub {
                    let pos = 4 + i * 8
                    let pid = readUInt16BE(cmap, pos)
                    let eid = readUInt16BE(cmap, pos + 2)
                    let subOff = readUInt32BE(cmap, pos + 4)
                    if pid == 3 && eid == 1 { has3_1 = true }
                    if Int(subOff) + 2 <= cmap.count && readUInt16BE(cmap, Int(subOff)) == 4 && fmt4Off == nil {
                        fmt4Off = subOff
                    }
                }
                if !has3_1, let targetOff = fmt4Off {
                    var recs: [(UInt16, UInt16, UInt32)] = []
                    for i in 0..<numSub {
                        let pos = 4 + i * 8
                        recs.append((readUInt16BE(cmap, pos), readUInt16BE(cmap, pos + 2), readUInt32BE(cmap, pos + 4) + 8))
                    }
                    recs.append((3, 1, targetOff + 8))
                    recs.sort { ($0.0, $0.1) < ($1.0, $1.1) }
                    var newCmap = Data(count: 4 + recs.count * 8)
                    writeUInt16BE(&newCmap, 0, 0)
                    writeUInt16BE(&newCmap, 2, UInt16(recs.count))
                    for (idx, r) in recs.enumerated() {
                        let p = 4 + idx * 8
                        writeUInt16BE(&newCmap, p, r.0)
                        writeUInt16BE(&newCmap, p + 2, r.1)
                        writeUInt32BE(&newCmap, p + 4, r.2)
                    }
                    newCmap.append(cmap.subdata(in: (4 + numSub * 8)..<cmap.count))
                    tables["cmap"] = newCmap
                }
            }
        }

        var gasp = Data(count: 8)
        writeUInt16BE(&gasp, 0, 1)
        writeUInt16BE(&gasp, 2, 1)
        writeUInt16BE(&gasp, 4, 0xFFFF)
        writeUInt16BE(&gasp, 6, 0x000F)
        tables["gasp"] = gasp

        let styleStr = isBold ? "Bold" : "Regular"
        let fullEn = isBold ? "\(enFamily) Bold" : enFamily
        let fullKo = isBold ? "\(koFamily) Bold" : koFamily
        let uniqId = "Exevery:\(psName):2026"
        var nameRecs: [(UInt16, UInt16, UInt16, UInt16, Data)] = []
        for (nid, val) in [
            (UInt16(1), enFamily), (2, styleStr), (3, uniqId), (4, fullEn),
            (5, "Version 99.00"), (6, psName), (16, enFamily), (17, styleStr)
        ] {
            nameRecs.append((1, 0, 0, nid, Data(val.utf8)))
            nameRecs.append((3, 1, 0x0409, nid, val.data(using: .utf16BigEndian) ?? Data()))
        }
        for (nid, val) in [
            (UInt16(1), koFamily), (2, styleStr), (3, uniqId), (4, fullKo),
            (5, "Version 99.00"), (6, psName), (16, koFamily), (17, styleStr)
        ] {
            nameRecs.append((1, 3, 23, nid, encodeKoreanMacCP949Bytes(val)))
            let u16 = val.data(using: .utf16BigEndian) ?? Data()
            for langId: UInt16 in [0x0404, 0x0411, 0x0412, 0x0804] {
                nameRecs.append((3, 1, langId, nid, u16))
            }
        }
        nameRecs.sort { ($0.0, $0.1, $0.2, $0.3) < ($1.0, $1.1, $1.2, $1.3) }
        let strOff = 6 + nameRecs.count * 12
        var nameTbl = Data(count: strOff)
        writeUInt16BE(&nameTbl, 0, 0)
        writeUInt16BE(&nameTbl, 2, UInt16(nameRecs.count))
        writeUInt16BE(&nameTbl, 4, UInt16(strOff))
        var strPool = Data()
        for (idx, r) in nameRecs.enumerated() {
            let p = 6 + idx * 12
            writeUInt16BE(&nameTbl, p, r.0)
            writeUInt16BE(&nameTbl, p + 2, r.1)
            writeUInt16BE(&nameTbl, p + 4, r.2)
            writeUInt16BE(&nameTbl, p + 6, r.3)
            writeUInt16BE(&nameTbl, p + 8, UInt16(r.4.count))
            writeUInt16BE(&nameTbl, p + 10, UInt16(strPool.count))
            strPool.append(r.4)
        }
        nameTbl.append(strPool)
        tables["name"] = nameTbl

        let sortedTags = tables.keys.sorted { a, b in
            Array(a.utf8).lexicographicallyPrecedes(Array(b.utf8))
        }
        let nTables = UInt16(sortedTags.count)
        var maxPow2: UInt16 = 1
        var entrySel: UInt16 = 0
        while (maxPow2 << 1) <= nTables {
            maxPow2 <<= 1
            entrySel += 1
        }
        let searchRange = maxPow2 * 16
        let rangeShift = nTables * 16 - searchRange
        let dirSize = 12 + Int(nTables) * 16
        var out = Data(count: dirSize)
        out.replaceSubrange(0..<4, with: sfntVersion)
        writeUInt16BE(&out, 4, nTables)
        writeUInt16BE(&out, 6, searchRange)
        writeUInt16BE(&out, 8, entrySel)
        writeUInt16BE(&out, 10, rangeShift)

        var headOff: Int? = nil
        for (idx, tag) in sortedTags.enumerated() {
            guard let tData = tables[tag] else { continue }
            let tOff = out.count
            if tag == "head" { headOff = tOff }
            let csum = sfntTableChecksum(tData)
            let recPos = 12 + idx * 16
            out.replaceSubrange(recPos..<(recPos + 4), with: Data(tag.utf8))
            writeUInt32BE(&out, recPos + 4, csum)
            writeUInt32BE(&out, recPos + 8, UInt32(tOff))
            writeUInt32BE(&out, recPos + 12, UInt32(tData.count))
            out.append(tData)
            let pad = (4 - (tData.count % 4)) % 4
            if pad > 0 { out.append(Data(count: pad)) }
        }
        if let hOff = headOff, hOff + 12 <= out.count {
            let totalSum = sfntTableChecksum(out)
            let adj = 0xB1B0AFBA &- totalSum
            writeUInt32BE(&out, hOff + 8, adj)
        }
        return out
    }

    /// The font files a prefix gets: Korean, Japanese and Chinese names, and the Windows UI fonts.
    public static let cjkFontFiles: [String] = [
        "malgun.ttf", "malgunbd.ttf", "gulim.ttf", "gulimche.ttf",
        "dotum.ttf", "dotumche.ttf", "batang.ttf",
        "meiryo.ttf", "meiryob.ttf", "msgothic.ttf", "mspgothic.ttf", "msuigothic.ttf",
        "yugothic.ttf", "yugothb.ttf",
        "msyh.ttf", "msyhbd.ttf", "simsun.ttf", "nsimsun.ttf", "simhei.ttf",
        "msjh.ttf", "msjhbd.ttf", "mingliu.ttf", "pmingliu.ttf",
        "tahoma.ttf", "tahomabd.ttf", "micross.ttf", "segoeui.ttf", "segoeuib.ttf"
    ]

    /// Tahoma, Segoe UI and Microsoft Sans Serif made from a CJK font. A Mac in another language
    /// uses Wine's Tahoma instead, which has the Latin, Greek and Cyrillic letters.
    static let cjkUIFaces: Set<String> = ["tahoma.ttf", "tahomabd.ttf", "micross.ttf", "segoeui.ttf", "segoeuib.ttf"]

    public static func detectHostCjkScript() -> String {
        let env = ProcessInfo.processInfo.environment
        for key in ["EXEVERY_HOST_LANG", "LC_ALL", "LANG"] {
            if let val = env[key]?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(), !val.isEmpty {
                if val.hasPrefix("ja") { return "ja" }
                if val.hasPrefix("zh_tw") || val.hasPrefix("zh-tw") || val.hasPrefix("zh_hk") || val.hasPrefix("zh-hk") || val.contains("hant") {
                    return "zh-tw"
                }
                if val.hasPrefix("zh") { return "zh-cn" }
                if val.hasPrefix("ko") { return "ko" }
            }
        }
        if let explicit = env["EXEVERY_HOST_LANG"], !explicit.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return "neutral"
        }
        // GUI apps usually have no LANG, so the system setting decides.
        let system = Locale.current.identifier.lowercased()
        if system.hasPrefix("ja") { return "ja" }
        if system.hasPrefix("zh") {
            return (system.contains("hant") || system.contains("tw") || system.contains("hk")) ? "zh-tw" : "zh-cn"
        }
        if system.hasPrefix("ko") { return "ko" }
        return "neutral"
    }

    public static func hostOrderedFontLinkChain(hostScript: String) -> String {
        let entries: [String]
        switch hostScript {
        case "ja":
            entries = [
                "meiryo.ttf,Meiryo", "msgothic.ttf,MS Gothic", "malgun.ttf,Malgun Gothic",
                "msyh.ttf,Microsoft YaHei", "msjh.ttf,Microsoft JhengHei", "simsun.ttf,SimSun",
                "gulim.ttf,Gulim", "AppleSDGothicNeo.ttc,Apple SD Gothic Neo"
            ]
        case "zh-cn":
            entries = [
                "msyh.ttf,Microsoft YaHei", "simsun.ttf,SimSun", "simhei.ttf,SimHei",
                "msjh.ttf,Microsoft JhengHei", "meiryo.ttf,Meiryo", "malgun.ttf,Malgun Gothic",
                "msgothic.ttf,MS Gothic", "gulim.ttf,Gulim", "AppleSDGothicNeo.ttc,Apple SD Gothic Neo"
            ]
        case "zh-tw":
            entries = [
                "msjh.ttf,Microsoft JhengHei", "pmingliu.ttf,PMingLiU", "msyh.ttf,Microsoft YaHei",
                "simsun.ttf,SimSun", "meiryo.ttf,Meiryo", "malgun.ttf,Malgun Gothic",
                "msgothic.ttf,MS Gothic", "gulim.ttf,Gulim", "AppleSDGothicNeo.ttc,Apple SD Gothic Neo"
            ]
        default:
            entries = [
                "malgun.ttf,Malgun Gothic", "gulim.ttf,Gulim", "meiryo.ttf,Meiryo",
                "msgothic.ttf,MS Gothic", "msyh.ttf,Microsoft YaHei", "msjh.ttf,Microsoft JhengHei",
                "simsun.ttf,SimSun", "AppleSDGothicNeo.ttc,Apple SD Gothic Neo"
            ]
        }
        return entries.map { "\($0)\\0" }.joined()
    }

    /// Each rewrite the prefix's registry needs, as (old, new) text.
    static let fontSmoothingRegReplacements: [(String, String)] = [
        ("\"FontSmoothing\"=\"0\"", "\"FontSmoothing\"=\"2\""),
        ("\"FontSmoothing\"=\"1\"", "\"FontSmoothing\"=\"2\""),
        ("\"FontSmoothingType\"=dword:00000000", "\"FontSmoothingType\"=dword:00000002"),
        ("\"FontSmoothingType\"=dword:00000001", "\"FontSmoothingType\"=dword:00000002"),
        ("\"FontSmoothingGamma\"=dword:00000000", "\"FontSmoothingGamma\"=dword:00000578"),
        ("\"FontSmoothingOrientation\"=dword:00000000", "\"FontSmoothingOrientation\"=dword:00000001"),
        ("\"RetinaMode\"=\"n\"", "\"RetinaMode\"=\"y\""),
        ("\"RetinaMode\"=\"N\"", "\"RetinaMode\"=\"y\""),
        ("\"RetinaMode\"=\"0\"", "\"RetinaMode\"=\"y\""),
        ("\"DisableEmbeddedBitmaps\"=\"N\"", "\"DisableEmbeddedBitmaps\"=\"Y\""),
        ("\"DisableEmbeddedBitmaps\"=\"n\"", "\"DisableEmbeddedBitmaps\"=\"Y\""),
        ("00,00,00,00,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00", "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00"),
        ("00,00,00,01,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00", "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00"),
        ("\"MS Shell Dlg\"=\"NanumGothic\"", "\"MS Shell Dlg\"=\"Malgun Gothic\""),
        ("\"MS Shell Dlg 2\"=\"NanumGothic\"", "\"MS Shell Dlg 2\"=\"Malgun Gothic\""),
        ("\"Tahoma\"=\"NanumGothic\"", "\"Tahoma\"=\"Malgun Gothic\""),
        ("\"Segoe UI\"=\"NanumGothic\"", "\"Segoe UI\"=\"Malgun Gothic\""),
        ("\"Microsoft Sans Serif\"=\"NanumGothic\"", "\"Microsoft Sans Serif\"=\"Malgun Gothic\""),
        ("\"MS Sans Serif\"=\"NanumGothic\"", "\"MS Sans Serif\"=\"Malgun Gothic\""),
        ("\"Arial\"=\"NanumGothic\"", "\"Arial\"=\"Malgun Gothic\""),
        ("\"System\"=\"NanumGothic\"", "\"System\"=\"Malgun Gothic\""),
        ("\"Malgun Gothic\"=\"NanumGothic\"", "\"Malgun Gothic\"=\"Malgun Gothic\""),
        ("\"Gulim\"=\"NanumGothic\"", "\"Gulim\"=\"Gulim\""),
        ("\"GulimChe\"=\"NanumGothic\"", "\"GulimChe\"=\"GulimChe\""),
        ("\"Dotum\"=\"NanumGothic\"", "\"Dotum\"=\"Dotum\""),
        ("\"DotumChe\"=\"NanumGothic\"", "\"DotumChe\"=\"DotumChe\""),
        ("\"Batang\"=\"NanumGothic\"", "\"Batang\"=\"Batang\""),
        ("\"BatangChe\"=\"NanumGothic\"", "\"BatangChe\"=\"Batang\""),
        ("\"맑은 고딕\"=\"NanumGothic\"", "\"맑은 고딕\"=\"Malgun Gothic\""),
        ("\"굴림\"=\"NanumGothic\"", "\"굴림\"=\"Gulim\""),
        ("\"굴림체\"=\"NanumGothic\"", "\"굴림체\"=\"GulimChe\""),
        ("\"돋움\"=\"NanumGothic\"", "\"돋움\"=\"Dotum\""),
        ("\"돋움체\"=\"NanumGothic\"", "\"돋움체\"=\"DotumChe\""),
        ("\"바탕\"=\"NanumGothic\"", "\"바탕\"=\"Batang\""),
        ("\"바탕체\"=\"NanumGothic\"", "\"바탕체\"=\"Batang\""),
        ("\"Gungsuh\"=\"NanumGothic\"", "\"Gungsuh\"=\"Batang\""),
        ("\"GungsuhChe\"=\"NanumGothic\"", "\"GungsuhChe\"=\"Batang\""),
        ("\"\\xad74\\xb9bc\"=\"NanumGothic\"", "\"\\xad74\\xb9bc\"=\"Gulim\""),
        ("\"\\xad74\\xb9bc\\xccb4\"=\"NanumGothic\"", "\"\\xad74\\xb9bc\\xccb4\"=\"GulimChe\""),
        ("\"\\xb3cb\\xc6c0\"=\"NanumGothic\"", "\"\\xb3cb\\xc6c0\"=\"Dotum\""),
        ("\"\\xb3cb\\xc6c0\\xccb4\"=\"NanumGothic\"", "\"\\xb3cb\\xc6c0\\xccb4\"=\"DotumChe\""),
        ("\"\\xbc14\\xd0d5\"=\"NanumGothic\"", "\"\\xbc14\\xd0d5\"=\"Batang\""),
        ("\"\\xbc14\\xd0d5\\xccb4\"=\"NanumGothic\"", "\"\\xbc14\\xd0d5\\xccb4\"=\"Batang\""),
        ("\"\\xad81\\xc11c\"=\"NanumGothic\"", "\"\\xad81\\xc11c\"=\"Batang\""),
        ("\"\\xad81\\xc11c\\xccb4\"=\"NanumGothic\"", "\"\\xad81\\xc11c\\xccb4\"=\"Batang\""),
        ("=\"NanumGothic\"", "=\"Malgun Gothic\"")
    ]

    /// The Windows DPI for an app's display limit; the same rule as the core's
    /// `windows_dpi_for_display_limit`. A limit shrinks the pixels Windows is
    /// given, so a fixed 200% could leave a desktop too small for a launcher's
    /// window.
    public static func windowsDPI(forDisplayLimit limit: String) -> Int {
        displayLimitSize(limit, display: mainDisplayPixels).map(windowsDPI(forSize:)) ?? 192
    }

    /// The DPI of a program with its own limit, nil when it sees the whole display;
    /// as the core's `windows_dpi_for_program_limit`.
    static func windowsDPI(forProgramLimit limit: String, display: () -> (Int, Int)? = mainDisplayPixels) -> Int? {
        guard let size = displayLimitSize(limit, display: display) else { return nil }
        if let whole = display(), size.0 > whole.0 || size.1 > whole.1 { return nil }
        return windowsDPI(forSize: size)
    }

    private static func windowsDPI(forSize size: (Int, Int)) -> Int {
        [192, 168, 144, 120].first { size.0 * 96 / $0 >= 1280 && size.1 * 96 / $0 >= 720 } ?? 96
    }

    /// The pixels a limit comes to, nil for the whole display. A share of the display is
    /// never under 640x480.
    static func displayLimitSize(_ limit: String, display: () -> (Int, Int)?) -> (Int, Int)? {
        let limit = limit.trimmingCharacters(in: .whitespaces).lowercased()
        if limit.hasSuffix("%") {
            guard let share = Int(limit.dropLast()), (10...99).contains(share),
                  let (width, height) = display(), width > 0, height > 0 else { return nil }
            let percent = max(share, (64_000 + width - 1) / width, (48_000 + height - 1) / height)
            return percent < 100 ? (width * percent / 100 & ~1, height * percent / 100 & ~1) : nil
        }
        let parts = limit.split(separator: "x")
        guard parts.count == 2, let width = Int(parts[0]), let height = Int(parts[1]),
              (640...8192).contains(width), (480...4320).contains(height) else { return nil }
        return (width, height)
    }

    /// The main display's real pixels.
    public static func mainDisplayPixels() -> (Int, Int)? {
        CGDisplayCopyDisplayMode(CGMainDisplayID()).map { ($0.pixelWidth, $0.pixelHeight) }
    }

    /// The limit is read from the overlay's settings file, which holds the
    /// app's current one.
    public static func windowsDPI(prefixPath: String) -> Int {
        let conf = URL(fileURLWithPath: prefixPath, isDirectory: true)
            .appendingPathComponent(".exevery-runtime-links/stats-overlay.conf")
        guard let text = try? String(contentsOf: conf, encoding: .utf8) else { return 192 }
        for line in text.split(separator: "\n") where line.hasPrefix("display_resolution_limit=") {
            return windowsDPI(forDisplayLimit: String(line.dropFirst("display_resolution_limit=".count)))
        }
        return 192
    }

    public static func replaceFontSmoothingInRegContent(_ content: String, dpi: Int = 192) -> (String, Bool) {
        let logPixels = String(format: "\"LogPixels\"=dword:%08x", dpi)
        // A registry file is megabytes and holds Korean text, which puts Foundation's
        // search on its slow path. A byte search finds the few replacements that apply,
        // usually none.
        let bytes = Data(content.utf8)
        var updated = content
        for (old, new) in fontSmoothingRegReplacements where bytes.range(of: Data(old.utf8)) != nil {
            updated = updated.replacingOccurrences(of: old, with: new)
        }
        for other in [96, 120, 144, 168, 192] where other != dpi {
            let stale = String(format: "\"LogPixels\"=dword:%08x", other)
            if bytes.range(of: Data(stale.utf8)) != nil {
                updated = updated.replacingOccurrences(of: stale, with: logPixels)
            }
        }

        let requiredDesktopKeys: [(String, String)] = [
            ("\"FontSmoothing\"=", "\"FontSmoothing\"=\"2\""),
            ("\"FontSmoothingType\"=", "\"FontSmoothingType\"=dword:00000002"),
            ("\"FontSmoothingGamma\"=", "\"FontSmoothingGamma\"=dword:00000578"),
            ("\"FontSmoothingOrientation\"=", "\"FontSmoothingOrientation\"=dword:00000001"),
            ("\"LogPixels\"=", logPixels)
        ]

        if let secRange = updated.range(of: "[Control Panel\\\\Desktop]") {
            let lineEnd = updated[secRange.lowerBound...].firstIndex(of: "\n") ?? updated.endIndex
            let nextSecStart = updated[lineEnd...].range(of: "\n[")?.lowerBound ?? updated.endIndex
            let secSlice = updated[lineEnd..<nextSecStart]
            var missingLines = ""
            for (prefix, fullLine) in requiredDesktopKeys {
                if !secSlice.contains(prefix) {
                    missingLines.append("\n\(fullLine)")
                }
            }
            if !missingLines.isEmpty {
                updated.insert(contentsOf: missingLines, at: lineEnd)
            }
        }

        if let macRange = updated.range(of: "[Software\\\\Wine\\\\Mac Driver]") {
            let lineEnd = updated[macRange.lowerBound...].firstIndex(of: "\n") ?? updated.endIndex
            let nextSecStart = updated[lineEnd...].range(of: "\n[")?.lowerBound ?? updated.endIndex
            let secSlice = updated[lineEnd..<nextSecStart]
            if !secSlice.contains("\"RetinaMode\"=") {
                updated.insert(contentsOf: "\n\"RetinaMode\"=\"y\"", at: lineEnd)
            }
        }

        return (updated, updated != content)
    }

    public static func ensureWindowsNtCurrentVersionMetadataInSystemReg(sysRegURL: URL) {
        let marker = "# Exevery Windows NT CurrentVersion Metadata v1"
        var regText = (try? String(contentsOf: sysRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n"
        var changed = false
        if !regText.contains(marker) {
            if !regText.hasSuffix("\n") { regText.append("\n") }
            regText.append("""

            \(marker)
            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion] 1760000000
            "CurrentBuild"="19045"
            "CurrentBuildNumber"="19045"
            "ProductName"="Windows 10 Pro"
            "EditionID"="Professional"
            """)
            changed = true
        }
        if changed {
            try? regText.write(to: sysRegURL, atomically: true, encoding: .utf8)
        }
    }

    /// Takes out the compatibility layer that made every program DPI-aware, which
    /// older versions wrote as the default value of `AppCompatFlags\Layers`. A layer
    /// set for one program has its path as the name and stays.
    public static func droppingGlobalDpiAwareLayer(_ reg: String) -> String {
        reg.replacingOccurrences(of: "\n@=\"HIGHDPIAWARE\"", with: "")
    }

    public static func ensureClearTypeFontSmoothingInPrefixRegs(prefixPath: String) {
        guard !prefixPath.isEmpty else { return }
        let dpi = windowsDPI(prefixPath: prefixPath)
        let prefixURL = URL(fileURLWithPath: prefixPath, isDirectory: true)
        try? FileManager.default.createDirectory(at: prefixURL, withIntermediateDirectories: true)

        let userRegURL = prefixURL.appendingPathComponent("user.reg")
        let sysRegURL = prefixURL.appendingPathComponent("system.reg")
        let userDefRegURL = prefixURL.appendingPathComponent("userdef.reg")
        let hostScript = detectHostCjkScript()
        let primaryUiFont: String
        switch hostScript {
        case "ja": primaryUiFont = "Meiryo"
        case "zh-cn": primaryUiFont = "Microsoft YaHei"
        case "zh-tw": primaryUiFont = "Microsoft JhengHei"
        case "ko": primaryUiFont = "Malgun Gothic"
        default: primaryUiFont = "Arial"
        }
        let chain = hostOrderedFontLinkChain(hostScript: hostScript)

        var userReg = (try? String(contentsOf: userRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n"
        var userChanged = false
        if !userReg.contains("# Exevery CJK ClearType FontSmoothing v6") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

            # Exevery CJK ClearType FontSmoothing v5
            # Exevery CJK ClearType FontSmoothing v6
            [Control Panel\\\\Desktop] 1760000000
            "FontSmoothing"="2"
            "FontSmoothingType"=dword:00000002
            "FontSmoothingGamma"=dword:00000578
            "FontSmoothingOrientation"=dword:00000001
            "LogPixels"=dword:000000c0

            [Software\\\\Wine\\\\Mac Driver] 1760000000
            "RetinaMode"="y"

            [Software\\\\Fonts] 1760000000
            "LogPixels"=dword:000000c0

            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
            "LogPixels"=dword:000000c0

            [Software\\\\Wine\\\\Fonts] 1760000000
            "DisableEmbeddedBitmaps"="Y"
            "LogPixels"=dword:000000c0

            [Software\\\\Wine\\\\Fonts\\\\Replacements] 1760000000
            "Arial"="\(primaryUiFont)"
            "Fixedsys"="GulimChe"
            "Microsoft Sans Serif"="\(primaryUiFont)"
            "MS Sans Serif"="\(primaryUiFont)"
            "MS Shell Dlg"="\(primaryUiFont)"
            "MS Shell Dlg 2"="\(primaryUiFont)"
            "Segoe UI"="\(primaryUiFont)"
            "System"="\(primaryUiFont)"
            "Tahoma"="\(primaryUiFont)"
            """)
            userChanged = true
        }
        let (patchedUser, inPlaceUserChanged) = replaceFontSmoothingInRegContent(
            droppingGlobalDpiAwareLayer(userReg), dpi: dpi)
        if userChanged || inPlaceUserChanged || droppingGlobalDpiAwareLayer(userReg) != userReg {
            try? patchedUser.write(to: userRegURL, atomically: true, encoding: .utf8)
        }

        ensureWindowsNtCurrentVersionMetadataInSystemReg(sysRegURL: sysRegURL)
        var sysReg = (try? String(contentsOf: sysRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n"
        var sysChanged = false
        if !sysReg.contains("# Exevery CJK ClearType FontSmoothing v6") {
            if !sysReg.hasSuffix("\n") { sysReg.append("\n") }
            sysReg.append("""

            # Exevery CJK ClearType FontSmoothing v5
            # Exevery CJK ClearType FontSmoothing v6
            [Control Panel\\\\Desktop] 1760000000
            "FontSmoothing"="2"
            "FontSmoothingType"=dword:00000002
            "FontSmoothingGamma"=dword:00000578
            "FontSmoothingOrientation"=dword:00000001
            "LogPixels"=dword:000000c0

            [Software\\\\Wine\\\\Mac Driver] 1760000000
            "RetinaMode"="y"

            [Software\\\\Fonts] 1760000000
            "LogPixels"=dword:000000c0

            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
            "LogPixels"=dword:000000c0

            [System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts] 1760000000
            "LogPixels"=dword:000000c0
            """)
            sysChanged = true
        }
        if !sysReg.contains("# Exevery CJK FontSubstitutes and FontLink v6") {
            if !sysReg.hasSuffix("\n") { sysReg.append("\n") }
            sysReg.append("""

            # Exevery CJK FontSubstitutes and FontLink v6
            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontSubstitutes] 1700000000
            "MS Shell Dlg"="\(primaryUiFont)"
            "MS Shell Dlg 2"="\(primaryUiFont)"
            "Tahoma"="\(primaryUiFont)"
            "Segoe UI"="\(primaryUiFont)"
            "Microsoft Sans Serif"="\(primaryUiFont)"
            "MS Sans Serif"="\(primaryUiFont)"
            "Arial"="\(primaryUiFont)"
            "System"="\(primaryUiFont)"
            "Fixedsys"="GulimChe"
            "Malgun Gothic"="Malgun Gothic"
            "맑은 고딕"="맑은 고딕"
            "Gulim"="Gulim"
            "굴림"="굴림"
            "GulimChe"="GulimChe"
            "굴림체"="굴림체"
            "Dotum"="Dotum"
            "돋움"="돋움"
            "DotumChe"="DotumChe"
            "돋움체"="돋움체"
            "Batang"="Batang"
            "바탕"="바탕"
            "MS Gothic"="MS Gothic"
            "MS PGothic"="MS PGothic"
            "MS UI Gothic"="MS UI Gothic"
            "Meiryo"="Meiryo"
            "Meiryo UI"="Meiryo"
            "Yu Gothic"="Yu Gothic"
            "Yu Gothic UI"="Yu Gothic"
            "ＭＳ ゴシック"="MS Gothic"
            "ＭＳ Ｐゴシック"="MS PGothic"
            "メイリオ"="Meiryo"
            "游ゴシック"="Yu Gothic"
            "Microsoft YaHei"="Microsoft YaHei"
            "Microsoft YaHei UI"="Microsoft YaHei"
            "微软雅黑"="Microsoft YaHei"
            "SimSun"="SimSun"
            "NSimSun"="NSimSun"
            "SimHei"="SimHei"
            "宋体"="SimSun"
            "新宋体"="NSimSun"
            "黑体"="SimHei"
            "Microsoft JhengHei"="Microsoft JhengHei"
            "Microsoft JhengHei UI"="Microsoft JhengHei"
            "微軟正黑體"="Microsoft JhengHei"
            "MingLiU"="MingLiU"
            "PMingLiU"="PMingLiU"
            "細明體"="MingLiU"
            "新細明體"="PMingLiU"

            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\Fonts] 1700000000
            "Malgun Gothic (TrueType)"="malgun.ttf"
            "Malgun Gothic Bold (TrueType)"="malgunbd.ttf"
            "맑은 고딕 (TrueType)"="malgun.ttf"
            "Gulim (TrueType)"="gulim.ttf"
            "굴림 (TrueType)"="gulim.ttf"
            "GulimChe (TrueType)"="gulimche.ttf"
            "굴림체 (TrueType)"="gulimche.ttf"
            "Dotum (TrueType)"="dotum.ttf"
            "돋움 (TrueType)"="dotum.ttf"
            "DotumChe (TrueType)"="dotumche.ttf"
            "돋움체 (TrueType)"="dotumche.ttf"
            "Batang (TrueType)"="batang.ttf"
            "바탕 (TrueType)"="batang.ttf"
            "Meiryo (TrueType)"="meiryo.ttf"
            "Meiryo Bold (TrueType)"="meiryob.ttf"
            "メイリオ (TrueType)"="meiryo.ttf"
            "MS Gothic (TrueType)"="msgothic.ttf"
            "ＭＳ ゴシック (TrueType)"="msgothic.ttf"
            "MS PGothic (TrueType)"="mspgothic.ttf"
            "ＭＳ Ｐゴシック (TrueType)"="mspgothic.ttf"
            "MS UI Gothic (TrueType)"="msuigothic.ttf"
            "Yu Gothic (TrueType)"="yugothic.ttf"
            "Yu Gothic Bold (TrueType)"="yugothb.ttf"
            "游ゴシック (TrueType)"="yugothic.ttf"
            "Microsoft YaHei (TrueType)"="msyh.ttf"
            "Microsoft YaHei Bold (TrueType)"="msyhbd.ttf"
            "微软雅黑 (TrueType)"="msyh.ttf"
            "SimSun (TrueType)"="simsun.ttf"
            "宋体 (TrueType)"="simsun.ttf"
            "NSimSun (TrueType)"="nsimsun.ttf"
            "新宋体 (TrueType)"="nsimsun.ttf"
            "SimHei (TrueType)"="simhei.ttf"
            "黑体 (TrueType)"="simhei.ttf"
            "Microsoft JhengHei (TrueType)"="msjh.ttf"
            "Microsoft JhengHei Bold (TrueType)"="msjhbd.ttf"
            "微軟正黑體 (TrueType)"="msjh.ttf"
            "MingLiU (TrueType)"="mingliu.ttf"
            "細明體 (TrueType)"="mingliu.ttf"
            "PMingLiU (TrueType)"="pmingliu.ttf"
            "新細明體 (TrueType)"="pmingliu.ttf"
            "Tahoma (TrueType)"="tahoma.ttf"
            "Tahoma Bold (TrueType)"="tahomabd.ttf"
            "Microsoft Sans Serif (TrueType)"="micross.ttf"
            "Segoe UI (TrueType)"="segoeui.ttf"
            "Segoe UI Bold (TrueType)"="segoeuib.ttf"
            "Apple SD Gothic Neo (TrueType)"="AppleSDGothicNeo.ttc"

            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontLink\\\\SystemLink] 1700000000
            "Tahoma"=str(7):"\(chain)"
            "MS Shell Dlg"=str(7):"\(chain)"
            "MS Shell Dlg 2"=str(7):"\(chain)"
            "Microsoft Sans Serif"=str(7):"\(chain)"
            "MS Sans Serif"=str(7):"\(chain)"
            "Lucida Grande"=str(7):"\(chain)"
            "Lucida Sans Unicode"=str(7):"\(chain)"
            "Arial"=str(7):"\(chain)"
            "Segoe UI"=str(7):"\(chain)"
            "System"=str(7):"\(chain)"
            "Verdana"=str(7):"\(chain)"
            "Trebuchet MS"=str(7):"\(chain)"
            "Fixedsys"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(chain)"
            "Consolas"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(chain)"
            "Courier New"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(chain)"
            "MS Gothic"=str(7):"msgothic.ttf,MS Gothic\\0meiryo.ttf,Meiryo\\0\(chain)"
            "MS PGothic"=str(7):"mspgothic.ttf,MS PGothic\\0meiryo.ttf,Meiryo\\0\(chain)"
            "MS UI Gothic"=str(7):"msuigothic.ttf,MS UI Gothic\\0meiryo.ttf,Meiryo\\0\(chain)"
            "Meiryo"=str(7):"meiryo.ttf,Meiryo\\0msgothic.ttf,MS Gothic\\0\(chain)"
            "Yu Gothic"=str(7):"yugothic.ttf,Yu Gothic\\0meiryo.ttf,Meiryo\\0\(chain)"
            "Microsoft YaHei"=str(7):"msyh.ttf,Microsoft YaHei\\0simsun.ttf,SimSun\\0\(chain)"
            "SimSun"=str(7):"simsun.ttf,SimSun\\0msyh.ttf,Microsoft YaHei\\0\(chain)"
            "SimHei"=str(7):"simhei.ttf,SimHei\\0msyh.ttf,Microsoft YaHei\\0\(chain)"
            "Microsoft JhengHei"=str(7):"msjh.ttf,Microsoft JhengHei\\0pmingliu.ttf,PMingLiU\\0\(chain)"
            "MingLiU"=str(7):"mingliu.ttf,MingLiU\\0msjh.ttf,Microsoft JhengHei\\0\(chain)"
            "PMingLiU"=str(7):"pmingliu.ttf,PMingLiU\\0msjh.ttf,Microsoft JhengHei\\0\(chain)"
            "Gulim"=str(7):"gulim.ttf,Gulim\\0malgun.ttf,Malgun Gothic\\0\(chain)"
            "Dotum"=str(7):"dotum.ttf,Dotum\\0malgun.ttf,Malgun Gothic\\0\(chain)"
            "Batang"=str(7):"batang.ttf,Batang\\0malgun.ttf,Malgun Gothic\\0\(chain)"
            "Malgun Gothic"=str(7):"malgun.ttf,Malgun Gothic\\0gulim.ttf,Gulim\\0\(chain)"
            """)
            sysChanged = true
        }
        let (patchedSys, inPlaceSysChanged) = replaceFontSmoothingInRegContent(
            droppingGlobalDpiAwareLayer(sysReg), dpi: dpi)
        if sysChanged || inPlaceSysChanged || droppingGlobalDpiAwareLayer(sysReg) != sysReg {
            try? patchedSys.write(to: sysRegURL, atomically: true, encoding: .utf8)
        }

        var rawDef = (try? String(contentsOf: userDefRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\.Default\n\n"
        var defChanged = false
        if !rawDef.contains("# Exevery CJK ClearType FontSmoothing v6") {
            if !rawDef.hasSuffix("\n") { rawDef.append("\n") }
            rawDef.append("""

            # Exevery CJK ClearType FontSmoothing v6
            [Control Panel\\\\Desktop] 1760000000
            "FontSmoothing"="2"
            "FontSmoothingType"=dword:00000002
            "FontSmoothingGamma"=dword:00000578
            "FontSmoothingOrientation"=dword:00000001
            "LogPixels"=dword:000000c0

            [Software\\\\Wine\\\\Mac Driver] 1760000000
            "RetinaMode"="y"

            [Software\\\\Fonts] 1760000000
            "LogPixels"=dword:000000c0

            [Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
            "LogPixels"=dword:000000c0
            """)
            defChanged = true
        }
        let (patchedDef, inPlaceDefChanged) = replaceFontSmoothingInRegContent(
            droppingGlobalDpiAwareLayer(rawDef), dpi: dpi)
        if defChanged || inPlaceDefChanged || droppingGlobalDpiAwareLayer(rawDef) != rawDef {
            try? patchedDef.write(to: userDefRegURL, atomically: true, encoding: .utf8)
        }

        let compatRegURL = prefixURL.appendingPathComponent(".exevery-runtime-links/host-metal-compat.reg")
        if FileManager.default.fileExists(atPath: compatRegURL.path),
           let rawCompat = try? String(contentsOf: compatRegURL, encoding: .utf8) {
            let (patchedCompat, compatChanged) = replaceFontSmoothingInRegContent(rawCompat, dpi: dpi)
            if compatChanged {
                try? patchedCompat.write(to: compatRegURL, atomically: true, encoding: .utf8)
            }
        }
    }

    /// Puts the CJK and Windows UI fonts into the prefix, made once from the Mac's own fonts and
    /// kept in the app's cache, which `profiles/common/cjk-font-fix.sh` shares.
    public static func ensureCJKFonts(prefixPath: String) {
        guard !prefixPath.isEmpty else { return }
        let fm = FileManager.default
        let prefixURL = URL(fileURLWithPath: prefixPath, isDirectory: true)
        let fontsURL = prefixURL.appendingPathComponent("drive_c/windows/Fonts", isDirectory: true)
        let markerURL = prefixURL.appendingPathComponent(".exevery-cjk-fonts-v6-ready")
        let fontsMarkerURL = fontsURL.appendingPathComponent(".exevery-cjk-fonts-v6-ready")

        let dataDirURL = inferDataDirFromPrefixPath(prefixPath)
        let cacheURL = dataDirURL.appendingPathComponent("cache/korean-fonts-v6", isDirectory: true)
        let cacheMarkerURL = cacheURL.appendingPathComponent(".exevery-cjk-fonts-v6-ready")

        // The fonts are in place already; the display and font smoothing values are still checked.
        if fm.fileExists(atPath: markerURL.path),
           fm.fileExists(atPath: fontsMarkerURL.path),
           fm.fileExists(atPath: cacheMarkerURL.path) {
            ensureClearTypeFontSmoothingInPrefixRegs(prefixPath: prefixPath)
            return
        }

        try? fm.createDirectory(at: fontsURL, withIntermediateDirectories: true)

        if !fm.fileExists(atPath: cacheMarkerURL.path)
            || !cjkFontFiles.allSatisfy({ fm.fileExists(atPath: cacheURL.appendingPathComponent($0).path) }) {
            try? fm.createDirectory(at: cacheURL, withIntermediateDirectories: true)
            let gothicCandidates = [
                "/System/Library/Fonts/AppleSDGothicNeo.ttc",
                "/System/Library/Fonts/Supplemental/AppleGothic.ttf",
                "/System/Library/Fonts/AppleGothic.ttf"
            ]
            let myungjoCandidates = [
                "/System/Library/Fonts/Supplemental/AppleMyungjo.ttf",
                "/System/Library/Fonts/AppleMyungjo.ttf"
            ]
            if let gothicPath = gothicCandidates.first(where: { fm.fileExists(atPath: $0) }),
               let gothicData = try? Data(contentsOf: URL(fileURLWithPath: gothicPath)) {
                let myungjoData = myungjoCandidates
                    .first(where: { fm.fileExists(atPath: $0) })
                    .flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) } ?? gothicData
                let jaRegCandidates = [
                    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
                    "/System/Library/Fonts/Hiragino Sans GB.ttc"
                ]
                let jaRegData = jaRegCandidates
                    .first(where: { fm.fileExists(atPath: $0) })
                    .flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) } ?? gothicData
                let jaBoldCandidates = [
                    "/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc",
                    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"
                ]
                let jaBoldData = jaBoldCandidates
                    .first(where: { fm.fileExists(atPath: $0) })
                    .flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) } ?? jaRegData

                let stHeitiLightPath = "/System/Library/Fonts/STHeiti Light.ttc"
                let stHeitiMedPath = "/System/Library/Fonts/STHeiti Medium.ttc"
                let hiraginoGbPath = "/System/Library/Fonts/Hiragino Sans GB.ttc"
                let zhLightData: Data
                let zhScRegFace: Int
                let zhTcRegFace: Int
                if fm.fileExists(atPath: stHeitiLightPath),
                   let d = try? Data(contentsOf: URL(fileURLWithPath: stHeitiLightPath)) {
                    zhLightData = d
                    zhScRegFace = 1
                    zhTcRegFace = 0
                } else if fm.fileExists(atPath: hiraginoGbPath),
                          let d = try? Data(contentsOf: URL(fileURLWithPath: hiraginoGbPath)) {
                    zhLightData = d
                    zhScRegFace = 0
                    zhTcRegFace = 0
                } else {
                    zhLightData = gothicData
                    zhScRegFace = 0
                    zhTcRegFace = 0
                }

                let zhMedData: Data
                let zhScBoldFace: Int
                let zhTcBoldFace: Int
                if fm.fileExists(atPath: stHeitiMedPath),
                   let d = try? Data(contentsOf: URL(fileURLWithPath: stHeitiMedPath)) {
                    zhMedData = d
                    zhScBoldFace = 1
                    zhTcBoldFace = 0
                } else if fm.fileExists(atPath: hiraginoGbPath),
                          let d = try? Data(contentsOf: URL(fileURLWithPath: hiraginoGbPath)) {
                    zhMedData = d
                    zhScBoldFace = 2
                    zhTcBoldFace = 2
                } else {
                    zhMedData = gothicData
                    zhScBoldFace = 6
                    zhTcBoldFace = 6
                }

                let songtiPath = "/System/Library/Fonts/Supplemental/Songti.ttc"
                let songtiData: Data
                let songtiScFace: Int
                let songtiTcFace: Int
                if fm.fileExists(atPath: songtiPath),
                   let d = try? Data(contentsOf: URL(fileURLWithPath: songtiPath)) {
                    songtiData = d
                    songtiScFace = 6
                    songtiTcFace = 7
                } else {
                    songtiData = zhLightData
                    songtiScFace = zhScRegFace
                    songtiTcFace = zhTcRegFace
                }

                let hostScript = detectHostCjkScript()
                let uiRegData: Data
                let uiRegFace: Int
                let uiBoldData: Data
                let uiBoldFace: Int
                switch hostScript {
                case "ja":
                    uiRegData = jaRegData; uiRegFace = 0; uiBoldData = jaBoldData; uiBoldFace = 0
                case "zh-cn":
                    uiRegData = zhLightData; uiRegFace = zhScRegFace; uiBoldData = zhMedData; uiBoldFace = zhScBoldFace
                case "zh-tw":
                    uiRegData = zhLightData; uiRegFace = zhTcRegFace; uiBoldData = zhMedData; uiBoldFace = zhTcBoldFace
                default:
                    uiRegData = gothicData; uiRegFace = 0; uiBoldData = gothicData; uiBoldFace = 6
                }

                let specs: [(String, Data, Int, String, String, String, Bool, Bool)] = [
                    // Korean (7)
                    ("malgun.ttf", gothicData, 0, "Malgun Gothic", "맑은 고딕", "MalgunGothic", false, false),
                    ("malgunbd.ttf", gothicData, 6, "Malgun Gothic", "맑은 고딕", "MalgunGothicBold", false, true),
                    ("gulim.ttf", gothicData, 0, "Gulim", "굴림", "Gulim", false, false),
                    ("gulimche.ttf", gothicData, 0, "GulimChe", "굴림체", "GulimChe", true, false),
                    ("dotum.ttf", gothicData, 0, "Dotum", "돋움", "Dotum", false, false),
                    ("dotumche.ttf", gothicData, 0, "DotumChe", "돋움체", "DotumChe", true, false),
                    ("batang.ttf", myungjoData, 0, "Batang", "바탕", "Batang", false, false),
                    // Japanese (7)
                    ("meiryo.ttf", jaRegData, 0, "Meiryo", "メイリオ", "Meiryo", false, false),
                    ("meiryob.ttf", jaBoldData, 0, "Meiryo", "メイリオ", "Meiryo-Bold", false, true),
                    ("msgothic.ttf", jaRegData, 0, "MS Gothic", "ＭＳ ゴシック", "MSGothic", true, false),
                    ("mspgothic.ttf", jaRegData, 0, "MS PGothic", "ＭＳ Ｐゴシック", "MSPGothic", false, false),
                    ("msuigothic.ttf", jaRegData, 0, "MS UI Gothic", "MS UI Gothic", "MSUIGothic", false, false),
                    ("yugothic.ttf", jaRegData, 0, "Yu Gothic", "游ゴシック", "YuGothic-Regular", false, false),
                    ("yugothb.ttf", jaBoldData, 0, "Yu Gothic", "游ゴシック", "YuGothic-Bold", false, true),
                    // Simplified Chinese (5)
                    ("msyh.ttf", zhLightData, zhScRegFace, "Microsoft YaHei", "微软雅黑", "MicrosoftYaHei", false, false),
                    ("msyhbd.ttf", zhMedData, zhScBoldFace, "Microsoft YaHei", "微软雅黑", "MicrosoftYaHei-Bold", false, true),
                    ("simsun.ttf", songtiData, songtiScFace, "SimSun", "宋体", "SimSun", false, false),
                    ("nsimsun.ttf", songtiData, songtiScFace, "NSimSun", "新宋体", "NSimSun", true, false),
                    ("simhei.ttf", zhMedData, zhScBoldFace, "SimHei", "黑体", "SimHei", false, false),
                    // Traditional Chinese (4)
                    ("msjh.ttf", zhLightData, zhTcRegFace, "Microsoft JhengHei", "微軟正黑體", "MicrosoftJhengHeiRegular", false, false),
                    ("msjhbd.ttf", zhMedData, zhTcBoldFace, "Microsoft JhengHei", "微軟正黑體", "MicrosoftJhengHeiBold", false, true),
                    ("mingliu.ttf", songtiData, songtiTcFace, "MingLiU", "細明體", "MingLiU", true, false),
                    ("pmingliu.ttf", songtiData, songtiTcFace, "PMingLiU", "新細明體", "PMingLiU", false, false),
                    // Core UI (5)
                    ("tahoma.ttf", uiRegData, uiRegFace, "Tahoma", "Tahoma", "Tahoma", false, false),
                    ("tahomabd.ttf", uiBoldData, uiBoldFace, "Tahoma", "Tahoma", "Tahoma-Bold", false, true),
                    ("micross.ttf", uiRegData, uiRegFace, "Microsoft Sans Serif", "Microsoft Sans Serif", "MicrosoftSansSerif", false, false),
                    ("segoeui.ttf", uiRegData, uiRegFace, "Segoe UI", "Segoe UI", "SegoeUI", false, false),
                    ("segoeuib.ttf", uiBoldData, uiBoldFace, "Segoe UI", "Segoe UI", "SegoeUI-Bold", false, true)
                ]
                for (fname, srcData, faceIdx, enFam, koFam, psName, fixedPitch, isBold) in specs {
                    if let ttfData = synthesizeKoreanSfntFontData(
                        sourceData: srcData,
                        faceIndex: faceIdx,
                        enFamily: enFam,
                        koFamily: koFam,
                        psName: psName,
                        fixedPitch: fixedPitch,
                        isBold: isBold
                    ) {
                        try? ttfData.write(to: cacheURL.appendingPathComponent(fname), options: .atomic)
                    }
                }
                try? "v6\n".write(to: cacheMarkerURL, atomically: true, encoding: .utf8)
            }
        }

        let neutral = detectHostCjkScript() == "neutral"
        for fname in cjkFontFiles where !(neutral && cjkUIFaces.contains(fname)) {
            let src = cacheURL.appendingPathComponent(fname).path
            let dst = fontsURL.appendingPathComponent(fname).path
            if fm.fileExists(atPath: src) && (!fm.fileExists(atPath: markerURL.path) || !fm.fileExists(atPath: dst)) {
                _ = cloneOrCopyFile(from: src, to: dst)
            }
        }
        let sdPath = "/System/Library/Fonts/AppleSDGothicNeo.ttc"
        let sdDst = fontsURL.appendingPathComponent("AppleSDGothicNeo.ttc").path
        if fm.fileExists(atPath: sdPath) && !fm.fileExists(atPath: sdDst) {
            _ = cloneOrCopyFile(from: sdPath, to: sdDst)
        }

        ensureClearTypeFontSmoothingInPrefixRegs(prefixPath: prefixPath)

        try? "v6\n".write(to: markerURL, atomically: true, encoding: .utf8)
        try? "v6\n".write(to: fontsMarkerURL, atomically: true, encoding: .utf8)
    }
}
