import Darwin
import Foundation

/// Observation only: none of these PIDs grant signal or ownership authority.
public enum PrefixResidualCensus {
    public enum Verdict: Equatable { case quiet, residual, unresolved }
    /// Fixed labels only: never carry argv, environment, paths, PID lists or tool text.
    public enum Stage: String, CaseIterable, Sendable {
        case prefixStat = "prefix_stat", identity = "pid_identity"
        case pidEstimate = "pid_estimate", pidRead = "pid_read", image = "pid_image"
        case argvSize = "argv_size", argvRead = "argv_read", argvParse = "argv_parse"
        case toolLaunch = "lsof_launch", toolResult = "lsof_result", pidParse = "lsof_pid_parse"
        case identityBefore = "identity_before", identityAfter = "identity_after"
        case prefixAfter = "prefix_after", unexpected
    }
    public enum Reason: String, Sendable {
        case syscallFailed = "syscall_failed", invalidLength = "invalid_length"
        case malformedData = "malformed_data", launchFailed = "launch_failed"
        case stderrDrainTimeout = "stderr_drain_timeout", stderrPresent = "stderr_present"
        case toolFailed = "tool_failed", identityChanged = "identity_changed"
        case prefixChanged = "prefix_changed", unexpected
    }
    public enum StderrClass: String, Sendable { case empty, present }
    public struct Failure: Error {
        public let stage: Stage
        public let detail: Reason
        public let osError: Int32?
        public let toolExit: Int32?
        public let stderrClass: StderrClass?
        public let returnedLength: Int?
        public var reason: String { "census_read_failed" }
        public init(stage: Stage, detail: Reason, osError: Int32? = nil, toolExit: Int32? = nil, stderrClass: StderrClass? = nil, returnedLength: Int? = nil) {
            self.stage = stage; self.detail = detail; self.osError = osError
            self.toolExit = toolExit; self.stderrClass = stderrClass; self.returnedLength = returnedLength
        }
        public var diagnostics: [String: Any] {
            var value: [String: Any] = ["stage": "prefix_residual", "reason": reason, "census_stage": stage.rawValue, "census_reason": detail.rawValue]
            if let osError { value["os_error"] = osError }
            if let toolExit { value["tool_exit"] = toolExit }
            if let stderrClass { value["stderr_class"] = stderrClass.rawValue }
            if let returnedLength { value["returned_length"] = returnedLength }
            return value
        }
    }
    public static func isWineImage(_ image: String) -> Bool {
        ["wine", "wine64", "wine-preloader", "wine64-preloader", "wineserver", "exevery-metal-runner"]
            .contains(URL(fileURLWithPath: image).lastPathComponent.lowercased())
    }
    public static func classify(image: String, prefixMatches: Bool, hasPrefixResource: Bool,
                                identityStable: Bool, readSucceeded: Bool) -> Verdict {
        guard readSucceeded, identityStable else { return .unresolved }
        return hasPrefixResource || (isWineImage(image) && prefixMatches) ? .residual : .quiet
    }
    private struct Identity: Equatable { let sec: UInt64; let usec: UInt64; let uid: UInt32 }
    private static func identity(_ pid: pid_t) throws -> Identity? {
        var value = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.stride)
        let read = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &value, size)
        let savedErrno = errno
        if read == 0 && savedErrno == ESRCH { return nil }
        guard read == size else { throw Failure(stage: .identity, detail: read <= 0 ? .syscallFailed : .invalidLength, osError: read <= 0 ? savedErrno : nil, returnedLength: Int(read)) }
        return Identity(sec: value.pbi_start_tvsec, usec: value.pbi_start_tvusec, uid: value.pbi_uid)
    }
    /// Match a capture window to a running environment without sending process
    /// arguments or prefix paths to the web UI. This is a display hint only.
    public static func gameOwner(
        pid: pid_t, dataDirectory: String, instances: [String]
    ) -> (instance: String, exe: String)? {
        guard pid > 0, !instances.isEmpty,
              let before = try? identity(pid), before.uid == getuid(),
              let process = try? processArguments(pid), let raw = process.environment, raw.hasPrefix("/")
        else { return nil }
        // Profile writes must retain the program's spelling, including the DXMT section name.
        guard let exe = windowsExecutableName(executable: process.executable, argv0: process.argv0, preserveCase: true)
        else { return nil }
        let prefix = URL(fileURLWithPath: raw).standardizedFileURL.resolvingSymlinksInPath().path
        let matches = instances.filter { instance in
            guard let url = ShellInstanceID.directoryURL(dataDirectory: dataDirectory, instanceID: instance) else { return false }
            let path = ShellHTTPBridge.hostMetalPrefixPath(instanceURL: url)
            return URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath().path == prefix
        }
        guard matches.count == 1, let after = try? identity(pid), before == after else { return nil }
        return (matches[0], exe)
    }

    /// In Game Mode the process runs the Wine loader from an app bundle, so its path ends in
    /// "wine" and argv[0] names the Windows program. A program can be started with any argv[0];
    /// the bundle in the folder "loaders" is then the one named after its file, without ".exe".
    public static func windowsExecutableName(executable: String, argv0: String, preserveCase: Bool = false) -> String? {
        func name(_ part: Substring) -> String { preserveCase ? String(part) : part.lowercased() }
        let named = [executable, argv0].lazy
            .compactMap { $0.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(name) }
            .first { $0.lowercased().hasSuffix(".exe") }
        if let named { return named }
        let parts = executable.split(separator: "/")
        guard parts.count > 4, parts.suffix(3).elementsEqual(["Contents", "MacOS", "wine"]),
              parts[parts.count - 5] == "loaders", parts[parts.count - 4].hasSuffix(".app")
        else { return nil }
        let program = name(parts[parts.count - 4].dropLast(4))
        // Other names keep their ending, as "service.aes".
        return program.isEmpty || program.contains(".") ? nil : program + ".exe"
    }

    private static func isLoader(_ path: String) -> Bool {
        switch path.split(separator:"/").last {
        case "wine","wine64","wine-preloader","wine64-preloader": return true
        default: return false
        }
    }

    /// Read only the program slot, never a path from a document argument.
    /// Check the process identity on both sides of the environment read.
    public static func observedClients(inPrefix prefix:String) -> [ShellHTTPBridge.WineClient] {
        guard prefix.hasPrefix("/") else { return [] }
        let root = URL(fileURLWithPath:prefix).standardizedFileURL.path
        let estimate = Int(proc_listallpids(nil,0))
        guard estimate > 0 else { return [] }
        var ids = [pid_t](repeating:0,count:estimate * 2)
        let bytes = Int32(ids.count * MemoryLayout<pid_t>.stride)
        let count = Int(proc_listallpids(&ids,bytes))
        guard count > 0 else { return [] }
        var image = [CChar](repeating:0,count:Int(MAXPATHLEN) * 4)
        let capacity = UInt32(image.count)
        var result = [ShellHTTPBridge.WineClient]()
        for pid in ids.prefix(count) where pid > 1 {
            let length = Int(proc_pidpath(pid,&image,capacity))
            guard length > 0, length < image.count,
                  isLoader(String(decoding:image.prefix(length).map { UInt8(bitPattern:$0) },as:UTF8.self)),
                  let before = try? identity(pid), before.uid == getuid(),
                  let args = try? processArguments(pid), isLoader(args.executable),
                  let env = args.environment, env.hasPrefix("/"),
                  URL(fileURLWithPath:env).standardizedFileURL.path == root,
                  (try? identity(pid)) == before else { continue }
            let program = args.program.replacingOccurrences(of:"\\",with:"/")
            guard program.lowercased().hasSuffix(".exe") else { continue }
            result.append(.init(pid:pid, arguments:[program], started:before.sec * 1_000_000 + before.usec))
        }
        return result
    }

    private static func prefixEnvironment(_ pid: pid_t) throws -> String? {
        try processArguments(pid).environment
    }
    /// The executable path recorded at exec time, and WINEPREFIX if set.
    /// The recorded path survives the binary being replaced or deleted on
    /// disk, which is exactly when `proc_pidpath` has nothing to return.
    private static func processArguments(_ pid: pid_t) throws -> (executable: String, argv0: String, program: String, environment: String?) {
        var mib: [Int32] = [CTL_KERN, KERN_PROCARGS2, pid]
        var size = 0
        let sizeResult = sysctl(&mib, 3, nil, &size, nil, 0)
        let sizeErrno = errno
        guard sizeResult == 0, size > 4, size <= 512 * 1024 else {
            throw Failure(stage: .argvSize, detail: sizeResult == 0 ? .invalidLength : .syscallFailed, osError: sizeResult == 0 ? nil : sizeErrno, returnedLength: size)
        }
        var bytes = [UInt8](repeating: 0, count: size)
        let readResult = sysctl(&mib, 3, &bytes, &size, nil, 0)
        let readErrno = errno
        guard readResult == 0 else { throw Failure(stage: .argvRead, detail: .syscallFailed, osError: readErrno, returnedLength: size) }
        let argc = bytes.withUnsafeBytes { $0.loadUnaligned(as: Int32.self) }
        guard argc >= 0 else { throw Failure(stage: .argvParse, detail: .malformedData, returnedLength: size) }
        var position = 4
        func field() throws -> String {
            guard position < size, let end = bytes[position..<size].firstIndex(of: 0) else { throw Failure(stage: .argvParse, detail: .malformedData, returnedLength: size) }
            defer { position = end + 1 }
            return String(decoding: bytes[position..<end], as: UTF8.self)
        }
        let executable = try field() // Actual executable; argv strings can contain '='.
        while position < size && bytes[position] == 0 { position += 1 }
        var argv0 = "", program = ""
        for index in 0..<argc {
            let argument = try field()
            if index == 0 { argv0 = argument; program = argument }
            if index == 1 && isLoader(argv0) { program = argument }
        }
        while position < size && bytes[position] == 0 { position += 1 }
        while position < size {
            let entry = try field()
            if entry.hasPrefix("WINEPREFIX=") { return (executable, argv0, program, String(entry.dropFirst(11))) }
        }
        return (executable, argv0, program, nil)
    }
    /// lsof exits 1 with nothing on stderr when something disappears while it
    /// reads, as during a stop. Look again shortly; a result that stays that way
    /// is still a failure.
    static let partialResultRetries = 2
    private static func resourcePIDsSettled(_ prefix: String) throws -> Set<pid_t> {
        var attempt = 0
        while true {
            do { return try resourcePIDs(prefix) }
            catch let failure as Failure where isPartialResult(failure) && attempt < partialResultRetries {
                attempt += 1
                usleep(300_000)
            }
        }
    }
    public static func isPartialResult(_ failure: Failure) -> Bool {
        failure.stage == .toolResult && failure.detail == .toolFailed && failure.toolExit == 1 && failure.stderrClass == .empty
    }
    /// The prefix as lsof prints it in the C locale: the kernel's own path, with
    /// every byte outside ASCII as `\\xNN`.
    private static func listedPath(_ prefix: String) throws -> [UInt8] {
        let folder = open(prefix, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
        guard folder >= 0 else { throw Failure(stage: .prefixStat, detail: .syscallFailed, osError: errno) }
        defer { close(folder) }
        var path = [UInt8](repeating: 0, count: Int(MAXPATHLEN))
        guard fcntl(folder, F_GETPATH, &path) == 0 else { throw Failure(stage: .prefixStat, detail: .syscallFailed, osError: errno) }
        return try path.prefix { $0 != 0 }.flatMap { byte -> [UInt8] in
            if byte >= 0x80 { return Array(String(format: "\\x%02x", byte).utf8) }
            guard byte >= 0x20, byte != 0x7f else { throw Failure(stage: .prefixStat, detail: .malformedData) }
            return [byte]
        }
    }
    /// Every process with something open in the prefix. Lists what is open and
    /// picks by path: `lsof +D` would walk the whole prefix, which takes seconds.
    private static func resourcePIDs(_ prefix: String) throws -> Set<pid_t> {
        let folder = try listedPath(prefix)
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
        process.arguments = ["-nP", "-Fn"]
        process.environment = ProcessInfo.processInfo.environment.merging(["LC_ALL": "C"]) { $1 }
        let output = Pipe(), errors = Pipe()
        process.standardOutput = output; process.standardError = errors
        // Drain stderr concurrently so a failed census cannot block a pipe.
        let group = DispatchGroup(); let errorData = CensusData()
        group.enter()
        errors.fileHandleForReading.readabilityHandler = { handle in
            let data = handle.availableData
            if data.isEmpty { handle.readabilityHandler = nil; group.leave() }
            else { errorData.append(data) }
        }
        defer {
            errors.fileHandleForReading.readabilityHandler = nil
            try? output.fileHandleForReading.close(); try? errors.fileHandleForReading.close()
        }
        do { try process.run() }
        catch {
            // Process.run wraps its syscall error; errno here may already be stale.
            let wrapped = error as NSError
            let underlying = wrapped.userInfo[NSUnderlyingErrorKey] as? NSError
            let posix = wrapped.domain == NSPOSIXErrorDomain ? wrapped : underlying
            let code = posix.flatMap { $0.domain == NSPOSIXErrorDomain ? Int32(exactly: $0.code) : nil }
            throw Failure(stage: .toolLaunch, detail: .launchFailed, osError: code)
        }
        try? output.fileHandleForWriting.close(); try? errors.fileHandleForWriting.close()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let drained = group.wait(timeout: .now() + 1) == .success
        let stderrEmpty = errorData.isEmpty
        let stderrClass: StderrClass = stderrEmpty ? .empty : .present
        let exit = process.terminationStatus
        // This process has files open too, so an empty list is not an answer.
        guard drained, stderrEmpty, exit == 0, !data.isEmpty else {
            throw Failure(stage: .toolResult, detail: !drained ? .stderrDrainTimeout : (!stderrEmpty ? .stderrPresent : .toolFailed), toolExit: exit, stderrClass: stderrClass)
        }
        var result = Set<pid_t>(), pid: pid_t?
        for line in data.split(separator: UInt8(ascii: "\n")) {
            let value = line.dropFirst()
            switch line.first {
            case UInt8(ascii: "p"):
                guard let owner = pid_t(String(decoding: value, as: UTF8.self)), owner > 0 else {
                    throw Failure(stage: .pidParse, detail: .malformedData, toolExit: exit, stderrClass: stderrClass)
                }
                pid = owner
            case UInt8(ascii: "n") where value.starts(with: folder) && [nil, UInt8(ascii: "/")].contains(value.dropFirst(folder.count).first):
                guard let pid else { throw Failure(stage: .pidParse, detail: .malformedData, toolExit: exit, stderrClass: stderrClass) }
                result.insert(pid)
            default: break
            }
        }
        return result
    }
    public static func scan(prefixPath: String) -> Result<[pid_t], Failure> {
        do {
            var prefixInfo = stat()
            let statResult = stat(prefixPath, &prefixInfo)
            let statErrno = errno
            guard statResult == 0 else { throw Failure(stage: .prefixStat, detail: .syscallFailed, osError: statErrno) }
            // Only this user's processes matter here; open files in the prefix are
            // checked separately, across all processes.
            // proc_listpids returns bytes (proc_listallpids returns a PID count).
            let estimate = proc_listpids(UInt32(PROC_UID_ONLY), geteuid(), nil, 0)
            let estimateErrno = errno
            guard estimate > 0 else { throw Failure(stage: .pidEstimate, detail: .syscallFailed, osError: estimateErrno, returnedLength: Int(estimate)) }
            var pids = [pid_t](repeating: 0, count: Int(estimate) / MemoryLayout<pid_t>.stride * 2)
            let capacity = Int32(pids.count * MemoryLayout<pid_t>.stride)
            let bytes = proc_listpids(UInt32(PROC_UID_ONLY), geteuid(), &pids, capacity)
            let listErrno = errno
            guard bytes > 0, bytes < capacity, Int(bytes) % MemoryLayout<pid_t>.stride == 0 else { throw Failure(stage: .pidRead, detail: bytes <= 0 ? .syscallFailed : .invalidLength, osError: bytes <= 0 ? listErrno : nil, returnedLength: Int(bytes)) }
            let count = Int(bytes) / MemoryLayout<pid_t>.stride
            var candidates: [(pid_t, Identity, String)] = []
            for pid in pids.prefix(Int(count)) where pid > 0 && pid != getpid() {
                guard let before = try identity(pid), before.uid == geteuid() else { continue }
                var image = [CChar](repeating: 0, count: 4096)
                let path: String
                if proc_pidpath(pid, &image, UInt32(image.count)) > 0 {
                    path = String(decoding: image.prefix { $0 != 0 }.map(UInt8.init(bitPattern:)), as: UTF8.self)
                } else {
                    let pathErrno = errno
                    if try identity(pid) == nil { continue }
                    // ENOENT: alive, but its executable was replaced or removed, as
                    // by an update. ESRCH: alive, but the volume its executable was
                    // on went away. Classify both by the path they were started
                    // from; anything else fails closed.
                    guard pathErrno == ENOENT || pathErrno == ESRCH else {
                        throw Failure(stage: .image, detail: .syscallFailed, osError: pathErrno)
                    }
                    do { path = try processArguments(pid).executable }
                    catch {
                        if try identity(pid) == nil { continue }
                        throw Failure(stage: .image, detail: .syscallFailed, osError: pathErrno)
                    }
                }
                if isWineImage(path) { candidates.append((pid, before, path)) }
            }
            // Includes cwd, mapped images, registry and any native helper's
            // actual prefix resources. An inherited environment alone is not one.
            var residuals = try resourcePIDsSettled(prefixPath)
            for (pid, before, image) in candidates {
                guard let current = try identity(pid) else { continue }
                guard before == current else { throw Failure(stage: .identityBefore, detail: .identityChanged) }
                let environment: String?
                do { environment = try prefixEnvironment(pid) }
                catch { if try identity(pid) == nil { continue }; throw error }
                guard let after = try identity(pid) else { continue }
                let matches = environment.map { ShellHTTPBridge.processBelongsToPrefix(processPrefix: $0, processCwd: nil, targetPrefixPath: prefixPath) } ?? false
                switch classify(image: image, prefixMatches: matches, hasPrefixResource: residuals.contains(pid), identityStable: before == after, readSucceeded: true) {
                case .residual: residuals.insert(pid)
                case .unresolved: throw Failure(stage: .identityAfter, detail: .identityChanged)
                case .quiet: break
                }
            }
            var after = stat()
            let afterResult = stat(prefixPath, &after)
            let afterErrno = errno
            guard afterResult == 0, after.st_dev == prefixInfo.st_dev, after.st_ino == prefixInfo.st_ino else {
                throw Failure(stage: .prefixAfter, detail: afterResult == 0 ? .prefixChanged : .syscallFailed, osError: afterResult == 0 ? nil : afterErrno)
            }
            return .success(residuals.sorted())
        } catch let failure as Failure { return .failure(failure) }
        catch { return .failure(Failure(stage: .unexpected, detail: .unexpected)) }
    }
}
private final class CensusData: @unchecked Sendable {
    private let lock = NSLock(); private var data = Data()
    func append(_ chunk: Data) { lock.lock(); defer { lock.unlock() }; if data.count < 65536 { data.append(chunk) } }
    var isEmpty: Bool { lock.lock(); defer { lock.unlock() }; return data.isEmpty }
}
