import Foundation
import Darwin
import SpawnBoundary

/// A child process this runner started and alone waits for; Foundation's `Process`
/// reaps in the background, which would free the PID for reuse. Never made from the
/// PID of a process found running.
public final class OwnedChild {
    private let lock = NSRecursiveLock()
    private var child: OpaquePointer?
    private var exitStatus: Int32?
    private var errorCode: Int32?
    private let allowForce: Bool
    public var unresolved: Int32? { lock.lock(); defer { lock.unlock() }; return errorCode }
    public let processIdentifier: pid_t
    private static func vector<T>(_ strings: [String], _ body: (UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) throws -> T) rethrows -> T {
        var p = strings.map { strdup($0) } + [nil]
        defer { for s in p { free(s) } }
        return try p.withUnsafeMutableBufferPointer { try body($0.baseAddress!) }
    }
    public init(executable: String, arguments: [String], environment: [String:String], allowForce: Bool = true) throws {
        self.allowForce = allowForce
        var handle: OpaquePointer?
        let rc = Self.vector([executable] + arguments) { argv in
            Self.vector(environment.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" }) { env in
                executable.withCString { exevery_owned_spawn(&handle, $0, argv, env) }
            }
        }
        guard rc == 0, let handle else { throw POSIXError(POSIXErrorCode(rawValue: rc) ?? .EIO) }
        self.child = handle
        processIdentifier = exevery_owned_pid(handle)
    }
    @discardableResult private func pollLocked() -> Bool {
        guard let child else { return true }
        var done: Int32 = 0, status: Int32 = 0
        let rc = exevery_owned_poll(child, &done, &status)
        if rc != 0 { errorCode = rc }
        if done != 0 { exitStatus = status }
        return done != 0
    }
    public func markUnresolved(_ code: Int32) { lock.lock(); if errorCode == nil { errorCode = code }; lock.unlock() }
    public var isRunning: Bool { lock.lock(); defer { lock.unlock() }; return !pollLocked() }
    public var terminationStatus: Int32 {
        lock.lock(); defer { lock.unlock() }; _ = pollLocked()
        guard let status = exitStatus else { return -1 }
        return status & 0x7f == 0 ? (status >> 8) & 0xff : 128 + (status & 0x7f)
    }
    public func waitUntilExit(timeout: TimeInterval? = nil) -> Bool {
        let end = timeout.map { ProcessInfo.processInfo.systemUptime + max(0,$0) }
        while true {
            lock.lock(); let done = pollLocked(); let lost = errorCode == ECHILD; lock.unlock()
            if done { return true }
            if lost { return false }
            if let end, ProcessInfo.processInfo.systemUptime >= end { return false }
            Thread.sleep(forTimeInterval: 0.01)
        }
    }
    /// Signals only the child, while it is still unreaped. An error is remembered as
    /// unresolved and never leads to signalling other processes.
    @discardableResult public func stop(signal: Int32 = SIGTERM, grace: TimeInterval = 0.5, killWait: TimeInterval = 0.5, escalate: Bool = true) -> Bool {
        lock.lock()
        if pollLocked() { let ok = errorCode == nil; lock.unlock(); return ok }
        guard let child, errorCode == nil else { lock.unlock(); return false }
        let rc = exevery_owned_signal(child, signal)
        if rc != 0 { errorCode = rc }
        lock.unlock()
        if waitUntilExit(timeout: max(0,min(grace,10))) { return unresolved == nil }
        guard escalate && allowForce else { return false }
        lock.lock()
        if errorCode == nil {
            let rc = exevery_owned_signal(child,SIGKILL)
            if rc != 0 { errorCode = rc }
        }
        lock.unlock()
        return waitUntilExit(timeout: max(0,min(killWait,1))) && unresolved == nil
    }
    deinit {
        _ = stop()
        lock.lock(); defer { lock.unlock() }
        if let child {
            let rc = exevery_owned_release(child)
            if rc != 0 { fputs("EXEVERY_OWNED_CHILD_UNRESOLVED pid=\(processIdentifier) errno=\(rc)\n",stderr) }
        }
    }
}
