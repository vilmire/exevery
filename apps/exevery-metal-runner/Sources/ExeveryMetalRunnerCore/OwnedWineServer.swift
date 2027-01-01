import Foundation
import Darwin

/// The prefix's wineserver, started by this runner in the foreground. One that is
/// already running is not taken over; looking at the prefix and the socket only
/// confirms that they belong to this server.
public final class OwnedWineServer {
    private let child: OwnedChild
    private let prefix: String
    private let dev: dev_t
    private let ino: ino_t
    private let directory: String
    private let allowForce: Bool
    private var directoryIdentity: (dev_t,ino_t)?
    private static func identity(_ path: String) throws -> stat {
        var s = stat()
        guard lstat(path,&s)==0, (s.st_mode & S_IFMT)==S_IFDIR, s.st_uid==getuid() else { throw POSIXError(.EACCES) }
        return s
    }
    private func lockOwner() throws -> pid_t? {
        let file = directory + "/lock"
        let fd = open(file,O_RDONLY | O_NOFOLLOW)
        if fd < 0 { if errno == ENOENT { return nil }; throw POSIXError(.EACCES) }
        defer { close(fd) }
        var fl = flock(); fl.l_type=Int16(F_WRLCK); fl.l_whence=Int16(SEEK_SET); fl.l_len=1
        guard fcntl(fd,F_GETLK,&fl)==0 else { throw POSIXError(.EIO) }
        return fl.l_type == F_UNLCK ? nil : fl.l_pid
    }
    private func sameServerDirectory() -> Bool {
        if let saved=directoryIdentity {
            guard let d=try? Self.identity(directory), d.st_dev==saved.0, d.st_ino==saved.1, d.st_mode&0o077==0 else { return false }
        }
        return true
    }
    public func matches(prefixPath: String) -> Bool {
        guard URL(fileURLWithPath:prefixPath).standardizedFileURL.path == prefix,
              let s = try? Self.identity(prefix), s.st_dev==dev, s.st_ino==ino else { return false }
        return sameServerDirectory()
    }

