import CryptoKit
import Foundation

public enum ShellRuntimePaths {
    public static func resolveMigratedUserDefaultString(
        forKey key: String,
        standardDefaults: UserDefaults = .standard,
        legacySuiteNames: [String] = ShellIdentity.current.earlierBundleIdentifiers
    ) -> String? {
        if let current = standardDefaults.string(forKey: key), !current.isEmpty {
            return current
        }
        for suiteName in legacySuiteNames {
            if let suite = UserDefaults(suiteName: suiteName),
               let legacyValue = suite.string(forKey: key),
               !legacyValue.isEmpty {
                standardDefaults.set(legacyValue, forKey: key)
                return legacyValue
            }
        }
        return nil
    }

    /// True when `executablePath` sits at `<Name>.app/Contents/MacOS/<exe>`:
    /// an app bundle, whose resources are flat under Contents/Resources (see
    /// scripts/build-app.sh), and not a SwiftPM binary in a checkout.
    public static func isRunningFromAppBundle(
        executablePath: String = CommandLine.arguments[0]
    ) -> Bool {
        let macOSDir = URL(fileURLWithPath: executablePath, isDirectory: false)
            .standardizedFileURL
            .deletingLastPathComponent()
        let contentsDir = macOSDir.deletingLastPathComponent()
        let bundleDir = contentsDir.deletingLastPathComponent()
        return macOSDir.lastPathComponent == "MacOS"
            && contentsDir.lastPathComponent == "Contents"
            && bundleDir.pathExtension == "app"
    }

    public static func packageDirectory(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        executablePath: String = CommandLine.arguments[0]
    ) -> URL {
        if let override = environment["EXEVERY_MACOS_SHELL_PACKAGE_DIR"], !override.isEmpty {
            return URL(fileURLWithPath: override, isDirectory: true)
        }
        if isRunningFromAppBundle(executablePath: executablePath) {
            return URL(fileURLWithPath: executablePath, isDirectory: false)
                .standardizedFileURL
                .deletingLastPathComponent() // MacOS
                .deletingLastPathComponent() // Contents
                .appendingPathComponent("Resources", isDirectory: true)
        }
        // From the binary's path, walk up to the folder with Package.swift (the macos-shell package).
        var candidate = URL(fileURLWithPath: executablePath, isDirectory: false)
            .standardizedFileURL
            .deletingLastPathComponent()
        for _ in 0..<8 {
            if FileManager.default.fileExists(atPath: candidate.appendingPathComponent("Package.swift").path) {
                return candidate
            }
            let parent = candidate.deletingLastPathComponent()
            if parent == candidate { break }
            candidate = parent
        }
        return URL(fileURLWithPath: executablePath, isDirectory: false)
            .standardizedFileURL
            .deletingLastPathComponent()
    }

    /// True when `packageDirectory` is a bundle's Contents/Resources rather than the
    /// macos-shell package in a checkout. Told from the URL alone, so a directory
    /// given by EXEVERY_MACOS_SHELL_PACKAGE_DIR gets the same answer.
    public static func isBundleResourcesDirectory(_ packageDirectory: URL) -> Bool {
        let standardized = packageDirectory.standardizedFileURL
        return standardized.lastPathComponent == "Resources"
            && standardized.deletingLastPathComponent().lastPathComponent == "Contents"
    }

    public static func repoRoot(packageDirectory: URL) -> URL {
        if isBundleResourcesDirectory(packageDirectory) {
            // profiles/, runtimes/, bin/ and web-ui/ are directly in Resources.
            return packageDirectory
        }
        return packageDirectory
            .standardizedFileURL
            .deletingLastPathComponent()
            .deletingLastPathComponent()
    }

    public static func openSourceNoticesURL(packageDirectory: URL) -> URL {
        return repoRoot(packageDirectory: packageDirectory)
            .appendingPathComponent("THIRD_PARTY_NOTICES.md", isDirectory: false)
    }

