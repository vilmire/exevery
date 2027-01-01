import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    static let managedPrefixLibraryName = "Exevery Prefixes"

    static func isManagedPrefixLocation(_ prefix: URL) -> Bool {
        let parent = prefix.deletingLastPathComponent()
        return parent.lastPathComponent == managedPrefixLibraryName
            || (parent.lastPathComponent == "library"
                && parent.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent == "prefix-libraries")
    }

    func resolveHostMetalPrefixPath(instanceID: String) -> String {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return Self.invalidInstancePrefixPath(dataDirectory: config.context.dataDirectory)
        }
        return Self.hostMetalPrefixPath(instanceURL: instanceURL)
    }

    /// `hostMetalPrefixPath(instanceURL:instance:)` with the instance record
    /// read from the instance's own `instance.json`.
    static func hostMetalPrefixPath(instanceURL: URL) -> String {
        let obj = (try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")))
            .flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        return hostMetalPrefixPath(instanceURL: instanceURL, instance: obj)
    }

    /// The prefix a host-metal session of this instance runs in, as
    /// exevery-core resolves it (`container/prefix.rs`): `prefix-arm64-fex`, or
    /// `<override>-arm64-fex` beside a prefix override.
    public static func hostMetalPrefixPath(instanceURL: URL, instance obj: [String: Any]?) -> String {
        var base = (obj?["prefix_path_override"] as? String)?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        while base.count > 1 && base.hasSuffix("/") { base.removeLast() }
        if base.isEmpty {
            return instanceURL.appendingPathComponent("prefix-arm64-fex", isDirectory: true).path
        }
        let baseURL = URL(fileURLWithPath: base)
        let name = baseURL.lastPathComponent.isEmpty || base == "/"
            ? "prefix-arm64-fex" : baseURL.lastPathComponent + "-arm64-fex"
        return baseURL.deletingLastPathComponent().appendingPathComponent(name, isDirectory: true).path
    }

    /// Guards the changing values of this file and the icon and store-scan values below.
    static let hostMetalSyncLock = NSLock()
    nonisolated(unsafe) static var storeScanFingerprints: [String: String] = [:]
    /// What the installer-path repair read when it last ran, by instance path.
    nonisolated(unsafe) static var installerHealInputs: [String: String] = [:]
    nonisolated(unsafe) static var inFlightStoreScans: Set<String> = []
    nonisolated(unsafe) static var pendingStoreSyncs: Set<String> = []
    nonisolated(unsafe) static var emptyForegroundSinceByPrefix: [String: TimeInterval] = [:]
    nonisolated(unsafe) static var recentLaunchByPrefix: [String: TimeInterval] = [:]
    /// The runner `container launch-metal` reported for each prefix. While it
    /// boots FEX and Wine there is no wineserver yet, so the runner itself,
    /// checked by prefix and creation identity, says that the app is running.
    nonisolated(unsafe) static var launchRunnerPidByPrefix: [String: LaunchRunnerIdentity] = [:]
    /// Prefixes whose `launch-metal` call has not returned yet. A cold start
    /// takes some 20 s there, before any pid is known.
    nonisolated(unsafe) static var launchInFlightPrefixes: Set<String> = []

    /// When this shell started launching each prefix, until its first window
    /// is on screen. A cold start can show nothing for 40 s; the UI says
    /// "starting" over that span.
    nonisolated(unsafe) static var launchStartedAtByPrefix: [String: TimeInterval] = [:]
    /// An app may never show a window (tray-only, minimized); after this long
    /// it is simply running, rather than starting forever.
    static let launchWindowWaitLimit: TimeInterval = 180

    static func setLaunchInFlight(prefixPath: String, _ inFlight: Bool) {
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        hostMetalSyncLock.lock()
        if inFlight {
            launchInFlightPrefixes.insert(stdPrefix)
            launchStartedAtByPrefix[stdPrefix] = Date().timeIntervalSince1970
        } else {
            launchInFlightPrefixes.remove(stdPrefix)
        }
        hostMetalSyncLock.unlock()
    }

    struct LaunchRunnerIdentity: Equatable {
        let pid: pid_t
        let seconds: UInt64
        let microseconds: UInt64
        let uid: UInt32
    }

    static func launchRunnerIdentity(_ pid: pid_t) -> LaunchRunnerIdentity? {
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.stride)
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        return LaunchRunnerIdentity(pid: pid, seconds: info.pbi_start_tvsec,
            microseconds: info.pbi_start_tvusec, uid: info.pbi_uid)
    }

    static func runnerBelongsToPrefix(_ pid: pid_t, _ prefix: String) -> Bool {
        snapshotActiveWineProcesses(useCache: false).contains { entry in
            entry.pid == pid && entry.isRunner
                && entry.prefix.map { URL(fileURLWithPath: $0).standardizedFileURL.path == prefix } == true
        }
    }

    static func recordLaunchRunnerPid(prefixPath: String, responseBody: Data) {
        guard let object = try? JSONSerialization.jsonObject(with: responseBody) as? [String: Any],
              let pid = (object["pid"] as? NSNumber)?.int32Value, pid > 0 else { return }
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        guard let identity = launchRunnerIdentity(pid),
              runnerBelongsToPrefix(pid, stdPrefix),
              launchRunnerIdentity(pid) == identity else { return }
        hostMetalSyncLock.lock()
        launchRunnerPidByPrefix[stdPrefix] = identity
        hostMetalSyncLock.unlock()
    }

    /// The lock file survives crashes. Only a live writer represents an update.
    static func updatingEnvironment(prefixPath: String) -> Bool {
        let fd = open(prefixPath + "/.exevery-registrations.lock", O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG else { return false }
        return flock(fd, LOCK_SH | LOCK_NB) != 0 && errno == EWOULDBLOCK
    }

    /// Where a launch this shell started stands, while its app has no window
    /// yet: `preparing` while `launch-metal` runs, then `starting_app`.
    /// Nil once a window owned by the prefix's processes is on screen, after
    /// the wait limit, or for an app this shell did not launch.
    static func pendingLaunchPhase(prefixPath: String) -> (phase: String, startedAt: TimeInterval)? {
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        hostMetalSyncLock.lock()
        let startedAt = launchStartedAtByPrefix[stdPrefix]
        let inFlight = launchInFlightPrefixes.contains(stdPrefix)
        hostMetalSyncLock.unlock()
        if updatingEnvironment(prefixPath: stdPrefix) {
            return ("updating_environment", startedAt ?? 0)
        }
        guard let startedAt else { return startedElsewherePhase(stdPrefix: stdPrefix) }
        let windowShown = hasOnScreenWindow(inPrefix: stdPrefix)
        if windowShown || Date().timeIntervalSince1970 - startedAt > launchWindowWaitLimit {
            clearPendingLaunch(prefixPath: prefixPath)
            return nil
        }
        return (inFlight ? "preparing" : "starting_app", startedAt)
    }

    /// Runners that have had a window on screen: from then on simply running,
    /// even when the window leaves the screen (minimized, another Space).
    nonisolated(unsafe) static var runnersThatShowedWindow: Set<pid_t> = []

    /// A launch this shell did not start (Steam's Play button running a Mac
    /// Steam game through exevery-core, a launch from the command line): its
    /// runner's own start time stands in for the launch's, so it too reads as
    /// starting until its first window is on screen, within the same limit.
    static func startedElsewherePhase(stdPrefix: String) -> (phase: String, startedAt: TimeInterval)? {
        guard let runner = snapshotActiveWineProcesses(useCache: true).first(where: { entry in
            entry.isRunner
                && entry.prefix.map { URL(fileURLWithPath: $0).standardizedFileURL.path == stdPrefix } == true
        }), let identity = launchRunnerIdentity(runner.pid) else { return nil }
        hostMetalSyncLock.lock()
        let shown = runnersThatShowedWindow.contains(runner.pid)
        hostMetalSyncLock.unlock()
        if shown { return nil }
        let started = TimeInterval(identity.seconds) + TimeInterval(identity.microseconds) / 1_000_000
        guard Date().timeIntervalSince1970 - started <= launchWindowWaitLimit else { return nil }
        if hasOnScreenWindow(inPrefix: stdPrefix) {
            hostMetalSyncLock.lock()
            // Pids are reused: keep the set to runners that may still be alive.
            if runnersThatShowedWindow.count > 64 { runnersThatShowedWindow.removeAll() }
            runnersThatShowedWindow.insert(runner.pid)
            hostMetalSyncLock.unlock()
            return nil
        }
        return ("starting_app", started)
    }

    static func clearPendingLaunch(prefixPath: String) {
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        hostMetalSyncLock.lock()
        launchStartedAtByPrefix.removeValue(forKey: stdPrefix)
        hostMetalSyncLock.unlock()
    }

    #if canImport(AppKit)
    struct OnScreenWindow {
        let windowId: Int
        let ownerPid: pid_t
        let ownerName: String
        let title: String
        let x: Int, y: Int, width: Int, height: Int
        let layer: Int
    }

    /// Every real window on screen: not below the normal layer, not
    /// transparent, at least 64x64. The one CoreGraphics window reading both
    /// window checks here use (exevery-core's `compat_smoke` applies the same
    /// size and transparency rules).
    static func onScreenWindows() -> [OnScreenWindow] { realWindows([.optionOnScreenOnly, .excludeDesktopElements]) }

    public static func matchingWindowTitles(ownerPID: pid_t, titles: Set<String>) -> Set<String> {
        guard ownerPID > 0, !titles.isEmpty else { return [] }
        return Set(onScreenWindows().compactMap { window in
            guard window.ownerPid == ownerPID, window.layer == 0, !window.title.isEmpty,
                  titles.contains(window.title) else { return nil }
            return window.title
        })
    }

    public static func hasOnScreenWindow(ownerPID: pid_t) -> Bool {
        ownerPID > 0 && onScreenWindows().contains { $0.ownerPid == ownerPID && $0.layer == 0 }
    }

    static func realWindows(_ options: CGWindowListOption) -> [OnScreenWindow] {
        guard let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] else {
            return []
        }
        return list.compactMap { win in
            let layer = (win[kCGWindowLayer as String] as? NSNumber)?.intValue ?? 0
            guard layer >= 0, ((win[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1) > 0.01 else { return nil }
            let bounds = (win[kCGWindowBounds as String] as? [String: Any]) ?? [:]
            let width = (bounds["Width"] as? NSNumber)?.intValue ?? 0
            let height = (bounds["Height"] as? NSNumber)?.intValue ?? 0
            guard width >= 64, height >= 64 else { return nil }
            return OnScreenWindow(
                windowId: (win[kCGWindowNumber as String] as? NSNumber)?.intValue ?? 0,
                ownerPid: (win[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value ?? 0,
                ownerName: (win[kCGWindowOwnerName as String] as? String) ?? "",
                title: (win[kCGWindowName as String] as? String) ?? "",
                x: (bounds["X"] as? NSNumber)?.intValue ?? 0,
                y: (bounds["Y"] as? NSNumber)?.intValue ?? 0,
                width: width, height: height, layer: layer)
        }
    }
    #endif

    /// A real window — on screen, not tiny, not transparent — owned by a
    /// process running in `stdPrefix`. Ownership is read from the owner's
    /// own WINEPREFIX: Wine re-execs each Windows process from a temp copy
    /// named after the .exe (`…/winetemp-…/steamwebhelper.exe`), which the
    /// Wine process snapshot does not recognise as Wine.
    static func hasOnScreenWindow(inPrefix stdPrefix: String) -> Bool {
        #if canImport(AppKit)
        var checked: [pid_t: Bool] = [:]
        for win in onScreenWindows() where win.ownerPid > 0 {
            let inPrefix: Bool
            if let known = checked[win.ownerPid] {
                inPrefix = known
            } else {
                inPrefix = processWinePrefix(pid: win.ownerPid) == stdPrefix
                checked[win.ownerPid] = inPrefix
            }
            if inPrefix { return true }
        }
        return false
        #else
        return false
        #endif
    }

    /// The standardized WINEPREFIX in a process's environment, if any.
    static func processWinePrefix(pid: pid_t) -> String? {
        var mib: [Int32] = [CTL_KERN, KERN_PROCARGS2, pid]
        var size: Int = 0
        guard Darwin.sysctl(&mib, 3, nil, &size, nil, 0) == 0, size > 4, size <= 512 * 1024 else { return nil }
        var buf = [UInt8](repeating: 0, count: size)
        guard Darwin.sysctl(&mib, 3, &buf, &size, nil, 0) == 0 else { return nil }
        let marker = Array("WINEPREFIX=".utf8)
        for chunk in buf[4..<min(size, buf.count)].split(separator: 0, omittingEmptySubsequences: true)
        where chunk.starts(with: marker) {
            let raw = String(decoding: chunk.dropFirst(marker.count), as: UTF8.self)
            return raw.isEmpty ? nil : URL(fileURLWithPath: raw).standardizedFileURL.path
        }
        return nil
    }

    /// Check creation identity on both sides of the uncached ownership read.
    /// Missing evidence and a reused PID both expire the launch hint.
    static func launchedRunnerAlive(stdPrefix: String) -> Bool {
        hostMetalSyncLock.lock()
        let identity = launchRunnerPidByPrefix[stdPrefix]
        let inFlight = launchInFlightPrefixes.contains(stdPrefix)
        hostMetalSyncLock.unlock()
        if inFlight { return true }
        guard let identity else { return false }
        let alive = launchRunnerIdentity(identity.pid) == identity
            && runnerBelongsToPrefix(identity.pid, stdPrefix)
            && launchRunnerIdentity(identity.pid) == identity
        if !alive {
            hostMetalSyncLock.lock()
            if launchRunnerPidByPrefix[stdPrefix] == identity {
                launchRunnerPidByPrefix.removeValue(forKey: stdPrefix)
            }
            hostMetalSyncLock.unlock()
        }
        return alive
    }
    nonisolated(unsafe) static var activeHostMetalInstanceIDs: Set<String> = []
    public struct WineClient: Sendable {
        public let pid: pid_t
        public let arguments: [String]
        public let started: UInt64
    }

    /// Read only argv, preserving empty arguments and their order. Never send
    /// the process environment or unfiltered command line to a caller.
    public static func windowArgumentSummary(pid: pid_t, started: UInt64) -> [[String:Any]]? {
        guard let birth = launchRunnerIdentity(pid), birth.uid == getuid(),
              birth.seconds * 1_000_000 + birth.microseconds == started else { return nil }
        var mib: [Int32] = [CTL_KERN, KERN_PROCARGS2, pid]
        var size = 0
        guard sysctl(&mib,3,nil,&size,nil,0) == 0, size > 4, size <= 512 * 1024 else { return nil }
        var buf = [UInt8](repeating:0,count:size)
        guard sysctl(&mib,3,&buf,&size,nil,0) == 0, size > 4, size <= buf.count,
              launchRunnerIdentity(pid) == birth else { return nil }
        let count = Int(buf.withUnsafeBytes { $0.loadUnaligned(as:Int32.self) })
        guard (1...259).contains(count), let end = buf[4..<size].firstIndex(of:0),
              let image = String(bytes:buf[4..<end],encoding:.utf8), PrefixResidualCensus.isWineImage(image)
        else { return nil }
        var cursor = end + 1
        while cursor < size && buf[cursor] == 0 { cursor += 1 }
        var argv: [String] = []
        for _ in 0..<count {
            guard cursor < size, let stop = buf[cursor..<size].firstIndex(of:0),
                  let arg = String(bytes:buf[cursor..<stop],encoding:.utf8) else { return nil }
            argv.append(arg)
            cursor = stop + 1
        }
        let loaders = ["wine","wine64","wine-preloader","wine64-preloader"]
        while let first = argv.first, loaders.contains((first as NSString).lastPathComponent.lowercased()) {
            argv.removeFirst()
        }
        guard let file = argv.first, file.lowercased().trimmingCharacters(in:CharacterSet(charactersIn:"\"")).hasSuffix(".exe") else { return nil }
        return CoreRedactor.shared.argumentSummary(Array(argv.dropFirst()))
    }

    /// Only clients whose environment identifies this prefix explicitly.
    /// A working directory or the active app is not proof of ownership.
    public static func clients(inPrefix prefix: String) -> [WineClient] {
        let root = URL(fileURLWithPath: prefix).standardizedFileURL.path
        return snapshotActiveWineProcesses(useCache: false).compactMap { item in
            guard !item.isRunner, let path = item.prefix,
                  let birth = launchRunnerIdentity(item.pid), birth.uid == getuid(),
                  URL(fileURLWithPath: path).standardizedFileURL.path == root else { return nil }
            return WineClient(pid: item.pid, arguments: item.argv, started: birth.seconds * 1_000_000 + birth.microseconds)
        }
    }

    /// A window can outlive the bootstrap executable. Only a single live,
    /// matching runner can extend observation to a newer process in its prefix.
    public static func windowClients(inPrefix prefix:String, matches:([String])->Bool,
                                     acceptRun:(UInt64)->Bool = { _ in true },
                                     child:([String],Bool,UInt64)->Bool) -> [WineClient] {
        let root = URL(fileURLWithPath:prefix).standardizedFileURL.path
        let processes = snapshotActiveWineProcesses(useCache:false).filter {
            guard let path = $0.prefix else { return false }
            return URL(fileURLWithPath:path).standardizedFileURL.path == root
        }
        let runners = processes.filter(\.isRunner)
        guard runners.count == 1, let runner = runners.first,
              matches(Array(runner.argv.dropFirst())), let start = launchRunnerIdentity(runner.pid),
              start.uid == getuid() else { return [] }
        let since = start.seconds * 1_000_000 + start.microseconds
        guard acceptRun(since) else { return [] }
        let found: [WineClient] = processes.compactMap { item in
            guard !item.isRunner, let identity = launchRunnerIdentity(item.pid), identity.uid == start.uid else { return nil }
            let born = identity.seconds * 1_000_000 + identity.microseconds
            guard born >= since, item.windowRun == runner.windowRun,
                  child(item.argv,runner.windowRun != nil,born-since) else { return nil }
            return WineClient(pid:item.pid,arguments:item.argv,started:born)
        }
        return launchRunnerIdentity(runner.pid) == start ? found : []
    }

    struct WineProcessSnapshotEntry {
        let pid: pid_t
        let prefix: String?
        let cwd: String?
        let isRunner: Bool
        let argv: [String]
        var windowRun: String? = nil
    }
    /// exevery-metal-runner's one-shot modes: each acts in a session another
    /// runner owns and exits (`ExeveryMetalRunner/main.swift`).
    static let runnerHelperModes: Set<String> = [
        "--window-helper", "--forward-uri", "--forward-exec", "--print-plan-json",
    ]
    nonisolated(unsafe) static var cachedWineProcessSnapshot: (timestamp: TimeInterval, processes: [WineProcessSnapshotEntry])?

    public func resolveEffectiveMetalRuntimeDirectory() -> String? {
        return ShellRuntimePaths.resolveMetalRuntimeDirectory(
            configuredDirectory: config.context.metalRuntimeDirectory,
            runtimeCacheDirectory: config.context.runtimeCacheDirectory
        )
    }

    static func markHostMetalPrefixLaunched(prefixPath: String, instanceID: String? = nil) {
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        let now = Date().timeIntervalSince1970
        hostMetalSyncLock.lock()
        recentLaunchByPrefix[stdPrefix] = now
        emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
        if let instanceID, !instanceID.isEmpty, LibraryRules.bundled?.shell.excludedInstances.contains(instanceID) != true {
            activeHostMetalInstanceIDs.insert(instanceID)
        }
        cachedWineProcessSnapshot = nil
        hostMetalSyncLock.unlock()
    }

    /// Finding a registered game's executable can read an external drive, which may take tens
    /// of seconds or never answer. The list uses what an earlier background lookup found and
    /// asks for a refresh once a new lookup finishes. An empty entry means none was found.
    nonisolated(unsafe) static var registrationIconCache: [String: String] = [:]
    /// Lookups that have not found the game's own icon: its drive is away, the library image is
    /// not open yet, or it is still downloading. They run again after a growing delay, and at
    /// once when a drive appears.
    nonisolated(unsafe) static var registrationIconRetries: [String: (after: Date, delay: TimeInterval)] = [:]
    nonisolated(unsafe) static var registrationIconVolumes: [String] = []
    nonisolated(unsafe) static var pendingIconLookups: Set<String> = []

    static let wineBackgroundSystemExes = Set([
        "services.exe",
        "winedevice.exe",
        "plugplay.exe",
        "csrss.exe",
        "smss.exe",
        "wininit.exe",
        "winlogon.exe",
        "rpcss.exe",
        "svchost.exe",
        "conhost.exe",
        "explorer.exe",
        "wineboot.exe",
        "rundll32.exe",
        "tabtip.exe",
        "chrome_crashpad_handler.exe",
        "crashpad_handler.exe",
    ] + (LibraryRules.bundled?.shell.background ?? []))

    public static func allowedWorkingDirectoryPrefixes(forPrefixPath prefixPath: String) -> [String] {
        guard !prefixPath.isEmpty else { return [] }
        let fm = FileManager.default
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

        let dosdevicesURL = stdPrefixURL.appendingPathComponent("dosdevices", isDirectory: true)
        if let entries = try? fm.contentsOfDirectory(atPath: dosdevicesURL.path) {
            for entry in entries {
                let lower = entry.lowercased()
                guard lower.count == 2,
                      lower.hasSuffix(":"),
                      let driveChar = lower.first,
                      driveChar >= "d" && driveChar <= "y" else {
                    continue
                }
                let linkURL = dosdevicesURL.appendingPathComponent(entry)
                if let dest = try? fm.destinationOfSymbolicLink(atPath: linkURL.path) {
                    let targetURL: URL
                    if dest.hasPrefix("/") {
                        targetURL = URL(fileURLWithPath: dest).standardizedFileURL
                    } else {
                        targetURL = dosdevicesURL.appendingPathComponent(dest).standardizedFileURL
                    }
                    addAllowed(targetURL.path)
                    addAllowed(targetURL.resolvingSymlinksInPath().path)
                }
            }
        }
        return prefixes
    }

    public static func processBelongsToPrefix(
        processPrefix: String?,
        processCwd: String?,
        targetPrefixPath: String
    ) -> Bool {
        guard !targetPrefixPath.isEmpty else { return false }
        let rawTarget = URL(fileURLWithPath: targetPrefixPath).standardizedFileURL.path
        let stdTarget = URL(fileURLWithPath: targetPrefixPath).standardizedFileURL.resolvingSymlinksInPath().path
        if let wp = processPrefix, !wp.isEmpty {
            let rawWp = URL(fileURLWithPath: wp).standardizedFileURL.path
            let stdWp = URL(fileURLWithPath: wp).standardizedFileURL.resolvingSymlinksInPath().path
            return rawWp == rawTarget || rawWp == stdTarget || stdWp == rawTarget || stdWp == stdTarget
        }
        guard let cwd = processCwd, !cwd.isEmpty else { return false }
        let allowed = allowedWorkingDirectoryPrefixes(forPrefixPath: targetPrefixPath)
        let rawCwd = URL(fileURLWithPath: cwd).standardizedFileURL.path
        let stdCwd = URL(fileURLWithPath: cwd).standardizedFileURL.resolvingSymlinksInPath().path
        for prefix in allowed {
            if rawCwd == prefix || rawCwd.hasPrefix(prefix + "/")
                || stdCwd == prefix || stdCwd.hasPrefix(prefix + "/") {
                return true
            }
        }
        return false
    }

    static func readProcessCwd(pid: pid_t) -> String? {
        var vnodeInfo = proc_vnodepathinfo()
        let size = Int32(MemoryLayout<proc_vnodepathinfo>.stride)
        let ret = proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &vnodeInfo, size)
        guard ret == size else { return nil }
        let path = withUnsafePointer(to: &vnodeInfo.pvi_cdir.vip_path) { ptr -> String in
            ptr.withMemoryRebound(to: CChar.self, capacity: Int(MAXPATHLEN)) { cStr in
                String(cString: cStr)
            }
        }
        return path.isEmpty ? nil : path
    }

    static func snapshotActiveWineProcesses(useCache: Bool = true) -> [WineProcessSnapshotEntry] {
        let now = Date().timeIntervalSince1970
        hostMetalSyncLock.lock()
        if useCache, let cached = cachedWineProcessSnapshot, now - cached.timestamp < 0.6 {
            hostMetalSyncLock.unlock()
            return cached.processes
        }
        hostMetalSyncLock.unlock()

        let estCount = Int(proc_listallpids(nil, 0))
        guard estCount > 0 else { return [] }
        var pids = [pid_t](repeating: 0, count: max(estCount * 2, 128))
        let byteSize = Int32(pids.count * MemoryLayout<pid_t>.stride)
        // proc_listallpids returns a PID count, unlike proc_listpids' byte count.
        let actualCount = proc_listallpids(&pids, byteSize)
        guard actualCount > 0 else { return [] }
        let count = min(Int(actualCount), pids.count)

        let selfPid = getpid()
        var results: [WineProcessSnapshotEntry] = []
        for i in 0..<count {
            let pid = pids[i]
            guard pid > 0, pid != selfPid else { continue }
            var mib: [Int32] = [CTL_KERN, KERN_PROCARGS2, pid]
            var size: Int = 0
            guard Darwin.sysctl(&mib, 3, nil, &size, nil, 0) == 0, size > 4, size <= 512 * 1024 else {
                continue
            }
            var buf = [UInt8](repeating: 0, count: size)
            guard Darwin.sysctl(&mib, 3, &buf, &size, nil, 0) == 0 else {
                continue
            }
            let strings = buf[4..<min(size, buf.count)]
                .split(separator: 0, omittingEmptySubsequences: true)
                .compactMap { String(bytes: $0, encoding: .utf8) }
            guard let first = strings.first else { continue }
            let firstLower = first.lowercased()
            if firstLower.hasSuffix("/wineserver") || firstLower == "wineserver" {
                continue
            }
            let isRunnerImage = firstLower.hasSuffix("/exevery-metal-runner") || firstLower == "exevery-metal-runner"
            var windowRun: String?
            var foundPrefix: String?
            var argv: [String] = []
            var inEnv = false
            for idx in 1..<strings.count {
                let s = strings[idx]
                if s.hasPrefix("EXEVERY_WINDOW_RUN=") {
                    let tag = String(s.dropFirst("EXEVERY_WINDOW_RUN=".count))
                    if !tag.isEmpty && tag.utf8.count <= 64 { windowRun = tag }
                    continue
                }
                if s.hasPrefix("WINEPREFIX=") {
                    let rawP = String(s.dropFirst("WINEPREFIX=".count))
                    if !rawP.isEmpty {
                        foundPrefix = URL(fileURLWithPath: rawP).standardizedFileURL.path
                    }
                    inEnv = true
                    continue
                }
                if !inEnv {
                    if let eqIdx = s.firstIndex(of: "="), !s.hasPrefix("-") {
                        let key = s[..<eqIdx]
                        if key.count >= 2 && key.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") }) {
                            inEnv = true
                            continue
                        }
                    }
                    argv.append(s)
                }
            }
            if argv.isEmpty {
                argv.append(first)
            }
            let looksLikeWineOrRunner = PrefixResidualCensus.isWineImage(first)
            guard looksLikeWineOrRunner else { continue }
            // A runner that does one thing in a running session (lists its
            // windows, hands over a URI or a program) is not the session's
            // runner.
            let isRunner = isRunnerImage
                && !Self.runnerHelperModes.contains(argv.dropFirst().first ?? "")
            let cwd = (foundPrefix == nil || isRunner) ? readProcessCwd(pid: pid) : nil
            if foundPrefix != nil || cwd != nil {
                results.append(
                    WineProcessSnapshotEntry(
                        pid: pid,
                        prefix: foundPrefix,
                        cwd: cwd,
                        isRunner: isRunner,
                        argv: argv, windowRun: windowRun
                    )
                )
            }
        }

        hostMetalSyncLock.lock()
        cachedWineProcessSnapshot = (timestamp: now, processes: results)
        hostMetalSyncLock.unlock()
        return results
    }

    public static func extractExeBasename(fromArgument rawArg: String) -> String? {
        let trimmed = rawArg.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.hasPrefix("-") else { return nil }
        var normalized = trimmed.replacingOccurrences(of: "\\", with: "/")
        for marker in ["/wine64-preloader ", "/wine-preloader ", "/wine64 ", "/wine "] {
            if let range = normalized.range(of: marker, options: [.caseInsensitive]) {
                normalized = String(normalized[range.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                break
            }
        }
        for prefixMarker in ["wine64-preloader ", "wine-preloader ", "wine64 ", "wine "] {
            if normalized.lowercased().hasPrefix(prefixMarker) {
                normalized = String(normalized.dropFirst(prefixMarker.count)).trimmingCharacters(in: .whitespacesAndNewlines)
                break
            }
        }
        if !normalized.lowercased().contains("://"),
           let exeRange = normalized.range(of: ".exe", options: [.caseInsensitive]) {
            let upToExe = String(normalized[..<exeRange.upperBound])
                .trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
            let base = (upToExe as NSString).lastPathComponent
                .trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
                .lowercased()
            if base.hasSuffix(".exe") {
                return base
            }
        }
        let firstToken = String(normalized.prefix(while: { !$0.isWhitespace }))
            .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
        let base = (firstToken as NSString).lastPathComponent.lowercased()
        if ["winecfg", "regedit", "taskmgr", "cmd", "uninstaller", "control", "msiexec"].contains(base) {
            return base + ".exe"
        }
        return nil
    }

    public static func isForegroundWineClient(argv: [String]) -> (isForeground: Bool, exeBasename: String?) {
        if argv.contains(where: { $0.lowercased().contains("--type=crashpad-handler") }) {
            return (false, nil)
        }
        var extractedExes: [String] = []
        for arg in argv {
            if let exe = extractExeBasename(fromArgument: arg) {
                extractedExes.append(exe)
            }
        }
        let nonStartExe = extractedExes.first(where: { $0 != "start.exe" })
        guard let exe = nonStartExe ?? extractedExes.first else {
            return (false, nil)
        }
        if wineBackgroundSystemExes.contains(exe) {
            return (false, exe)
        }
        return (true, exe)
    }

    /// Which registration the running Wine processes belong to, in this order:
    /// 1. One whose `launch_override.install_dir` has a foreground process in it.
    ///    A game that starts through its launcher shares its `path` with the
    ///    launcher and that launcher's other games, so it is never matched by
    ///    exe name.
    /// 2. A non-primary one whose exe runs.
    /// 3. A non-primary one with another program of its folder running: a game may
    ///    offer several ways to start (Steam's launch options).
    /// 4. The primary one, when its exe runs.
    public static func matchActiveRegistration(
        foregroundExes: [String],
        foregroundArgvs: [[String]],
        registrations: [[String: Any]],
        primaryRegistrationID: String?
    ) -> (id: String?, label: String?) {
        func windowsPath(_ raw: String) -> String {
            raw.replacingOccurrences(of: "\\", with: "/").lowercased()
        }
        // The Windows exe a process runs: the first "X:/....exe" in its command
        // line. The argv is joined, because Wine can put the whole command line in
        // argv[0] and paths have spaces; the drive letter skips a loader in front
        // of it ("/opt/wine/bin/wine64 D:/Game.exe").
        let exePattern = try? NSRegularExpression(pattern: "[a-z]:/.*?\\.exe")
        let runningExePaths: [String] = foregroundArgvs.compactMap { argv in
            let line = windowsPath(argv.joined(separator: " "))
            let range = NSRange(line.startIndex..., in: line)
            guard let m = exePattern?.firstMatch(in: line, range: range),
                  let r = Range(m.range, in: line) else { return nil }
            return String(line[r])
        }
        func installDir(_ reg: [String: Any]) -> String? {
            guard let ovr = reg["launch_override"] as? [String: Any],
                  let raw = ovr["install_dir"] as? String else { return nil }
            var dir = windowsPath(raw.trimmingCharacters(in: .whitespaces))
            while dir.hasSuffix("/") { dir.removeLast() }
            return dir.isEmpty ? nil : dir
        }
        var best: (dir: String, reg: [String: Any])?
        for reg in registrations {
            guard let dir = installDir(reg) else { continue }
            let prefix = dir + "/"
            if runningExePaths.contains(where: { $0.hasPrefix(prefix) }),
               dir.count > (best?.dir.count ?? -1) {
                best = (dir, reg)
            }
        }
        if let best {
            return (best.reg["id"] as? String, best.reg["label"] as? String)
        }
        let primaryID = primaryRegistrationID ?? "main"
        let sortedRegs = registrations.sorted { a, b in
            let aId = (a["id"] as? String) ?? ""
            let bId = (b["id"] as? String) ?? ""
            return (aId != primaryID) && (bId == primaryID)
        }
        func exeName(_ reg: [String: Any]) -> String {
            guard let path = reg["path"] as? String else { return "" }
            return (windowsPath(path) as NSString).lastPathComponent
        }
        // Match the library's game directory even when the executable is in a subfolder.
        func gameDir(_ reg: [String: Any]) -> String? {
            let path = windowsPath(reg["path"] as? String ?? "")
            let parts = path.split(separator: "/").map(String.init)
            guard parts.count > 2, parts[1] != "windows" else { return nil }
            if let marker = LibraryRules.bundled?.shell.common,
               let root = path.range(of: "/" + marker),
               let end = path[root.upperBound...].firstIndex(of: "/") {
                return String(path[...end])
            }
            return parts.dropLast().joined(separator: "/") + "/"
        }
        let primaryPath = windowsPath(registrations.first { ($0["id"] as? String) == primaryID }?["path"] as? String ?? "")
        var exeCounts: [String: Int] = [:]
        for reg in registrations { exeCounts[exeName(reg), default: 0] += 1 }
        for reg in sortedRegs where installDir(reg) == nil {
            // The Steamworks bridge stays alive alongside a Steam game run without the Windows client.
            // It is never the game, even if it is the only process so far.
            if LibraryRules.bundled?.shell.bridges.contains(windowsPath(reg["path"] as? String ?? "")) == true { continue }
            let regExe = exeName(reg)
            let isPrimary = (reg["id"] as? String) == primaryID
            if isPrimary, let game = sortedRegs.first(where: { other in
                guard (other["id"] as? String) != primaryID, installDir(other) == nil, let dir = gameDir(other), !primaryPath.hasPrefix(dir) else { return false }
                return runningExePaths.contains { $0.hasPrefix(dir) }
            }) {
                return (game["id"] as? String, game["label"] as? String)
            }
            if !isPrimary && (exeCounts[regExe] ?? 0) > 1 { continue }
            if !regExe.isEmpty && foregroundExes.contains(regExe) {
                return (reg["id"] as? String, reg["label"] as? String)
            }
        }
        return (nil, nil)
    }

    /// Only reports whether anything is left. The stop command asks the runner
    /// that owns the processes; PIDs found here are never signalled.
    @discardableResult static func reapHostMetalPrefixProcesses(prefixPath: String, wineserverPid: pid_t?) -> Bool {
        prefixResidualObservation(prefixPath: prefixPath).quiet
    }

    static func prefixResidualObservation(prefixPath: String, result: Result<[pid_t], PrefixResidualCensus.Failure>? = nil) -> (quiet: Bool, reason: String, failure: [String: Any]?) {
        switch result ?? PrefixResidualCensus.scan(prefixPath: prefixPath) {
        case .success(let residuals):
            for pid in residuals {
                fputs("EXEVERY_SHELL_CLEANUP_UNRESOLVED action=none pid=\(pid) monotonic=\(ProcessInfo.processInfo.systemUptime)\n", stderr)
            }
            return (residuals.isEmpty, "active_prefix_processes", nil)
        case .failure(let failure):
            if let data = try? JSONSerialization.data(withJSONObject: failure.diagnostics, options: [.sortedKeys]), let text = String(data: data, encoding: .utf8) {
                fputs("EXEVERY_SHELL_CLEANUP_UNRESOLVED action=none reason=census_read_failed diagnostics=\(text)\n", stderr)
            }
            return (false, failure.reason, failure.diagnostics)
        }
    }

    static func ownedCleanupResolved(_ data: Data) -> Bool {
        guard let object=(try? JSONSerialization.jsonObject(with:data)) as? [String:Any] else { return false }
        return object["ok"] as? Bool == true && object["cleanup_resolved"] as? Bool == true
    }

    static func inspectHostMetalPrefix(
        prefixPath: String,
        registrations: [[String: Any]],
        primaryRegistrationID: String?
    ) -> (running: Bool, live: Bool, activeRegistrationID: String?, activeRegistrationLabel: String?) {
        // `running`: the prefix's wineserver is up, so the prefix is not idle.
        // `live`: something the user launched is there, such as a foreground
        // client or the runner. A wineserver lingering after a short job
        // (registry, icons, cleanup) is running but not live.
        var st = stat()
        guard stat(prefixPath, &st) == 0 else {
            return (false, false, nil, nil)
        }
        let launchedRunnerAlive = launchedRunnerAlive(
            stdPrefix: URL(fileURLWithPath: prefixPath).standardizedFileURL.path
        )
        let uid = geteuid()
        let devHex = String(UInt64(bitPattern: Int64(st.st_dev)), radix: 16)
        let inoHex = String(st.st_ino, radix: 16)
        let serverDir = "/tmp/.wine-\(uid)/server-\(devHex)-\(inoHex)"
        let sockPath = "\(serverDir)/socket"
        let lockPath = "\(serverDir)/lock"
        let stdPrefix = URL(fileURLWithPath: prefixPath).standardizedFileURL.path

        guard FileManager.default.fileExists(atPath: sockPath) else {
            hostMetalSyncLock.lock()
            emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
            hostMetalSyncLock.unlock()
            // Still booting: the runner is up but has not started wineserver.
            return (launchedRunnerAlive, launchedRunnerAlive, nil, nil)
        }
        let fd = Darwin.open(lockPath, O_RDONLY)
        guard fd >= 0 else {
            try? FileManager.default.removeItem(atPath: sockPath)
            return (launchedRunnerAlive, launchedRunnerAlive, nil, nil)
        }
        defer { Darwin.close(fd) }
        var fl = flock()
        fl.l_type = Int16(F_WRLCK)
        fl.l_whence = Int16(SEEK_SET)
        fl.l_start = 0
        fl.l_len = 0
        guard Darwin.fcntl(fd, F_GETLK, &fl) == 0,
              fl.l_type != Int16(F_UNLCK),
              fl.l_pid > 0,
              Darwin.kill(fl.l_pid, 0) == 0
        else {
            try? FileManager.default.removeItem(atPath: sockPath)
            if let items = try? FileManager.default.contentsOfDirectory(atPath: serverDir) {
                for item in items where item.hasPrefix("tmpmap-") {
                    try? FileManager.default.removeItem(atPath: "\(serverDir)/\(item)")
                }
            }
            hostMetalSyncLock.lock()
            emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
            hostMetalSyncLock.unlock()
            return (launchedRunnerAlive, launchedRunnerAlive, nil, nil)
        }

        let allWineProcs = snapshotActiveWineProcesses()
        let prefixProcs = allWineProcs.filter { proc in
            processBelongsToPrefix(
                processPrefix: proc.prefix,
                processCwd: proc.cwd,
                targetPrefixPath: stdPrefix
            )
        }
        var foregroundExes: [String] = []
        var foregroundArgvs: [[String]] = []
        var hasActiveRunner = launchedRunnerAlive
        for proc in prefixProcs {
            if proc.isRunner {
                hasActiveRunner = true
            }
            let check = isForegroundWineClient(argv: proc.argv)
            if check.isForeground, let exe = check.exeBasename {
                foregroundExes.append(exe)
                foregroundArgvs.append(proc.argv)
            }
        }

        if !foregroundExes.isEmpty || hasActiveRunner {
            hostMetalSyncLock.lock()
            emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
            hostMetalSyncLock.unlock()

            let matched = matchActiveRegistration(
                foregroundExes: foregroundExes,
                foregroundArgvs: foregroundArgvs,
                registrations: registrations,
                primaryRegistrationID: primaryRegistrationID
            )
            return (true, true, matched.id, matched.label)
        }

        let now = Date().timeIntervalSince1970
        var lockStat = stat()
        let lockAge: TimeInterval
        if stat(lockPath, &lockStat) == 0 {
            lockAge = max(0, now - TimeInterval(lockStat.st_mtimespec.tv_sec))
        } else {
            lockAge = 999
        }

        hostMetalSyncLock.lock()
        let recentLaunch = recentLaunchByPrefix[stdPrefix] ?? 0
        if lockAge < 8.0 || (now - recentLaunch) < 8.0 {
            emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
            hostMetalSyncLock.unlock()
            return (true, (now - recentLaunch) < 8.0, nil, nil)
        }
        if let firstEmpty = emptyForegroundSinceByPrefix[stdPrefix] {
            if now - firstEmpty >= 2.5 {
                emptyForegroundSinceByPrefix.removeValue(forKey: stdPrefix)
                hostMetalSyncLock.unlock()
                let resolved=reapHostMetalPrefixProcesses(prefixPath: stdPrefix, wineserverPid: fl.l_pid)
                return (!resolved, false, nil, nil)
            }
            hostMetalSyncLock.unlock()
            return (true, false, nil, nil)
        } else {
            emptyForegroundSinceByPrefix[stdPrefix] = now
            hostMetalSyncLock.unlock()
            return (true, false, nil, nil)
        }
    }

    static func isHostMetalPrefixRunning(prefixPath: String) -> Bool {
        return inspectHostMetalPrefix(prefixPath: prefixPath, registrations: [], primaryRegistrationID: nil).running
    }
}
