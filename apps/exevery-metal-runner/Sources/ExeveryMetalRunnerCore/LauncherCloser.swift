import CoreGraphics
import Darwin
import Foundation

/// Closes the game launcher a while after its game has started, so that the
/// game has the launcher's memory, when the user asked for it
/// (`EXEVERY_CLOSE_LAUNCHER_AFTER`, seconds; off without it).
///
/// The launcher is what runs from the folder of the program the app was opened with;
/// a game is a program from elsewhere that has a real window on screen and holds real
/// memory. A program that cannot be placed is neither, so a doubt leaves the launcher
/// open.
public enum LauncherCloser {
    public enum Role: Equatable { case launcher, game, other }

    public struct Program: Equatable {
        public let pid: pid_t
        /// The program's file with `/` separators and links resolved, nil when unknown.
        public let path: String?
        public init(pid: pid_t, path: String?) { self.pid = pid; self.path = path }
    }

    public static let minimumWindow = CGSize(width: 640, height: 400)
    public static let minimumFootprint: UInt64 = 200 * 1024 * 1024
    /// A game may ask for its launcher only once it has loaded.
    public static let minimumDelay: TimeInterval = 60

    public static func delay(environment: [String: String]) -> TimeInterval? {
        guard let raw = environment["EXEVERY_CLOSE_LAUNCHER_AFTER"], let seconds = Int(raw),
              (1...3600).contains(seconds) else { return nil }
        return max(minimumDelay, TimeInterval(seconds))
    }

    /// Where the program of a command line lives on this Mac.
    ///
    /// `ps` shows what the program was started with: `C:\Dir\App.exe --flag`,
    /// or only `App.exe`, which is then looked for in its working directory.
    public static func programPath(commandLine: String, prefixPath: String, workingDirectory: String?) -> String? {
        let line = commandLine.replacingOccurrences(of: "\\", with: "/")
        guard let end = line.range(of: ".exe", options: .caseInsensitive) else { return nil }
        var program = String(line[..<end.upperBound]).trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
        // A 32-bit program shows the loader first: "/path/wine D:/GAME.EXE".
        if let drive = program.range(of: "(?:^|[ \"])[A-Za-z]:/", options: .regularExpression) {
            program = String(program[drive.lowerBound...]).trimmingCharacters(in: CharacterSet(charactersIn: "\"' "))
            let letter = program.prefix(1).lowercased()
            return resolved(prefixPath + "/dosdevices/\(letter):/" + String(program.dropFirst(3)))
        }
        if program.hasPrefix("/") { return resolved(program) }
        guard let workingDirectory else { return nil }
        let candidate = workingDirectory + "/" + program
        return FileManager.default.fileExists(atPath: candidate) ? resolved(candidate) : nil
    }

    private static func resolved(_ path: String) -> String {
        // A link is resolved only in a path that exists, so the file's folder is
        // resolved when the file is not there.
        let url = URL(fileURLWithPath: path).standardizedFileURL
        if FileManager.default.fileExists(atPath: url.path) || url.path == "/" { return url.resolvingSymlinksInPath().path }
        let folder = resolved(url.deletingLastPathComponent().path)
        return (folder == "/" ? "" : folder) + "/" + url.lastPathComponent
    }

    public static func role(path: String?, launcherFolder: String, windowsFolder: String) -> Role {
        guard let path = path?.lowercased() else { return .other }
        let launcher = launcherFolder.lowercased() + "/"
        if path.hasPrefix(launcher) {
            let inside = "/" + path.dropFirst(launcher.count)
            return RunnerPolicy.contentDirectories.contains { inside.hasPrefix($0) } ? .game : .launcher
        }
        // An installer unpacks itself to a temporary folder and runs from there.
        if path.hasPrefix(windowsFolder.lowercased() + "/") || path.contains("/temp/") { return .other }
        return .game
    }

    /// When to close, over the checks of one session: once, after one game has
    /// shown the same window for `delay`. A splash screen gives way to the game's
    /// window, and the wait then starts again.
    public struct Watch {
        let delay: TimeInterval
        private var firstSeen: [pid_t: [CGWindowID: Date]] = [:]
        public private(set) var done = false

        public init(delay: TimeInterval) { self.delay = delay }

        /// `playing`: the games with a window on screen now, and those windows.
        /// `alive`: every program still running; a game may be hidden or on
        /// another Space, and its windows then still count.
        public mutating func check(playing: [pid_t: Set<CGWindowID>], alive: Set<pid_t>, now: Date) -> pid_t? {
            guard !done else { return nil }
            firstSeen = firstSeen.filter { alive.contains($0.key) }
            for (pid, windows) in playing where !windows.isEmpty {
                let known = firstSeen[pid] ?? [:]
                firstSeen[pid] = Dictionary(uniqueKeysWithValues: windows.map { ($0, known[$0] ?? now) })
            }
            return firstSeen.compactMapValues { $0.values.min() }
                .filter { now.timeIntervalSince($0.value) >= delay }.min { $0.value < $1.value }?.key
        }

        public mutating func finish() { done = true }
    }

