import CryptoKit
import Darwin
import Foundation

/// Gives an environment made with another runtime what this one registers: services,
/// classes, type libraries.
///
/// Wine's own update at a start is switched off (`.update-timestamp`), since it would set
/// back what the user and installers changed. Here it runs once for each runtime, before
/// the program, and then every value the registry had before is put back. Only what was
/// missing stays, and defaults that nobody had changed since the last update.
///
/// `begin` comes before the server starts, `finish` after it has stopped. In between, the
/// registry and the Windows folder of before are in `.exevery-registrations-update`. A start
/// that was cut off leaves them there, and exevery-core puts them back before it writes to
/// the registry again (`restore_unfinished_registrations`).
public final class PrefixRegistrations {
    static let stampName = ".exevery-registrations-runtime"
    static let failedName = ".exevery-registrations-failed"
    static let backupName = ".exevery-registrations-update"
    static let discardedName = ".exevery-registrations-old"
    static let lockName = ".exevery-registrations.lock"
    /// What the last update left, to tell a default from somebody's choice.
    static let baseName = ".exevery-registrations-base"
    /// Changes when an update does more than before.
    static let format = "1"
    static let maxFailures = 3
    /// Wine writes its files again, so they need space of their own until the end.
    static let neededSpace: Int64 = 1_500_000_000
    /// The first Wine command after a runtime was installed also waits for macOS to check it.
    public static let timeout: TimeInterval = 240
    /// Restart only: without it wineboot also starts the programs that begin with Windows.
    public static let arguments = ["wineboot", "-u", "-r"]

    private static let hives = ["system.reg", "user.reg", "userdef.reg"]
    private static let windows = "drive_c/windows"
    /// Files Wine's update writes over although the user or exevery-core changed them.
    private static let ownFiles = [
        "system32/ntdll.dll", "system.ini", "win.ini",
        "system32/drivers/etc/hosts", "system32/drivers/etc/networks",
        "system32/drivers/etc/protocol", "system32/drivers/etc/services",
    ]

    /// The folders whose copies of Wine's files exevery-core renews, and its record of the
    /// runtime they are from (`sync_arm64_fex_prefix_builtin_copies`).
    private static let copies: Set<String> = [
        "", "system32", "system32/drivers", "system32/windowspowershell/v1.0",
        "syswow64", "syswow64/drivers", "syswow64/windowspowershell/v1.0",
    ]
    private static let copiesName = ".exevery-builtin-copies-runtime"

    private let prefix: String
    private let identity: String
    private let lock: Int32
    public let environment: [String: String]

    private init(prefix: String, identity: String, lock: Int32, environment: [String: String]) {
        self.prefix = prefix; self.identity = identity; self.lock = lock
        // As when an environment is made: no window, no question. Wine Mono is registered
        // by a step of its own, and not over Microsoft's .NET.
        var environment = WineAddonPolicy.bootstrapEnvironment(environment)
        environment["WINEDLLOVERRIDES", default: ""] += ";mscoree=d"
        self.environment = environment
    }
    deinit { close(lock) }

    /// The installer may keep this object alive for its whole session.
    public func serverDidRestart() {
        _ = flock(lock, LOCK_UN)
    }

    /// The runtime by what is in it: `runtime.json` lists every file with its checksum, and
    /// a revision's name can stay the same while it is being made.
    static func identity(runtime: String) -> String? {
        guard let list = try? Data(contentsOf: URL(fileURLWithPath: runtime + "/wine/runtime.json")), !list.isEmpty else { return nil }
        return SHA256.hash(data: list).map { String(format: "%02x", $0) }.joined() + " " + format
    }

