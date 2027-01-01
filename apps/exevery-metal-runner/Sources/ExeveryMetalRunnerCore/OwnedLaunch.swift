import Foundation
import Darwin

/// Owns the processes of one launch: the server, the setup helpers and the program.
/// Setup and cancellation take the same lock, so a stop cannot miss a child that was
/// just started.
public final class OwnedLaunch {
    private let lock = NSRecursiveLock()
    private var cancelled = false
    private var result: Bool?
    private var serverStopped = true
    private var server: OwnedWineServer?
    private var primary: OwnedChild?
    public init() {}
    public func startServer(executable: String, prefix: String, environment: [String:String]) throws {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, server == nil else { throw POSIXError(.ECANCELED) }
        server = try OwnedWineServer(executable:executable,prefixPath:prefix,environment:environment)
    }
    /// Stop the server so it saves the prefix's hives, leaving this lease able to start the next
    /// one. Unlike `stop()`, this does not end the launch.
    public func stopServerForRestart() -> Bool {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, let server, server.stop() else { return false }
        self.server = nil
        return true
    }
    public var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }
    public var ownedServer: OwnedWineServer? { lock.lock(); defer { lock.unlock() }; return server }
    public var currentPrimary: OwnedChild? { lock.lock(); defer { lock.unlock() }; return primary }
    public func spawnPrimary(executable: String, arguments: [String], environment: [String:String]) throws -> OwnedChild {
        lock.lock(); defer { lock.unlock() }
        guard !cancelled, let server, server.isReady,
              let prefix = environment["WINEPREFIX"], server.matches(prefixPath: prefix),
              primary == nil || !(primary!.isRunning) else { throw POSIXError(.EBUSY) }
        let child = try OwnedChild(executable:executable,arguments:arguments,environment:environment)
        primary = child
        return child
    }
    /// The longest a helper may be given. The first Wine command of a session
    /// waits for the prefix to boot, and Wine's service manager holds the boot
    /// while an auto-start service takes its time to connect (up to 30 s per
    /// service, as on Windows).
    public static let helperTimeoutLimit: TimeInterval = 120
    public func runHelper(executable: String, arguments: [String], environment: [String:String], timeout: TimeInterval = 30) -> Bool {
        do {
            let helper = try spawnPrimary(executable: executable, arguments: arguments, environment: environment)
            guard helper.waitUntilExit(timeout: max(0, min(timeout, Self.helperTimeoutLimit))), helper.unresolved == nil,
                  helper.terminationStatus == 0 else { _ = helper.stop(); return false }
            lock.lock(); defer { lock.unlock() }
            return !cancelled && server?.isReady == true
        } catch { return false }
    }
    @discardableResult public func stop() -> Bool {
        lock.lock(); defer { lock.unlock() }
        if let result { return result }
        cancelled = true
        // The server first, by its prefix protocol, then the program itself; never
        // a process that either of them started.
        serverStopped = server?.stop() ?? true
        let primaryOK = primary?.stop() ?? true
        result = serverStopped && primaryOK
        return result!
    }
    /// Why a stop is unresolved, in the codes exevery-core knows.
    public var stopDiagnostics: [String: Any] {
        lock.lock(); defer { lock.unlock() }
        guard let result else { return [:] }
        if !serverStopped {
            var failure: [String: Any] = ["stage": "server_lease", "reason": "server_cleanup_unresolved"]
            if let error = server?.cleanupError { failure["os_error"] = Int(error) }
            return failure
        }
        return result ? ["stage": "prefix_residual", "reason": "prefix_not_quiet"] : [:]
    }
    /// On TERM and INT, stop the owned children before the runner exits.
    public func installStopHandlers(additionalResolved: @escaping () -> Bool = { true }) -> [DispatchSourceSignal] {
        return [SIGTERM,SIGINT].map { sig in
            signal(sig,SIG_IGN)
            let source=DispatchSource.makeSignalSource(signal:sig,queue:.global(qos:.userInitiated))
            source.setEventHandler { [self] in
                let ownedOK=stop()
                let ok=ownedOK && additionalResolved()
                fputs("EXEVERY_OWNED_STOP signal=\(sig) clean=\(ok ? 1 : 0)\n",stderr)
                fflush(stderr)
                exit(ok ? 128+sig : 2)
            }
            source.resume()
            return source
        }
    }
    deinit { _ = stop() }
}
