import Foundation
import Darwin

/// The private mailbox of one launch. exevery-core asks for a stop here, and the
/// runner that owns the processes carries it out; neither side acts on a bare PID.
public final class InstanceControl {
    private let fd: Int32
    private let path: String
    private let identity: stat
    private let bindingIdentity: stat
    private let prefix: String
    private let prefixIdentity: stat
    private let token: String
    private let diagnostics: () -> [String: Any]
    private let lock = NSLock()
    private var finished = false
    private var timer: DispatchSourceTimer?
    private static func info(_ fd: Int32) throws -> stat {
        var s=stat(); guard fstat(fd,&s)==0 else { throw POSIXError(.EIO) }; return s
    }
    private static func read(_ fd: Int32, _ name: String, limit: Int) throws -> (Data,stat) {
        let f=openat(fd,name,O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC);guard f>=0 else { throw POSIXError(.ENOENT) };defer { close(f) }
        let s=try info(f)
        guard s.st_uid==getuid(),s.st_mode&S_IFMT==S_IFREG,s.st_mode&0o777==0o600,s.st_nlink==1,s.st_size<=limit else { throw POSIXError(.EACCES) }
        var bytes=[UInt8](repeating:0,count:limit+1);let n=Darwin.read(f,&bytes,bytes.count)
        guard n>=0,n<=limit else { throw POSIXError(.EIO) };return (Data(bytes.prefix(n)),s)
    }
    private func valid() -> Bool {
        var d=stat(),p=stat()
        guard lstat(path,&d)==0,d.st_dev==identity.st_dev,d.st_ino==identity.st_ino,d.st_uid==getuid(),d.st_mode&0o777==0o700,
              lstat(prefix,&p)==0,p.st_dev==prefixIdentity.st_dev,p.st_ino==prefixIdentity.st_ino,
              let (_,b)=try? Self.read(fd,"binding",limit:8192),b.st_dev==bindingIdentity.st_dev,b.st_ino==bindingIdentity.st_ino else { return false }
        return true
    }
    private func write(_ name: String, _ text: String) -> Bool {
        guard valid() else { return false }
        let f=openat(fd,name,O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC,0o600);guard f>=0 else { return false };defer { close(f) }
        let bytes=Array(text.utf8);return bytes.withUnsafeBytes { Darwin.write(f,$0.baseAddress,bytes.count)==bytes.count }
    }
    public convenience init(environment: [String:String], prefixPath: String, owner: OwnedLaunch, resolved: @escaping () -> Bool) throws {
        try self.init(environment: environment, prefixPath: prefixPath, stop: { owner.stop() }, resolved: resolved,
                      diagnostics: { owner.stopDiagnostics })
    }
    public init(environment: [String:String], prefixPath: String, stop: @escaping () -> Bool, resolved: @escaping () -> Bool, cancelExitCode: Int32 = 0, diagnostics: @escaping () -> [String: Any] = { [:] }) throws {
        self.diagnostics = diagnostics
        guard let path=environment["EXEVERY_OWNED_CONTROL_DIR"],let token=environment["EXEVERY_OWNED_CONTROL_TOKEN"],token.count==64,
              let instance=environment["EXEVERY_OWNED_INSTANCE_PATH"] else { throw POSIXError(.EINVAL) }
        self.path=path;self.token=token
        // Resolved as Rust's canonicalize does; Foundation shortens /private/tmp to
        // /tmp.
        guard let canonical=realpath(prefixPath,nil) else { throw POSIXError(.ENOENT) }
        prefix=String(cString:canonical);free(canonical)
        fd=open(path,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC);guard fd>=0 else { throw POSIXError(.EACCES) }
        do {
            identity=try Self.info(fd)
            guard identity.st_uid==getuid(),identity.st_mode&0o777==0o700,identity.st_mode&S_IFMT==S_IFDIR,
                  URL(fileURLWithPath:path).deletingLastPathComponent().path==instance else { throw POSIXError(.EACCES) }
            let (data,b)=try Self.read(fd,"binding",limit:8192);bindingIdentity=b
            guard let object=try JSONSerialization.jsonObject(with:data) as? [String:Any] else { throw NSError(domain:"control.invalid_json",code:22) }
            let checks:[(String,Bool)]=[
                ("version",object["version"] as? Int==1),
                ("token",object["token"] as? String==token),
                ("prefix",object["prefix"] as? String==prefix),
                ("instance",object["instance"] as? String==instance),
                ("uid",(object["uid"] as? NSNumber)?.uint32Value==getuid())]
            for (field,ok) in checks where !ok { throw NSError(domain:"control.binding_"+field,code:22) }
            var p=stat();guard lstat(prefix,&p)==0,p.st_mode&S_IFMT==S_IFDIR,
                  // Sign-extended, as exevery-core writes it.
                  WineDeviceNumber.exactUInt64(object["prefix_dev"])==WineDeviceNumber.signExtended(p.st_dev),
                  WineDeviceNumber.exactUInt64(object["prefix_ino"])==UInt64(p.st_ino) else { throw POSIXError(.ESTALE) }
            prefixIdentity=p
        } catch { close(fd);throw error }
        guard write("ready",token+"\n") else { close(fd);throw POSIXError(.EIO) }
        let source=DispatchSource.makeTimerSource(queue:.global(qos:.userInitiated))
        source.schedule(deadline:.now(),repeating:.milliseconds(25))
        source.setEventHandler { [weak self] in
            guard let self else { return }
            guard self.valid() else { self.complete(clean:false);_ = stop();exit(2) }
            guard let (data,_)=try? Self.read(self.fd,"request",limit:128) else { return }
            guard String(data:data,encoding:.utf8)=="stop \(self.token)\n" else { return }
            let marked = self.write("cancelled", self.token+"\n")
            let ok=stop() && resolved() && marked
            self.complete(clean:ok)
            exit(ok ? cancelExitCode : 2)
        }
        timer=source;source.resume()
    }
    public func complete(clean: Bool) {
        lock.lock();defer { lock.unlock() }
        guard !finished else { return };finished=true
        if !clean {
            var object = diagnostics()
            object["token"] = token
            if let data = try? JSONSerialization.data(withJSONObject: object), data.count <= 8192,
               let text = String(data: data, encoding: .utf8) { _ = write("diagnostic", text) }
        }
        _ = write("result",(clean ? "clean " : "unresolved ")+token+"\n")
        timer?.cancel();timer=nil
    }
    public func allowInstallerFinish() {
        _ = write("installer-finish-ready", token + "\n")
    }
    public func installerFinishRequested() -> Bool {
        guard valid(), let (data, _) = try? Self.read(fd, "installer-finish-request", limit: 128) else { return false }
        return String(data: data, encoding: .utf8) == token + "\n"
    }
    deinit { timer?.cancel();close(fd) }
}