    // A disconnected volume takes the prefix away, but Wine's socket and lock are on
    // the internal disk. Stop only the child that still holds that very lock; never look
    // up another server by path.
    private func stopAfterVolumeLoss(grace: TimeInterval) {
        var current = stat()
        guard lstat(prefix, &current) != 0,
              [ENOENT, ENXIO, ESTALE, EIO, ENODEV].contains(errno),
              directoryIdentity != nil, sameServerDirectory(), child.isRunning,
              (try? lockOwner()) == child.processIdentifier else { return }
        let stopped = child.stop(signal: SIGINT, grace: grace, killWait: 0.5, escalate: allowForce)
        fputs("EXEVERY_PREFIX_UNAVAILABLE owned_server_stopped=\(stopped ? 1 : 0)\n", stderr)
    }
    /// How long a starting server may take to open its socket. The first run of a newly
    /// installed wineserver waits several seconds for macOS to check the binary. The wait
    /// ends as soon as the socket is up or the server exits.
    public static let defaultReadyTimeout: TimeInterval = 20
    static let maxReadyTimeout: TimeInterval = 30
    public init(executable: String, prefixPath: String, environment: [String:String], readyTimeout: TimeInterval = OwnedWineServer.defaultReadyTimeout, allowForce: Bool = true) throws {
        self.allowForce = allowForce
        prefix=URL(fileURLWithPath:prefixPath).standardizedFileURL.path
        guard prefixPath.hasPrefix("/"), environment["WINEPREFIX"].map({ URL(fileURLWithPath:$0).standardizedFileURL.path })==prefix else { throw POSIXError(.EINVAL) }
        let s = try Self.identity(prefix); dev=s.st_dev; ino=s.st_ino
        // Wine's name for the directory is only certain without the high bit; see WineDeviceNumber.
        guard let serverName = WineDeviceNumber.wineServerDirectoryName(dev: s.st_dev, ino: s.st_ino) else {
            fputs("EXEVERY_WINE_SERVER_DIR_UNVERIFIED dev_high_bit=1\n", stderr)
            throw POSIXError(.EOPNOTSUPP)
        }
        directory=String(format:"/private/tmp/.wine-%u/",getuid())+serverName
        // The directory must be this user's own, with no other server in it.
        var ds=stat()
        if lstat(directory,&ds)==0 {
            guard (ds.st_mode&S_IFMT)==S_IFDIR,ds.st_uid==getuid(),ds.st_mode&0o077==0 else { throw POSIXError(.EACCES) }
            let fd=open(directory+"/lock",O_RDONLY|O_NOFOLLOW)
            if fd>=0 {
                defer { close(fd) }
                var fl=flock();fl.l_type=Int16(F_WRLCK);fl.l_whence=Int16(SEEK_SET);fl.l_len=1
                guard fcntl(fd,F_GETLK,&fl)==0,fl.l_type==F_UNLCK else { throw POSIXError(.EBUSY) }
            } else if errno != ENOENT { throw POSIXError(.EACCES) }
        } else if errno != ENOENT { throw POSIXError(.EACCES) }
        // Nothing injected from outside reaches wineserver.
        var env=environment
        env.removeValue(forKey:"DYLD_INSERT_LIBRARIES")
        child=try OwnedChild(executable:executable,arguments:["-f","-p"],environment:env,allowForce:allowForce)
        let end=ProcessInfo.processInfo.systemUptime+max(0,min(readyTimeout,Self.maxReadyTimeout))
        do {
            while child.isRunning && ProcessInfo.processInfo.systemUptime<end {
                var sock=stat()
                if lstat(directory+"/socket",&sock)==0,
                   (sock.st_mode&S_IFMT)==S_IFSOCK,sock.st_uid==getuid(),
                   try lockOwner()==child.processIdentifier, matches(prefixPath:prefix) {
                    let d=try Self.identity(directory)
                    guard d.st_mode&0o077==0 else { throw POSIXError(.EACCES) }
                    directoryIdentity=(d.st_dev,d.st_ino)
                    return
                }
                Thread.sleep(forTimeInterval:0.01)
            }
            throw POSIXError(.ETIMEDOUT)
        } catch { if matches(prefixPath:prefix) { _ = child.stop(escalate:allowForce) } else { child.markUnresolved(ESTALE) }; throw error }
    }
    public var isReady: Bool {
        guard matches(prefixPath:prefix), child.isRunning else { return false }
        do { return try lockOwner()==child.processIdentifier } catch { return false }
    }
    public var processIdentifier: pid_t { child.processIdentifier }
    public var cleanupError: Int32? { child.unresolved }
    /// A server asked to stop kills its processes, gives them 2 s to go, longer right after
    /// it started, and only then saves the registry. Killing it before that loses registry
    /// changes, so it gets well over 2 s; one that is done ends the wait at once.
    @discardableResult public func stop(grace: TimeInterval = 10) -> Bool {
        // When the prefix is no longer the one the server was started for, never signal a
        // process found there.
        guard matches(prefixPath:prefix) else {
            stopAfterVolumeLoss(grace: grace)
            // The server may be gone, but whether it saved the registry is unknown.
            child.markUnresolved(ESTALE)
            return false
        }
        do {
            if child.isRunning, try lockOwner() != child.processIdentifier { child.markUnresolved(ESTALE); return false }
        } catch { child.markUnresolved(EACCES); return false }
        guard child.stop(signal:SIGINT,grace:grace,killWait:0.5,escalate:allowForce) else { return false }
        do {
            var sock=stat()
            let absent=lstat(directory+"/socket",&sock)<0 && errno==ENOENT
            let owner=try lockOwner()
            return absent && owner == nil
        } catch { return false }
    }
    deinit { if !stop() { fputs("EXEVERY_PREFIX_CLEANUP_UNRESOLVED prefix=\(prefix)\n",stderr) } }
}