    private static func text(_ path: String) -> String? {
        (try? String(contentsOfFile: path, encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// An environment that Wine has just made has everything this runtime registers.
    public static func markCurrent(plan: MetalLaunchPlan) {
        guard let prefix = plan.environment["WINEPREFIX"], let runtime = plan.environment["EXEVERY_METAL_RUNTIME_DIR"],
              let identity = identity(runtime: runtime) else { return }
        try? (identity + "\n").write(toFile: "\(prefix)/\(stampName)", atomically: true, encoding: .utf8)
    }

    /// Nil when there is nothing to do, and when the environment cannot be prepared for it:
    /// it then starts as it is.
    public static func begin(plan: MetalLaunchPlan) -> PrefixRegistrations? {
        guard let prefix = plan.environment["WINEPREFIX"], !prefix.isEmpty,
              let runtime = plan.environment["EXEVERY_METAL_RUNTIME_DIR"], !runtime.isEmpty,
              let identity = identity(runtime: runtime),
              text("\(prefix)/\(stampName)") != identity,
              text("\(prefix)/\(failedName)") != "\(identity) \(maxFailures)",
              MetalRunnerPlanner.isPrefixHealthy(plan: plan),
              !OwnedScriptLaunch.prefixServerIsRunning(prefix) else { return nil }
        let lock = open("\(prefix)/\(lockName)", O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard lock >= 0 else { return nil }
        guard flock(lock, LOCK_EX | LOCK_NB) == 0 else { close(lock); return nil }
        let update = PrefixRegistrations(prefix: prefix, identity: identity, lock: lock, environment: plan.environment)
        do {
            try restoreUnfinished(prefix: prefix)
            try update.keep()
            fputs("EXEVERY_PREFIX_REGISTRATIONS result=started\n", stderr)
            return update
        } catch {
            fputs("EXEVERY_PREFIX_REGISTRATIONS result=skipped error=\(error)\n", stderr)
            try? restoreUnfinished(prefix: prefix)
            return nil
        }
    }

    /// Whether another start is updating this environment now.
    public static func isUpdating(prefix: String) -> Bool {
        let fd = open("\(prefix)/\(lockName)", O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        return flock(fd, LOCK_SH | LOCK_NB) != 0 && errno == EWOULDBLOCK
    }

    public static func needsRecovery(prefix: String) -> Bool {
        var info = stat()
        return lstat("\(prefix)/\(backupName)", &info) == 0 || errno != ENOENT
    }

    // A guest can replace directories. Never follow links out of the environment.
    private static func checkFolder(_ path: String) throws {
        var info = stat()
        guard lstat(path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR else { throw POSIXError(.ENOTDIR) }
    }

    private static func checkParents(_ name: String, in root: String, create: Bool = false) throws {
        var folder = root
        for part in name.split(separator: "/").dropLast() {
            folder += "/" + part
            if create, mkdir(folder, 0o700) != 0 && errno != EEXIST { throw POSIXError(.EIO) }
            try checkFolder(folder)
        }
    }

    private func keep() throws {
        let fm = FileManager.default
        var volume = statfs()
        guard statfs(prefix, &volume) == 0, Int64(volume.f_bavail) * Int64(volume.f_bsize) > Self.neededSpace else {
            throw POSIXError(.ENOSPC)
        }
        try Self.checkParents(Self.windows, in: prefix)
        try Self.checkFolder("\(prefix)/\(Self.windows)")
        let backup = "\(prefix)/\(Self.backupName)", unfinished = backup + ".new"
        try? fm.removeItem(atPath: unfinished)
        try? fm.removeItem(atPath: "\(prefix)/\(Self.discardedName)")
        try fm.createDirectory(atPath: unfinished + "/drive_c", withIntermediateDirectories: true)
        for name in Self.hives + [Self.windows] where fm.fileExists(atPath: "\(prefix)/\(name)") {
            guard clonefile("\(prefix)/\(name)", "\(unfinished)/\(name)", UInt32(CLONE_NOFOLLOW)) == 0 else {
                throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
            }
        }
        // The name says that it is complete.
        try fm.moveItem(atPath: unfinished, toPath: backup)
        // What an installer left for the next start must not run now, without a display.
        let system = URL(fileURLWithPath: "\(prefix)/system.reg")
        var hive = WineHive(try Data(contentsOf: system))
        if hive.takeRunOnce() { try hive.data.write(to: system, options: .atomic) }
    }

    /// Puts back everything that `keep` kept.
    static func restoreUnfinished(prefix: String) throws {
        let backup = "\(prefix)/\(backupName)"
        guard FileManager.default.fileExists(atPath: backup) else { return }
        try checkFolder(backup)
        for name in try files(in: backup) {
            try checkParents(name, in: prefix, create: true)
            let target = "\(prefix)/\(name)"
            guard rename("\(backup)/\(name)", target) == 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        }
        try FileManager.default.removeItem(atPath: backup)
    }

    /// Everything below a folder that is not itself a folder.
    private static func files(in root: String) throws -> [String] {
        try FileManager.default.subpathsOfDirectory(atPath: root).filter {
            var info = stat()
            return lstat("\(root)/\($0)", &info) == 0 && info.st_mode & S_IFMT != S_IFDIR
        }
    }

    /// After the update has ended with `succeeded` and the server has saved the registry.
    /// Returns whether the environment is up to date. Otherwise it is as it was and the next
    /// start tries again, up to `maxFailures` times unless the start was `cancelled`.
    @discardableResult public func finish(succeeded: Bool, cancelled: Bool = false) -> Bool {
        let fm = FileManager.default
        let backup = "\(prefix)/\(Self.backupName)"
        do {
            guard succeeded else { throw POSIXError(.ECANCELED) }
            let hives = Self.hives.filter { fm.fileExists(atPath: "\(backup)/\($0)") }
            let newBase = "\(prefix)/\(Self.baseName).new"
            try? fm.removeItem(atPath: newBase)
            try fm.createDirectory(atPath: newBase, withIntermediateDirectories: true)
            var kept = 0
            var renames: [(String, String)] = []
            for name in hives {
                func hive(_ folder: String) throws -> WineHive {
                    WineHive(try Data(contentsOf: URL(fileURLWithPath: "\(folder)/\(name)")))
                }
                var updated = try hive(prefix)
                guard updated.isComplete else { throw POSIXError(.EIO) }
                if name == "system.reg" { renames = updated.takePendingRenames() }
                try updated.data.write(to: URL(fileURLWithPath: "\(newBase)/\(name)"))
                kept += updated.keep(try hive(backup), base: try? hive("\(prefix)/\(Self.baseName)"))
                try updated.data.write(to: URL(fileURLWithPath: "\(prefix)/\(name)"), options: .atomic)
            }
            // Wine replaces a file in use at the next start. Nothing uses them now.
            for (from, to) in renames {
                guard let from = unixPath(from), fm.fileExists(atPath: from) else { throw POSIXError(.EINVAL) }
                guard let to = unixPath(to), rename(from, to) == 0 else { throw POSIXError(.EIO) }
            }
            try keepUnchangedFiles()
            // From here on the update counts.
            guard rename(backup, "\(prefix)/\(Self.discardedName)") == 0 else { throw POSIXError(.EIO) }
            try? fm.removeItem(atPath: "\(prefix)/\(Self.baseName)")
            try? fm.moveItem(atPath: newBase, toPath: "\(prefix)/\(Self.baseName)")
            try (identity + "\n").write(toFile: "\(prefix)/\(Self.stampName)", atomically: true, encoding: .utf8)
            try? fm.removeItem(atPath: "\(prefix)/\(Self.failedName)")
            try? fm.removeItem(atPath: "\(prefix)/\(Self.discardedName)")
            fputs("EXEVERY_PREFIX_REGISTRATIONS result=updated values_kept=\(kept)\n", stderr)
            return true
        } catch {
            try? fm.removeItem(atPath: "\(prefix)/\(Self.baseName).new")
            removeTemporaryFiles()
            do { try Self.restoreUnfinished(prefix: prefix) } catch {
                fputs("EXEVERY_PREFIX_REGISTRATIONS result=restore_failed error=\(error)\n", stderr)
            }
            var count = 0
            if !cancelled {
                let last = Self.text("\(prefix)/\(Self.failedName)") ?? ""
                count = (last.hasPrefix(identity + " ") ? Int(last.dropFirst(identity.count + 1)) ?? 0 : 0) + 1
                try? "\(identity) \(count)\n".write(toFile: "\(prefix)/\(Self.failedName)", atomically: true, encoding: .utf8)
            }
            fputs("EXEVERY_PREFIX_REGISTRATIONS result=\(cancelled ? "cancelled" : "failed") attempt=\(count) error=\(error)\n", stderr)
            return false
        }
    }

    private func unixPath(_ path: String) -> String? {
        let path = path.hasPrefix("\\??\\") ? String(path.dropFirst(4)) : path
        guard path.lowercased().hasPrefix("c:\\windows\\") else { return nil }
        let relative = path.dropFirst(11).replacingOccurrences(of: "\\", with: "/")
        let parts = relative.components(separatedBy: "/")
        guard parts.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." && !$0.contains("\0") }),
              (try? Self.checkParents(Self.windows + "/" + relative, in: prefix)) != nil else { return nil }
        return "\(prefix)/\(Self.windows)/" + relative
    }

    /// Wine's update writes every file of its own again. The files of before share their
    /// space with the runtime or a snapshot, so those that are the same go back. Reading a
    /// gigabyte twice takes a slow disk minutes; where exevery-core has recorded that the
    /// copies are this runtime's files, the size is enough.
    private func keepUnchangedFiles() throws {
        let old = "\(prefix)/\(Self.backupName)/\(Self.windows)", new = "\(prefix)/\(Self.windows)"
        let copied = Self.text("\(prefix)/\(Self.copiesName)")?.prefix(64) == identity.prefix(64)
        func same(_ name: String) -> Bool {
            if copied, Self.copies.contains((name as NSString).deletingLastPathComponent.lowercased()) { return true }
            guard let a = try? Data(contentsOf: URL(fileURLWithPath: "\(old)/\(name)")) else { return false }
            return a == (try? Data(contentsOf: URL(fileURLWithPath: "\(new)/\(name)")))
        }
        try Self.checkParents(Self.windows + "/file", in: prefix)
        let temporary = "\(prefix)/\(Self.baseName).new/file"
        for name in try Self.files(in: old) {
            var a = stat(), b = stat()
            guard lstat("\(old)/\(name)", &a) == 0, a.st_mode & S_IFMT == S_IFREG, lstat("\(new)/\(name)", &b) == 0 else { continue }
            let untouched = a.st_size == b.st_size && a.st_mtimespec.tv_sec == b.st_mtimespec.tv_sec && a.st_mtimespec.tv_nsec == b.st_mtimespec.tv_nsec
            if untouched { continue }
            let own = Self.ownFiles.contains(name.lowercased())
            guard own || (a.st_size == b.st_size && same(name)) else { continue }
            // The backup must stay complete until all replacements have committed.
            try Self.checkParents(name, in: new)
            guard clonefile("\(old)/\(name)", temporary, UInt32(CLONE_NOFOLLOW)) == 0,
                  rename(temporary, "\(new)/\(name)") == 0 else { throw POSIXError(.EIO) }
        }
    }

    /// What an update that was cut off left of the files it could not replace at once.
    private func removeTemporaryFiles() {
        let fm = FileManager.default
        for folder in ["system32", "syswow64"] {
            guard (try? Self.checkParents(Self.windows + "/" + folder + "/file", in: prefix)) != nil else { continue }
            let path = "\(prefix)/\(Self.windows)/\(folder)"
            for name in (try? fm.contentsOfDirectory(atPath: path)) ?? []
            where name.hasPrefix("dll") && name.hasSuffix(".tmp") && !fm.fileExists(atPath: "\(prefix)/\(Self.backupName)/\(Self.windows)/\(folder)/\(name)") {
                unlink("\(path)/\(name)")
            }
        }
    }
}

/// A registry file as wineserver saves it, kept as the bytes it had.
public struct WineHive {
    private struct Key {
        var header: Data
        var body: Data
    }
    private var start: Data
    private var keys: [Key] = []

    public init(_ data: Data) {
        // Every key is `\n[name] time\n` and its lines up to the next one.
        var heads: [Int] = []
        data.withUnsafeBytes { (bytes: UnsafeRawBufferPointer) in
            guard let base = bytes.baseAddress else { return }
            var at = 0
            while at < bytes.count {
                if bytes[at] == UInt8(ascii: "[") { heads.append(at) }
                guard let end = memchr(base + at, 10, bytes.count - at) else { break }
                at = base.distance(to: UnsafeRawPointer(end)) + 1
            }
        }
        let data = data.startIndex == 0 ? data : Data(data)
        start = data.prefix(heads.first ?? data.count)
        for (index, head) in heads.enumerated() {
            let end = index + 1 < heads.count ? heads[index + 1] : data.count
            let line = data[head..<end].firstIndex(of: 10).map { $0 + 1 } ?? end
            keys.append(Key(header: data[head..<line], body: data[line..<end]))
        }
    }

    public var data: Data {
        var out = start
        for key in keys { out.append(key.header); out.append(key.body) }
        return out
    }

    /// Whether Wine saved it: a server that was cut off leaves the old file, not half a one.
    public var isComplete: Bool { start.range(of: Data("\n#arch=".utf8)) != nil }

    private static func name(_ header: Data) -> Data {
        header.lastIndex(of: UInt8(ascii: "]")).map { header[header.startIndex..<$0] } ?? header
    }

    /// A key's lines: a value goes on in the next line after a `\` at the end.
    private static func values(_ body: Data) -> [(name: Data?, text: Data)] {
        var out: [(Data?, Data)] = []
        var at = body.startIndex
        while at < body.endIndex {
            let begin = at
            var end = at
            repeat {
                end = body[at...].firstIndex(of: 10) ?? body.endIndex
                at = min(end + 1, body.endIndex)
            } while at < body.endIndex && end > begin && body[end - 1] == UInt8(ascii: "\\")
            var name: Data?
            if body[begin] == UInt8(ascii: "@") {
                name = body[begin...begin]
            } else if body[begin] == UInt8(ascii: "\"") {
                var i = begin + 1
                while i < end, body[i] != UInt8(ascii: "\"") { i += body[i] == UInt8(ascii: "\\") ? 2 : 1 }
                name = body[begin..<min(i + 1, end)]
            }
            out.append((name, body[begin..<at]))
        }
        return out
    }

    private static let runOnce = [Data(#"\\RunOnce"#.utf8), Data(#"\\RunServicesOnce"#.utf8)]
    private static func isRunOnce(_ name: Data) -> Bool { runOnce.contains { name.suffix($0.count).elementsEqual($0) } }

    /// Empties the keys whose programs run once at the next start. Returns whether there were any.
    mutating func takeRunOnce() -> Bool {
        var found = false
        for i in keys.indices where Self.isRunOnce(Self.name(keys[i].header)) {
            let values = Self.values(keys[i].body)
            guard values.contains(where: { $0.name != nil }) else { continue }
            keys[i].body = values.filter { $0.name == nil }.reduce(into: Data()) { $0.append($1.text) }
            found = true
        }
        return found
    }

    /// Takes out the files that are to be replaced at the next start: from, to.
    mutating func takePendingRenames() -> [(String, String)] {
        let key = Data(#"[System\\ControlSet001\\Control\\Session Manager"#.utf8), value = Data(#""PendingFileRenameOperations""#.utf8)
        guard let i = keys.firstIndex(where: { Self.name($0.header) == key }) else { return [] }
        let values = Self.values(keys[i].body)
        guard let text = values.first(where: { $0.name == value })?.text,
              let line = String(data: text, encoding: .utf8), let open = line.range(of: #"=str(7):""#), let end = line.lastIndex(of: "\"") else { return [] }
        let paths = line[open.upperBound..<end].replacingOccurrences(of: #"\\"#, with: "\u{1}")
            .components(separatedBy: #"\0"#).map { $0.replacingOccurrences(of: "\u{1}", with: #"\"#) }
        keys[i].body = values.filter { $0.name != value }.reduce(into: Data()) { $0.append($1.text) }
        return stride(from: 0, to: paths.count - 1, by: 2).map { i in
            (paths[i], paths[i + 1].hasPrefix("!") ? String(paths[i + 1].dropFirst()) : paths[i + 1])
        }
    }

    /// Puts back every value that `before` had with other data, except where `before` still
    /// had what `base` has: a default that nobody changed. What is only here stays, unless
    /// `base` had it and somebody deleted it since. What the update deleted stays deleted, but
    /// for the programs to run once. Returns how many values it put back.
    public mutating func keep(_ before: WineHive, base: WineHive?) -> Int {
        func index(_ hive: WineHive) -> [Data: Data] {
            Dictionary(hive.keys.map { (Self.name($0.header), $0.body) }, uniquingKeysWith: { first, _ in first })
        }
        func byName(_ body: Data?) -> [Data: Data] {
            Dictionary(body.map(Self.values)?.compactMap { value in value.name.map { ($0, value.text) } } ?? [],
                       uniquingKeysWith: { first, _ in first })
        }
        let old = index(before), defaults = base.map(index) ?? [:]
        var count = 0
        keys.removeAll { old[Self.name($0.header)] == nil && defaults[Self.name($0.header)] != nil }
        for i in keys.indices {
            let name = Self.name(keys[i].header)
            guard let was = old[name], was != keys[i].body else { continue }
            let had = byName(was), standard = byName(defaults[name])
            var values = Self.values(keys[i].body).filter { value in
                value.name.map { had[$0] != nil || standard[$0] == nil } ?? true
            }
            for v in values.indices {
                guard let own = values[v].name, let text = had[own], text != values[v].text, standard[own] != text else { continue }
                values[v].text = text; count += 1
            }
            if Self.isRunOnce(name) {
                let present = Set(values.compactMap(\.name))
                let missing = Self.values(was).filter { $0.name.map { !present.contains($0) } ?? false }
                // Before the empty line that ends a key.
                values.insert(contentsOf: missing, at: values.last?.text.count == 1 ? values.count - 1 : values.count)
                count += missing.count
            }
            keys[i].body = values.reduce(into: Data()) { $0.append($1.text) }
        }
        return count
    }
}
