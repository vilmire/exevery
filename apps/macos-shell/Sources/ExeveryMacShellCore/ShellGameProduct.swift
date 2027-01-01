import Foundation
import CryptoKit
import Darwin

/// Which product an executable that presents frames is, from files on this Mac. Only
/// compact keys go to the UI, never a path or a title the user typed.
public enum ShellGameProduct {
    private static func hex(_ digest: SHA256.Digest) -> String {
        digest.prefix(16).map { String(format: "%02x", $0) }.joined()
    }

    /// Match the executable named by the primary play task.
    private static func manifestID(_ url: URL, rule: LibraryRules.Reporting.Store.Manifest) -> String? {
        var dir = url.deletingLastPathComponent()
        for _ in 0..<4 {
            guard dir.pathComponents.count > 2 else { break }
            if let entries = try? FileManager.default.contentsOfDirectory(atPath: dir.path) {
                for name in entries.filter({ $0.hasPrefix(rule.prefix) && $0.hasSuffix(rule.suffix) }).prefix(8) {
                    let id = String(name.dropFirst(rule.prefix.count).dropLast(rule.suffix.count))
                    let path = dir.appendingPathComponent(name).path
                    var st = stat()
                    guard UInt32(id).map({ $0 > 0 && String($0) == id }) == true,
                          lstat(path, &st) == 0, st.st_mode & S_IFMT == S_IFREG, st.st_size <= 262144,
                          let bytes = try? Data(contentsOf: URL(fileURLWithPath: path)),
                          let info = try? JSONSerialization.jsonObject(with: bytes) as? [String: Any],
                          let game = info[rule.id], String(describing: game) == id,
                          let tasks = info[rule.tasks] as? [[String: Any]] else { continue }
                    for task in tasks where task[rule.primary] as? Bool == true {
                        guard let path = task[rule.path] as? String else { continue }
                        let target = dir.appendingPathComponent(path.replacingOccurrences(of: "\\", with: "/")).standardizedFileURL.path
                        if target.lowercased() == url.path.lowercased() { return id }
                    }
                }
            }
            dir.deleteLastPathComponent()
        }
        return nil
    }

    /// Use the Wine install records only when a single game directory
    /// contains the running EXE. A launcher folder is not a game identifier.
    public static func registeredProduct(registry: String, executable: String) -> [String:String]? {
        for entry in LibraryRules.bundled?.reporting.stores ?? [] {
            if let rule = entry.registry, let id = registryID(registry, executable: executable, rule: rule) {
                return ["store":entry.store, "game_id":id]
            }
        }
        return nil
    }

