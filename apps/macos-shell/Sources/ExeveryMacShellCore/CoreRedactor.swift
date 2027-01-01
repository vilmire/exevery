import Darwin
import Foundation

/// The shell's only way to redact text: it asks `exevery-core redact`, so the
/// rules live once, in `exevery-core/src/redaction.rs`.
///
/// One `exevery-core redact` process is kept open and fed one JSON line per
/// string, because the shell redacts many short strings. It is started on first
/// use and restarted once if it has died.
///
/// Fails closed: when no answer can be had, the text is replaced by
/// `unavailablePlaceholder`, never returned as it was.
public final class CoreRedactor: @unchecked Sendable {
    public static let unavailablePlaceholder = "<REDACTED:redaction_unavailable>"

    /// The redactor the bridge uses. `configure(executableURL:)` sets where
    /// exevery-core is; until then it falls back to `EXEVERY_CORE_PATH`.
    public static let shared = CoreRedactor()

    private let lock = NSLock()
    private var executableURL: URL?
    private var identityJSONPath: String?
    private var process: Process?
    private var toChild: FileHandle?
    private var fromChild: FileHandle?
    private var buffer = Data()

    public init(executableURL: URL? = nil, identityJSONPath: String? = nil) {
        self.executableURL = executableURL
        self.identityJSONPath = identityJSONPath
    }

    deinit {
        stopLocked()
    }

    /// Sets exevery-core's location unless one is set already, so a bridge with
    /// a stand-in executor cannot point redaction at it.
    @discardableResult
    public func configure(executableURL url: URL) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if executableURL != nil { return false }
        executableURL = url
        return true
    }

    public var configuredExecutableURL: URL? {
        lock.lock()
        defer { lock.unlock() }
        return resolvedExecutableURLLocked()
    }

    /// The text with everything personal or secret replaced, as the core's
    /// rules decide; `unavailablePlaceholder` when the core cannot be asked.
    public func redact(_ text: String) -> String {
        if text.isEmpty { return text }
        lock.lock()
        defer { lock.unlock() }
        for _ in 0..<2 {
            if let answer = askLocked(["text":text])?["text"] as? String {
                return answer
            }
            stopLocked()
        }
        return Self.unavailablePlaceholder
    }

    public func stop() {
        lock.lock()
        defer { lock.unlock() }
        stopLocked()
    }

    private func resolvedExecutableURLLocked() -> URL? {
        if let executableURL { return executableURL }
        if let env = ProcessInfo.processInfo.environment["EXEVERY_CORE_PATH"], !env.isEmpty {
            return URL(fileURLWithPath: env, isDirectory: false)
        }
        return nil
    }

    private func startLocked() -> Bool {
        if let process, process.isRunning { return true }
        stopLocked()
        guard let url = resolvedExecutableURLLocked() else { return false }
        let resolved = ShellRuntimePaths.resolveExistingExecutableURL(url)
        guard FileManager.default.isExecutableFile(atPath: resolved.path) else { return false }
        let child = Process()
        child.executableURL = resolved
        var args = ["redact"]
        if let identityJSONPath {
            args += ["--identity-json", identityJSONPath]
        }
        child.arguments = args
        let stdin = Pipe()
        let stdout = Pipe()
        child.standardInput = stdin
        child.standardOutput = stdout
        child.standardError = FileHandle.nullDevice
        // A write to a child that has died must fail, not kill the app.
        _ = fcntl(stdin.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        do {
            try child.run()
        } catch {
            return false
        }
        try? stdin.fileHandleForReading.close()
        try? stdout.fileHandleForWriting.close()
        process = child
        toChild = stdin.fileHandleForWriting
        fromChild = stdout.fileHandleForReading
        buffer = Data()
        return true
    }

    private func stopLocked() {
        try? toChild?.close()
        try? fromChild?.close()
        if let process, process.isRunning {
            process.terminate()
            process.waitUntilExit()
        }
        process = nil
        toChild = nil
        fromChild = nil
        buffer = Data()
    }

    /// Only the core decides which values can be shared. A missing or older
    /// redactor must never make callers fall back to the original arguments.
    public func argumentSummary(_ args: [String]) -> [[String:Any]]? {
        guard args.count <= 256, args.reduce(0, { $0 + $1.utf8.count }) <= 65536 else { return nil }
        lock.lock()
        defer { lock.unlock() }
        guard let rows = askLocked(["arguments":args])?["arguments"] as? [[String:Any]],
              rows.count == args.count else { return nil }
        return rows
    }

    private func askLocked(_ body: [String:Any]) -> [String:Any]? {
        guard startLocked(), let toChild else { return nil }
        guard var request = try? JSONSerialization.data(withJSONObject: body, options: []) else {
            return nil
        }
        request.append(0x0A)
        do {
            try toChild.write(contentsOf: request)
        } catch {
            return nil
        }
        guard let line = readLineLocked(),
              let reply = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any]
        else {
            return nil
        }
        return reply
    }

    private func readLineLocked() -> Data? {
        guard let fromChild else { return nil }
        let fd = fromChild.fileDescriptor
        var chunk = [UInt8](repeating: 0, count: 64 * 1024)
        while true {
            if let newline = buffer.firstIndex(of: 0x0A) {
                let line = buffer.subdata(in: buffer.startIndex..<newline)
                buffer.removeSubrange(buffer.startIndex...newline)
                return line
            }
            let n = chunk.withUnsafeMutableBytes { Darwin.read(fd, $0.baseAddress, $0.count) }
            if n < 0 && errno == EINTR { continue }
            if n <= 0 { return nil }
            buffer.append(contentsOf: chunk[0..<n])
        }
    }
}