    public static func exeveryCoreExecutableURL(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        packageDirectory: URL
    ) -> URL {
        if let override = environment["EXEVERY_CORE_PATH"], !override.isEmpty {
            return URL(fileURLWithPath: override, isDirectory: false)
        }
        if isBundleResourcesDirectory(packageDirectory) {
            return packageDirectory
                .appendingPathComponent("bin", isDirectory: true)
                .appendingPathComponent("exevery-core", isDirectory: false)
        }
        let root = repoRoot(packageDirectory: packageDirectory)
        let releaseCandidate = root
            .appendingPathComponent("target", isDirectory: true)
            .appendingPathComponent("release", isDirectory: true)
            .appendingPathComponent("exevery-core", isDirectory: false)
        let debugCandidate = root
            .appendingPathComponent("target", isDirectory: true)
            .appendingPathComponent("debug", isDirectory: true)
            .appendingPathComponent("exevery-core", isDirectory: false)
        return resolvePreferredBinaryURL(
            candidates: [releaseCandidate, debugCandidate],
            fallback: releaseCandidate
        )
    }

    public struct ResolvedExeveryDataDirectory: Equatable, Sendable {
        public let url: URL
        /// True when `EXEVERY_DATA_DIR` was set to a non-empty value.
        public let isExplicitEnvironmentOverride: Bool
    }

    public static func resolveExeveryDataDirectory(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        packageDirectory: URL,
        applicationSupportDirectory: URL? = nil
    ) -> ResolvedExeveryDataDirectory {
        let appSupport = applicationSupportDirectory
            ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
                .appendingPathComponent("Library", isDirectory: true)
                .appendingPathComponent("Application Support", isDirectory: true)
        let exeveryRoot = appSupport.appendingPathComponent(ShellIdentity.current.dataFolder, isDirectory: true)
        if let envDataDir = nonEmptyEnvironmentValue("EXEVERY_DATA_DIR", environment: environment) {
            return ResolvedExeveryDataDirectory(
                url: URL(fileURLWithPath: envDataDir, isDirectory: true),
                isExplicitEnvironmentOverride: true
            )
        }
        let exeveryDataCandidate = exeveryRoot.appendingPathComponent("data", isDirectory: true)
        let exeveryData = FileManager.default.fileExists(atPath: exeveryDataCandidate.path)
            ? exeveryDataCandidate
            : exeveryRoot
        ShellIdentity.current.prepareDataFolder(appSupport, exeveryData)
        return ResolvedExeveryDataDirectory(url: exeveryData, isExplicitEnvironmentOverride: false)
    }