    static func windowsOnScreen(atLeast size: CGSize = minimumWindow) -> [pid_t: Set<CGWindowID>] {
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] else { return [:] }
        var found: [pid_t: Set<CGWindowID>] = [:]
        for window in list {
            guard let pid = window[kCGWindowOwnerPID as String] as? Int,
                  let number = window[kCGWindowNumber as String] as? Int,
                  let bounds = window[kCGWindowBounds as String] as? [String: Any],
                  let width = (bounds["Width"] as? NSNumber)?.doubleValue, width >= size.width,
                  let height = (bounds["Height"] as? NSNumber)?.doubleValue, height >= size.height
            else { continue }
            found[pid_t(pid), default: []].insert(CGWindowID(number))
        }
        return found
    }

    static func programs(prefixPath: String, wineLoaderPath: String?) -> [Program] {
        let census = MetalRunnerPlanner.inspectPrefixProcesses(
            prefixPath: prefixPath, backgroundOnlyExes: [], wineLoaderPath: wineLoaderPath)
        let pids = census.foregroundPids + census.backgroundPids
        guard !pids.isEmpty, let output = MetalRunnerPlanner.runCommandCapturingOutput(
            executablePath: "/bin/ps",
            arguments: ["-o", "pid=,args=", "-ww", "-p", pids.map(String.init).joined(separator: ",")]) else { return [] }
        return output.split(separator: "\n").compactMap { raw in
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard let space = line.firstIndex(of: " "), let pid = pid_t(line[..<space]) else { return nil }
            return Program(pid: pid, path: programPath(
                commandLine: String(line[space...]).trimmingCharacters(in: .whitespaces),
                prefixPath: prefixPath, workingDirectory: workingDirectory(of: pid)))
        }
    }

    private static func workingDirectory(of pid: pid_t) -> String? {
        var info = proc_vnodepathinfo()
        let size = Int32(MemoryLayout<proc_vnodepathinfo>.size)
        guard proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &info, size) == size else { return nil }
        return withUnsafeBytes(of: &info.pvi_cdir.vip_path) { bytes in
            let path = String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
            return path.isEmpty ? nil : path
        }
    }

    /// Set once the launcher was closed here: its exit is then not a failure.
    public private(set) static var closedLauncher = false

    /// Checks every five seconds for as long as the returned timer lives, nil
    /// when the user did not ask for it or the app's program is not placed.
    public static func start(plan: MetalLaunchPlan) -> DispatchSourceTimer? {
        guard let delay = delay(environment: plan.environment),
              let rawPrefix = plan.environment["WINEPREFIX"], !rawPrefix.isEmpty,
              let launcherPath = plan.arguments.lazy.compactMap({
                  programPath(commandLine: $0, prefixPath: rawPrefix, workingDirectory: nil)
              }).first
        else { return nil }
        let launcherFolder = URL(fileURLWithPath: launcherPath).deletingLastPathComponent().path
        let windowsFolder = resolved(rawPrefix + "/drive_c/windows")
        // A launcher placed at the top of a drive would make every program its own.
        guard launcherFolder.split(separator: "/").count > 1, launcherFolder != resolved(rawPrefix + "/drive_c") else { return nil }
        var watch = Watch(delay: delay)
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "com.exevery.metal.launcher-closer", qos: .utility))
        timer.schedule(deadline: .now() + 5, repeating: 5, leeway: .seconds(1))
        timer.setEventHandler { [weak timer] in
            let running = programs(prefixPath: rawPrefix, wineLoaderPath: plan.wineExecutablePath)
            func all(_ role: Role) -> [pid_t] {
                running.filter { Self.role(path: $0.path, launcherFolder: launcherFolder, windowsFolder: windowsFolder) == role }.map(\.pid)
            }
            let games = all(.game)
            let windows = games.isEmpty ? [:] : windowsOnScreen()
            let playing = windows.filter { games.contains($0.key) && (MemoryGuard.footprint(of: $0.key) ?? 0) >= minimumFootprint }
            guard let game = watch.check(playing: playing, alive: Set(games), now: Date()) else { return }
            let launcher = all(.launcher)
            watch.finish()
            timer?.cancel()
            guard !launcher.isEmpty else { return }
            let freed = launcher.compactMap(MemoryGuard.footprint(of:)).reduce(0, +)
            closedLauncher = true
            launcher.forEach { kill($0, SIGTERM) }
            let file = running.first { $0.pid == game }?.path.map { URL(fileURLWithPath: $0).lastPathComponent } ?? ""
            fputs(
                "EXEVERY_LAUNCHER_CLOSED processes=\(launcher.count) freed_mb=\(freed / 1024 / 1024) "
                    + "game=\"\(file)\" after_s=\(Int(delay)) at_unix=\(Int(Date().timeIntervalSince1970))\n", stderr)
            // Its page processes go with it; end what is still there.
            Thread.sleep(forTimeInterval: 5)
            let left = Set(programs(prefixPath: rawPrefix, wineLoaderPath: plan.wineExecutablePath).filter {
                Self.role(path: $0.path, launcherFolder: launcherFolder, windowsFolder: windowsFolder) == .launcher
            }.map(\.pid))
            launcher.filter(left.contains).forEach { kill($0, SIGKILL) }
        }
        timer.resume()
        return timer
    }
}