    private static func registryID(_ registry: String, executable: String, rule: LibraryRules.Reporting.Store.Registry) -> String? {
        let field = "\"\(rule.folder)\"=\""
        let target = executable.replacingOccurrences(of: "\\", with: "/").lowercased()
        guard !target.contains("/../"), target.hasSuffix(".exe") else { return nil }
        var candidate: String?
        var found = Set<String>()
        for line in registry.split(separator: "\n") {
            if line.first == "[" {
                candidate = nil
                guard line.localizedCaseInsensitiveContains(rule.marker), let end = line.firstIndex(of: "]") else { continue }
                let key = line[..<end].dropFirst().lowercased().replacingOccurrences(of: "\\\\", with: "/")
                for root in rule.roots where key.hasPrefix(root) {
                    let id = String(key.dropFirst(root.count))
                    if let number = UInt32(id), number > 0 && String(number) == id { candidate = id }
                }
            } else if let candidate, line.lowercased().hasPrefix(field) {
                let raw = line.dropFirst(field.count).split(separator: "\"").first ?? ""
                let dir = raw.lowercased().replacingOccurrences(of: "\\\\", with: "/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                if dir.count > 3 && target.hasPrefix(dir + "/") { found.insert(candidate) }
            }
        }
        return found.count == 1 ? found.first : nil
    }

    /// PE files can be hundreds of MB with the version block near the end.
    /// Read the section table and a bounded resource range, once per PID.
    public static func identify(_ url: URL) -> [String: String]? {
        guard url.pathExtension.lowercased() == "exe" else { return nil }
        let fd = open(url.path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        defer { close(fd) }
        var st = stat()
        guard fstat(fd, &st) == 0, st.st_mode & S_IFMT == S_IFREG, st.st_size >= 128 else { return nil }
        func readAt(_ position: Int, _ count: Int) -> Data? {
            guard position >= 0, count > 0, position + count <= st.st_size else { return nil }
            var data = Data(count: count)
            let n = data.withUnsafeMutableBytes { pread(fd, $0.baseAddress, count, off_t(position)) }
            return n == count ? data : nil
        }
        guard let header = readAt(0, 64), header.starts(with: [77,90]) else { return nil }
        let pe = header.withUnsafeBytes { Int(UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: 60, as: UInt32.self))) }
        guard let coff = readAt(pe,24), coff.starts(with:[80,69,0,0]) else { return nil }
        for entry in LibraryRules.bundled?.reporting.stores ?? [] {
            if let rule = entry.manifest, let id = manifestID(url, rule: rule) {
                return ["store":entry.store, "game_id":id]
            }
        }
        let count = Int(coff[6]) + Int(coff[7]) * 256
        let table = pe + 24 + Int(coff[20]) + Int(coff[21]) * 256
        guard (1...96).contains(count), let sections = readAt(table, 40 * count) else { return nil }
        for i in 0..<count where sections[(i * 40)...].starts(with: ".rsrc\0".utf8) {
            func word(_ offset: Int) -> Int {
                sections.withUnsafeBytes { Int(UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: i*40+offset, as: UInt32.self))) }
            }
            let size = word(16)
            guard size <= 4 * 1024 * 1024, let resource = readAt(word(20), size) else { break }
            func value(_ key: String) -> String? {
                ShellHTTPBridge.extractUTF16VersionValue(in: resource, key: key)?.lowercased()
            }
            guard let company = value("CompanyName"), !company.isEmpty,
                  let product = value("ProductName"), !product.isEmpty,
                  let original = value("OriginalFilename"), original.hasSuffix(".exe"),
                  !original.contains("/"), !original.contains("\\") else { break }
            let names = ["product-v1",company,product,original].joined(separator: "\0")
            var result = ["store":"product", "game_id":hex(SHA256.hash(data: Data(names.utf8)))]
            for key in ["ProductVersion", "FileVersion"] {
                if let version = value(key)?.split(separator:" ").first.map(String.init),
                   version.range(of: #"^[0-9]{1,8}(\.[0-9]{1,8}){1,3}$"#, options:.regularExpression) != nil {
                    result["version"] = version
                    break
                }
            }
            return result
        }
        // A file without metadata matches only the exact reviewed binary.
        guard st.st_size <= 64 * 1024 * 1024 else { return nil }
        var hash = SHA256()
        for position in stride(from: 0, to: Int(st.st_size), by: 1024*1024) {
            guard let bytes = readAt(position, min(1024*1024, Int(st.st_size)-position)) else { return nil }
            hash.update(data: bytes)
        }
        return ["store":"binary", "game_id":hex(hash.finalize())]
    }
}

extension ShellHTTPBridge {
    func observedProduct(_ proc: WineProcessSnapshotEntry, exe: String, dir: URL, prefix: String) -> [String:String]? {
        let command = proc.argv.joined(separator: " ").replacingOccurrences(of: "\\", with: "/")
        // Wine may supply a Windows absolute path, a Unix path, or just
        // the executable in its working directory. Match the process name
        // before inspecting any file. Never follow a later EXE argument.
        let pattern = #"(?i)(?:^|[\s"])(?:[a-z]:/|/)[^"]+?\.exe(?=["\s]|$)"#
        let path: String
        if let win = command.range(of: #"(?i)[a-z]:/[^"]+?\.exe(?=["\s]|$)"#, options:.regularExpression) {
            path = String(command[win])
        } else if let range = command.range(of: pattern) {
            let raw = String(command[range]).trimmingCharacters(in: CharacterSet(charactersIn: "\" "))
            path = raw
        } else if let cwd = proc.cwd ?? Self.readProcessCwd(pid: proc.pid) {
            path = URL(fileURLWithPath: cwd).appendingPathComponent(exe).path
        } else { return nil }
        guard (path as NSString).lastPathComponent.lowercased() == exe,
              let local = resolveWindowsOrGuestPathToHostPath(rawPath: path, instanceURL: dir, prefixPath: prefix) else { return nil }
        let product = ShellGameProduct.identify(URL(fileURLWithPath: local))
        guard let stores = LibraryRules.bundled?.reporting.stores else { return product }
        if stores.contains(where: { $0.manifest != nil && product?["store"] == $0.store }) { return product }
        let registry = URL(fileURLWithPath: prefix).appendingPathComponent("system.reg")
        var info = stat()
        if lstat(registry.path, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_size < 16 * 1024 * 1024,
           let bytes = try? Data(contentsOf: registry, options: .mappedIfSafe),
           stores.compactMap(\.registry).contains(where: { bytes.range(of: Data($0.marker.utf8)) != nil }),
           let text = String(data: bytes, encoding: .utf8),
           let registered = ShellGameProduct.registeredProduct(registry: text, executable: path) {
            return registered
        }
        return product
    }
}