    /// A path in this app's folder in Application Support.
    public static func appFolder(_ path: String) -> URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/\(ShellIdentity.current.dataFolder)/\(path)", isDirectory: false)
    }

    public static func defaultBridgeContext(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        packageDirectory: URL,
        applicationSupportDirectory: URL? = nil
    ) -> ShellHTTPBridgeContext {
        let root = repoRoot(packageDirectory: packageDirectory)
        let appSupport = applicationSupportDirectory
            ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
                .appendingPathComponent("Library", isDirectory: true)
                .appendingPathComponent("Application Support", isDirectory: true)
        let exeveryRoot = appSupport.appendingPathComponent(ShellIdentity.current.dataFolder, isDirectory: true)
        let resolvedData = resolveExeveryDataDirectory(
            environment: environment,
            packageDirectory: packageDirectory,
            applicationSupportDirectory: applicationSupportDirectory
        )
        let exeveryData = resolvedData.url
        let defaultCacheDir = exeveryRoot.appendingPathComponent("runtimes", isDirectory: true)
        let runtimeCacheDirectory = nonEmptyEnvironmentValue("EXEVERY_RUNTIME_CACHE_DIR", environment: environment)
            .map { URL(fileURLWithPath: $0, isDirectory: true) }
            ?? defaultCacheDir
        let metalRunnerPath: String
        if isBundleResourcesDirectory(packageDirectory) {
            // scripts/build-app.sh puts the runner in Resources/bin.
            let binDir = root.appendingPathComponent("bin", isDirectory: true)
            metalRunnerPath = nonEmptyEnvironmentValue("EXEVERY_METAL_RUNNER_PATH", environment: environment)
                ?? nonEmptyEnvironmentValue("EXEVERY_METAL_RUNNER_BIN", environment: environment)
                ?? binDir.appendingPathComponent("exevery-metal-runner", isDirectory: false).path
        } else {
            let metalRunnerDirectory = root
                .appendingPathComponent("apps", isDirectory: true)
                .appendingPathComponent("exevery-metal-runner", isDirectory: true)
            let metalRunnerCandidates: [URL] = [
                metalRunnerDirectory.appendingPathComponent(".build/release/exevery-metal-runner"),
                metalRunnerDirectory.appendingPathComponent(".build/arm64-apple-macosx/release/exevery-metal-runner"),
                root.appendingPathComponent("target/release/exevery-metal-runner"),
                metalRunnerDirectory.appendingPathComponent(".build/debug/exevery-metal-runner"),
                metalRunnerDirectory.appendingPathComponent(".build/arm64-apple-macosx/debug/exevery-metal-runner"),
                root.appendingPathComponent("target/debug/exevery-metal-runner")
            ]
            metalRunnerPath = nonEmptyEnvironmentValue("EXEVERY_METAL_RUNNER_PATH", environment: environment)
                ?? nonEmptyEnvironmentValue("EXEVERY_METAL_RUNNER_BIN", environment: environment)
                ?? resolvePreferredBinaryURL(
                    candidates: metalRunnerCandidates,
                    fallback: metalRunnerCandidates[0]
                ).path
        }

        let resolvedMetalRuntimeDirectory = resolveMetalRuntimeDirectory(
            configuredDirectory: nil,
            runtimeCacheDirectory: runtimeCacheDirectory.path,
            defaultCacheDirectory: defaultCacheDir.path,
            environment: environment
        )

        let profilesDir = nonEmptyEnvironmentValue("EXEVERY_PROFILES_DIR", environment: environment)
            ?? root.appendingPathComponent("profiles", isDirectory: true).path

        return ShellHTTPBridgeContext(
            profilesDirectory: profilesDir,
            dataDirectory: exeveryData.path,
            runtimesDirectory: root.appendingPathComponent("runtimes", isDirectory: true).path,
            runtimeCacheDirectory: runtimeCacheDirectory.path,
            metalRunnerPath: FileManager.default.fileExists(atPath: metalRunnerPath) ? metalRunnerPath : nil,
            metalRuntimeDirectory: resolvedMetalRuntimeDirectory
        )
    }

    /// A build directory (`debug`, `release`) can have been cleaned away: returns the same
    /// executable from the one that is left, when there is one.
    public static func resolveExistingExecutableURL(_ url: URL) -> URL {
        let resolvedPath = resolveExistingExecutablePath(url.path)
        if resolvedPath == url.path {
            return url
        }
        return URL(fileURLWithPath: resolvedPath, isDirectory: false)
    }

    public static func isHostMetalRuntimeReady(atPath directoryPath: String?) -> Bool {
        guard let dir = directoryPath?.trimmingCharacters(in: .whitespacesAndNewlines), !dir.isEmpty else {
            return false
        }
        let fm = FileManager.default
        let dirURL = URL(fileURLWithPath: dir, isDirectory: true)
        let wine = dirURL.appendingPathComponent("bin/wine").path
        let wine64 = dirURL.appendingPathComponent("bin/wine64").path
        let subWine = dirURL.appendingPathComponent("wine/bin/wine").path
        let subWine64 = dirURL.appendingPathComponent("wine/bin/wine64").path
        return fm.fileExists(atPath: wine) || fm.fileExists(atPath: wine64)
            || fm.fileExists(atPath: subWine) || fm.fileExists(atPath: subWine64)
    }

    /// The host-metal runtime: ARM64-native Wine + FEX. Mirrors
    /// `ARM64_FEX_RUNTIME_ID` in `exevery-core/src/host_metal_policy.rs`.
    public static let hostMetalRuntimeID = "exevery-macos-arm64-fex-wine-v1"

    /// The one revision of it that this app runs (not Wine's version). Mirrors
    /// `ARM64_FEX_REVISION` in `exevery-core/src/host_metal_policy.rs`; core
    /// checks again before launch.
    public static let hostMetalDefaultRevision = "2027.01.02-arm64-fex-r99"
    static let hostMetalActivationStamp = ".exevery-runtime-activation.json"

    private static func isRealDirectory(atPath path: String) -> Bool {
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: path) else { return false }
        return (attrs[.type] as? FileAttributeType) == .typeDirectory
    }

    private static func jsonObject(atPath path: String) -> [String: Any]? {
        guard let data = FileManager.default.contents(atPath: path) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    /// A default-revision bundle the core has verified and activated: a real
    /// `<id>/<revision>` directory whose manifest names that revision, with an
    /// activation stamp that still matches its `wine/runtime.json` and listed files.
    ///
    /// A full check looks at some 5,000 files and the instance list asks on every
    /// poll, so a pass is reused while the stamp, `runtime.json` and the `wine`
    /// directory are the files it checked. A pass older than `activatedBundleCacheTTL`
    /// is checked again beside the answer: on a busy external drive that takes many
    /// seconds, and everything that asks would wait for it.
    /// This only governs what the UI shows: core verifies before every launch.
    public static func isActivatedHostMetalBundle(atPath dir: String, revision: String, now: Date = Date()) -> Bool {
        let key = dir + "\u{0}" + revision
        // Without an earlier pass, queries that come together share one check.
        activatedBundleCacheLock.lock()
        defer { activatedBundleCacheLock.unlock() }
        let fingerprint = activatedBundleFingerprint(atPath: dir)
        if let cached = activatedBundleCache[key], let fingerprint,
           cached.fingerprint == fingerprint {
            if now.timeIntervalSince(cached.verifiedAt) >= activatedBundleCacheTTL,
               activatedBundleRechecks.insert(key).inserted {
                DispatchQueue.global(qos: .utility).async {
                    let ok = verifyActivatedHostMetalBundle(atPath: dir, revision: revision)
                    activatedBundleCacheLock.withLock {
                        activatedBundleRechecks.remove(key)
                        // A replaced bundle has been checked anew in the meantime.
                        guard activatedBundleCache[key]?.fingerprint == fingerprint else { return }
                        activatedBundleCache[key] = ok ? (fingerprint, Date()) : nil
                    }
                }
            }
            return true
        }
        let ok = verifyActivatedHostMetalBundle(atPath: dir, revision: revision)
        if ok, let fingerprint, fingerprint == activatedBundleFingerprint(atPath: dir) {
            activatedBundleCache[key] = (fingerprint, Date())
        } else {
            activatedBundleCache[key] = nil
        }
        return ok
    }

    static let activatedBundleCacheTTL: TimeInterval = 60
    nonisolated(unsafe) private static var activatedBundleCache: [String: (fingerprint: String, verifiedAt: Date)] = [:]
    nonisolated(unsafe) private static var activatedBundleRechecks: Set<String> = []
    private static let activatedBundleCacheLock = NSLock()

    /// Identity of the files a re-activation or a replaced bundle would change.
    private static func activatedBundleFingerprint(atPath dir: String) -> String? {
        var parts: [String] = []
        for path in [dir, dir + "/wine", dir + "/" + hostMetalActivationStamp, dir + "/wine/runtime.json"] {
            var st = stat()
            guard lstat(path, &st) == 0 else { return nil }
            parts.append("\(st.st_dev):\(st.st_ino):\(st.st_size):\(st.st_mtimespec.tv_sec).\(st.st_mtimespec.tv_nsec):\(st.st_ctimespec.tv_sec).\(st.st_ctimespec.tv_nsec)")
        }
        return parts.joined(separator: "|")
    }

    private static func verifyActivatedHostMetalBundle(atPath dir: String, revision: String) -> Bool {
        let wineDir = dir + "/wine"
        guard isRealDirectory(atPath: dir),
              isRealDirectory(atPath: wineDir),
              URL(fileURLWithPath: dir).lastPathComponent == revision,
              isHostMetalRuntimeReady(atPath: dir),
              let manifest = jsonObject(atPath: dir + "/runtime-manifest.json"),
              manifest["id"] as? String == hostMetalRuntimeID,
              manifest["revision"] as? String == revision,
              manifest["backend"] as? String == "host-metal-v1",
              let stamp = jsonObject(atPath: dir + "/" + hostMetalActivationStamp),
              stamp["runtime_id"] as? String == hostMetalRuntimeID,
              stamp["revision"] as? String == revision,
              let expected = stamp["runtime_json_sha256"] as? String,
              let runtimeJSONData = FileManager.default.contents(atPath: wineDir + "/runtime.json"),
              let runtimeJSON = (try? JSONSerialization.jsonObject(with: runtimeJSONData)) as? [String: Any],
              runtimeJSON["schema_version"] as? Int == 2,
              runtimeJSON["runtime_id"] as? String == hostMetalRuntimeID,
              runtimeJSON["revision"] as? String == revision,
              runtimeJSON["apple_gptk_redistributables_included"] as? Bool == false,
              let files = runtimeJSON["files"] as? [String: [String: Any]],
              !files.isEmpty
        else {
            return false
        }
        let actual = SHA256.hash(data: runtimeJSONData).map { String(format: "%02x", $0) }.joined()
        guard actual == expected else { return false }
        let canonWine = URL(fileURLWithPath: wineDir).resolvingSymlinksInPath().path
        for (rel, spec) in files {
            if rel.isEmpty || rel.hasPrefix("/") || rel.split(separator: "/").contains("..") {
                return false
            }
            let filePath = wineDir + "/" + rel
            guard let attrs = try? FileManager.default.attributesOfItem(atPath: filePath),
                  (attrs[.type] as? FileAttributeType) == .typeRegular,
                  let expectedSize = (spec["size"] as? NSNumber)?.uint64Value,
                  let actualSize = (attrs[.size] as? NSNumber)?.uint64Value,
                  actualSize == expectedSize
            else {
                return false
            }
            let resolvedPath = URL(fileURLWithPath: filePath).resolvingSymlinksInPath().path
            if !resolvedPath.hasPrefix(canonWine + "/") {
                return false
            }
            if expectedSize <= 65_536,
               let expectedSha = spec["sha256"] as? String,
               let data = FileManager.default.contents(atPath: filePath) {
                let fileSha = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
                if fileSha.lowercased() != expectedSha.lowercased() {
                    return false
                }
            }
        }
        return true
    }

    public static func isValidExplicitHostMetalBundle(atPath dir: String) -> Bool {
        guard isRealDirectory(atPath: dir),
              isRealDirectory(atPath: dir + "/wine"),
              isHostMetalRuntimeReady(atPath: dir)
        else { return false }
        let dirName = URL(fileURLWithPath: dir).resolvingSymlinksInPath().lastPathComponent
        let manifest = jsonObject(atPath: dir + "/runtime-manifest.json")
        if let manifest {
            if manifest["id"] as? String != hostMetalRuntimeID
                || manifest["backend"] as? String != "host-metal-v1" {
                return false
            }
        }
        let manifestRev = manifest?["revision"] as? String
        let knownDirRev = dirName == hostMetalDefaultRevision ? dirName : nil
        if let mRev = manifestRev, let dRev = knownDirRev, mRev != dRev {
            return false
        }
        guard let rev = manifestRev ?? knownDirRev else { return false }
        // Only the default revision runs.
        return rev == hostMetalDefaultRevision
            && isActivatedHostMetalBundle(atPath: dir, revision: hostMetalDefaultRevision)
    }

    /// The host-metal (ARM64 + FEX) runtime directory: an explicit directory
    /// that is a verified bundle of the default revision, else the activated
    /// default revision in the cache. There is no fallback to another revision:
    /// with no activated default this returns nil and core reports what to do.
    public static func resolveMetalRuntimeDirectory(
        configuredDirectory: String?,
        runtimeCacheDirectory: String,
        defaultCacheDirectory: String? = nil,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> String? {
        let trimmedConfigured = configuredDirectory?.trimmingCharacters(in: .whitespacesAndNewlines)
        if let configured = trimmedConfigured, !configured.isEmpty, isValidExplicitHostMetalBundle(atPath: configured) {
            return configured
        }
        if let envDir = nonEmptyEnvironmentValue("EXEVERY_METAL_RUNTIME_DIR", environment: environment) {
            return isValidExplicitHostMetalBundle(atPath: envDir) ? envDir : nil
        }
        let metalRuntimeSubdir = hostMetalRuntimeID
        var roots = [URL(fileURLWithPath: runtimeCacheDirectory, isDirectory: true)]
        if let defCache = defaultCacheDirectory, !defCache.isEmpty, defCache != runtimeCacheDirectory {
            roots.append(URL(fileURLWithPath: defCache, isDirectory: true))
        }
        for root in roots {
            let base = root.appendingPathComponent(metalRuntimeSubdir, isDirectory: true)
            let dir = base.appendingPathComponent(hostMetalDefaultRevision, isDirectory: true).path
            if isActivatedHostMetalBundle(atPath: dir, revision: hostMetalDefaultRevision) {
                return dir
            }
        }
        // A configured directory that does not exist is passed on to core, which
        // refuses unusable paths at launch.
        if let configured = trimmedConfigured, !configured.isEmpty,
           !FileManager.default.fileExists(atPath: configured) {
            return configured
        }
        return nil
    }

    public static func resolveExistingExecutablePath(_ path: String) -> String {
        let fm = FileManager.default
        if fm.fileExists(atPath: path) {
            return path
        }
        let cargoBuildSegments = ["/target/release/", "/target/debug/"]
        for segment in cargoBuildSegments where path.contains(segment) {
            for replacement in cargoBuildSegments where replacement != segment {
                let candidate = path.replacingOccurrences(of: segment, with: replacement)
                if fm.fileExists(atPath: candidate) {
                    return candidate
                }
            }
        }
        let swiftBuildSegments = [
            "/.build/release/",
            "/.build/arm64-apple-macosx/release/",
            "/.build/debug/",
            "/.build/arm64-apple-macosx/debug/"
        ]
        for segment in swiftBuildSegments where path.contains(segment) {
            for replacement in swiftBuildSegments where replacement != segment {
                let candidate = path.replacingOccurrences(of: segment, with: replacement)
                if fm.fileExists(atPath: candidate) {
                    return candidate
                }
            }
        }
        return path
    }

    private static func resolvePreferredBinaryURL(candidates: [URL], fallback: URL) -> URL {
        let fm = FileManager.default
        let existing = candidates.filter { fm.fileExists(atPath: $0.path) }
        guard !existing.isEmpty else {
            return fallback
        }
        if existing.count == 1 {
            return existing[0]
        }
        var best = existing[0]
        var bestMtime = (try? fm.attributesOfItem(atPath: best.path)[.modificationDate] as? Date) ?? .distantPast
        for candidate in existing.dropFirst() {
            let mtime = (try? fm.attributesOfItem(atPath: candidate.path)[.modificationDate] as? Date) ?? .distantPast
            if mtime > bestMtime {
                best = candidate
                bestMtime = mtime
            }
        }
        return best
    }

    private static func nonEmptyEnvironmentValue(
        _ key: String,
        environment: [String: String]
    ) -> String? {
        guard let value = environment[key]?.trimmingCharacters(in: .whitespacesAndNewlines), !value.isEmpty else {
            return nil
        }
        return value
    }
}
