import Foundation
import Darwin
import SpawnBoundary

/// Owns the processes of one installation: the install script and the server. Starting
/// and cancelling take the same lock. It takes over no process that is already running.
public final class OwnedScriptLaunch {
    private let lock = NSRecursiveLock()
    private var cancelled = false
    private var result: Bool?
    private var script: OpaquePointer?
    private var server: OwnedWineServer?
    private var serverFailed = false
    private var serverRestartStopFailed = false
    private var serverError: Int32 = 0
    private var failure: [String: Any] = ["stage": "prefix_residual", "reason": "prefix_not_quiet"]
    public var diagnostic: [String: Any] {
        lock.lock(); defer { lock.unlock() }
        if failure["stage"] as? String == "prefix_residual", MetalRunnerPlanner.hasUnownedCleanupResiduals {
            return ["stage": "prefix_residual", "reason": "census_read_failed"]
        }
        return failure
    }
    public init() {}
    public static func prefixIsQuiet(_ prefix: String) -> Bool {
        guard prefixServerIsQuiet(prefix) else { return false }
        let residuals = MetalRunnerPlanner.inspectPrefixProcesses(prefixPath: prefix, backgroundOnlyExes: [], requireReadable: true)
        return residuals.foregroundPids.isEmpty && residuals.backgroundPids.isEmpty && !MetalRunnerPlanner.hasUnownedCleanupResiduals
    }
    /// Whether a wineserver runs for this prefix, so that something can join its session
    /// without starting one of its own. Says yes only on evidence (its socket exists and
    /// its lock is held).
    public static func prefixServerIsRunning(_ prefix: String) -> Bool {
        var p = stat()
        guard lstat(prefix, &p) == 0, p.st_mode & S_IFMT == S_IFDIR, p.st_uid == getuid(),
              let name = WineDeviceNumber.wineServerDirectoryName(dev: p.st_dev, ino: p.st_ino) else { return false }
        let directory = "/private/tmp/.wine-\(getuid())/\(name)"
        var s = stat()
        guard lstat(directory + "/socket", &s) == 0, s.st_mode & S_IFMT == S_IFSOCK, s.st_uid == getuid() else { return false }
        let fd = open(directory + "/lock", O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        var fl = flock(); fl.l_type = Int16(F_WRLCK); fl.l_whence = Int16(SEEK_SET); fl.l_len = 1
        return fcntl(fd, F_GETLK, &fl) == 0 && fl.l_type != Int16(F_UNLCK)
    }
    private static func prefixServerIsQuiet(_ prefix: String) -> Bool {
        var p = stat()
        guard lstat(prefix, &p) == 0, p.st_mode & S_IFMT == S_IFDIR, p.st_uid == getuid(),
              let name = WineDeviceNumber.wineServerDirectoryName(dev: p.st_dev, ino: p.st_ino) else { return false }
        let directory = "/private/tmp/.wine-\(getuid())/\(name)"
        var s = stat()
        if lstat(directory, &s) < 0 { return errno == ENOENT }
        guard s.st_mode & S_IFMT == S_IFDIR, s.st_uid == getuid(), s.st_mode & 0o077 == 0 else { return false }
        guard lstat(directory + "/socket", &s) < 0, errno == ENOENT else { return false }
        let fd = open(directory + "/lock", O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
        if fd < 0 { return errno == ENOENT }
        defer { close(fd) }
        guard fstat(fd, &s) == 0, s.st_mode & S_IFMT == S_IFREG, s.st_uid == getuid() else { return false }
        var fl = flock(); fl.l_type = Int16(F_WRLCK); fl.l_whence = Int16(SEEK_SET); fl.l_len = 1
        return fcntl(fd, F_GETLK, &fl) == 0 && fl.l_type == Int16(F_UNLCK)
    }
    private static func vector<T>(_ strings: [String], _ body: (UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) throws -> T) rethrows -> T {
        var p = strings.map { strdup($0) } + [nil]
        defer { p.forEach { free($0) } }
        return try p.withUnsafeMutableBufferPointer { try body($0.baseAddress!) }
    }
    public func startServer(executable: String, prefix: String, environment: [String: String]) throws {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, server == nil else { throw POSIXError(.ECANCELED) }
        do { server = try OwnedWineServer(executable: executable, prefixPath: prefix, environment: environment, allowForce: false) }
        catch { serverFailed = true; serverError = (error as? POSIXError)?.code.rawValue ?? 0; throw error }
    }
    public func stopServerForRestart() -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, script == nil, let server else { return false }
        guard server.stop() else {
            serverRestartStopFailed = true
            serverError = server.cleanupError ?? ETIMEDOUT
            return false
        }
        self.server = nil
        return true
    }
    public func spawn(executable: String, arguments: [String], environment: [String: String]) throws {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, script == nil else { throw POSIXError(.ECANCELED) }
        if let prefix = environment["WINEPREFIX"] {
            guard let server, server.isReady, server.matches(prefixPath: prefix) else { throw POSIXError(.EBUSY) }
        }
        var handle: OpaquePointer?
        let rc = Self.vector([executable] + arguments) { argv in
            Self.vector(environment.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }) { env in
                executable.withCString { exevery_script_spawn(&handle, $0, argv, env) }
            }
        }
        guard rc == 0, let handle else { throw POSIXError(POSIXErrorCode(rawValue: rc) ?? .EIO) }
        script = handle
    }
    public func poll() throws -> Int32? {
        lock.lock(); defer { lock.unlock() }
        guard let script else { throw POSIXError(.ECHILD) }
        var done: Int32 = 0, status: Int32 = 0
        let rc = exevery_script_poll(script, &done, &status)
        guard rc == 0 else { throw POSIXError(POSIXErrorCode(rawValue: rc) ?? .EIO) }
        return done == 0 ? nil : status
    }
    /// Goes on to the next stage once the script of this one has exited and the prefix is
    /// quiet. The server and the cancellation state stay.
    public func completeStage() throws {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, let script else { throw POSIXError(.ECANCELED) }
        let rc = exevery_script_finish(script)
        guard rc == 0 else { throw POSIXError(POSIXErrorCode(rawValue: rc) ?? .EBUSY) }
        exevery_script_release(script)
        self.script = nil
    }
    @discardableResult public func stop() -> Bool {
        lock.lock(); defer { lock.unlock() }
        if let result { return result }
        cancelled = true
        // Stop the script and its helpers first, so they cannot outlive the answer.
        let requestError = script.map { exevery_script_cancel($0) } ?? 0
        let requestOK = requestError == 0
        let serverStopped = server?.stop() ?? true
        if !serverStopped && !serverFailed { serverError = server?.cleanupError ?? 0 }
        let serverOK = serverStopped && !serverFailed && !serverRestartStopFailed
        var groupOK = script == nil
        var groupError: Int32 = 0
        let end = ProcessInfo.processInfo.systemUptime + 1
        if let script {
            repeat {
                let rc = exevery_script_finish(script)
                groupError = rc
                if rc == 0 { groupOK = true; break }
                if rc != EBUSY && rc != EAGAIN { break }
                Thread.sleep(forTimeInterval: 0.01)
            } while ProcessInfo.processInfo.systemUptime < end
        }
        result = requestOK && serverOK && groupOK
        if !requestOK { failure = ["stage": "cancel_request", "reason": "owned_group_signal_failed", "os_error": requestError] }
        else if !serverOK { failure = ["stage": "server_lease", "reason": serverFailed ? "server_start_failed" : "server_cleanup_unresolved", "os_error": serverError] }
        else if !groupOK { failure = ["stage": "script_group", "reason": groupError == EBUSY || groupError == EAGAIN ? "helper_residual" : "group_identity_unresolved", "os_error": groupError] }
        fputs("EXEVERY_INSTALL_CLEANUP script_group=\(groupOK ? 1 : 0) server=\(serverOK ? 1 : 0) cancel=\(requestOK ? 1 : 0) errno=\(requestError)\n", stderr)
        return result!
    }
    /// Reaps a script that became quiet after a stop could not be confirmed. It sends
    /// no signals and does not change the result of that stop.
    public func reapExitedScript() -> Bool {
        lock.lock(); defer { lock.unlock() }
        return script.map { exevery_script_finish($0) == 0 } ?? true
    }
    public func installStopHandlers(completion: @escaping (Bool) -> Void) -> [DispatchSourceSignal] {
        [SIGTERM, SIGINT].map { sig in
            signal(sig, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: sig, queue: .global(qos: .userInitiated))
            source.setEventHandler { [self] in
                let clean = stop()
                completion(clean)
                exit(clean ? 128 + sig : 2)
            }
            source.resume()
            return source
        }
    }
    deinit {
        _ = stop()
        _ = reapExitedScript()
        if let script { exevery_script_release(script) }
    }
}
