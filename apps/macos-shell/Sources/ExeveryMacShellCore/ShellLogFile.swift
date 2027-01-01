import Foundation

/// The shell's own log: `shell.log` in `~/Library/Logs`, in a folder named after the app.
///
/// The shell reports to stderr, which leads nowhere when the app is opened from
/// Finder or the Dock, so there it is pointed at this file. Past `maxBytes` at
/// startup, `shell.log` becomes `shell.1.log`, the one older file that is kept.
public enum ShellLogFile {
    public static let maxBytes: UInt64 = 5 * 1024 * 1024

    public static func directory(home: URL = FileManager.default.homeDirectoryForCurrentUser) -> URL {
        home.appendingPathComponent("Library/Logs/\(ShellIdentity.current.name)", isDirectory: true)
    }

    /// Rotates `shell.log` if it grew past `maxBytes`; returns the path to log to.
    @discardableResult
    public static func prepare(in dir: URL, maxBytes: UInt64 = maxBytes) -> URL {
        let fm = FileManager.default
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        let log = dir.appendingPathComponent("shell.log")
        let size = (try? fm.attributesOfItem(atPath: log.path)[.size] as? NSNumber)?.uint64Value ?? 0
        if size > maxBytes {
            let old = dir.appendingPathComponent("shell.1.log")
            try? fm.removeItem(at: old)
            try? fm.moveItem(at: log, to: old)
        }
        return log
    }

    /// Sends stderr to the log file unless it is a terminal. Never fails the
    /// launch: on any error stderr stays where it was.
    public static func redirectStderrIfDetached() {
        guard isatty(STDERR_FILENO) == 0 else { return }
        let log = prepare(in: directory())
        let fd = open(log.path, O_WRONLY | O_CREAT | O_APPEND, 0o600)
        guard fd >= 0 else { return }
        if dup2(fd, STDERR_FILENO) >= 0 {
            setvbuf(stderr, nil, _IOLBF, 0)
            let stamp = ISO8601DateFormatter().string(from: Date())
            let version = Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "?"
            fputs("EXEVERY_SHELL_START at=\(stamp) build=\(version) pid=\(getpid())\n", stderr)
        }
        close(fd)
    }
}
