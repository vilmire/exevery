import Foundation
import CryptoKit
import Darwin

public struct ExternalDriveRecord: Codable, Equatable, Sendable {
    public var id: String
    public var name: String
    public var hostPath: String
    public var driveLetter: String
    public var autoMount: Bool

    public init(id: String, name: String, hostPath: String, driveLetter: String, autoMount: Bool = true) {
        self.id = id
        self.name = name
        self.hostPath = hostPath
        self.driveLetter = driveLetter
        self.autoMount = autoMount
    }

    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        id = try fields.decode(String.self, forKey: .id)
        name = try fields.decode(String.self, forKey: .name)
        hostPath = try fields.decode(String.self, forKey: .hostPath)
        driveLetter = try fields.decode(String.self, forKey: .driveLetter)
        autoMount = try fields.decodeIfPresent(Bool.self, forKey: .autoMount) ?? true
    }
}

public enum VolumePolicy {
    public enum Issue: Error { case ambiguous, noLetter, letterUnavailable, unavailable }

    public static func excluded(_ name: String) -> Bool {
        let low = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if low.isEmpty || low.hasPrefix(".") || low.hasPrefix("com.apple.") || low.contains("time machine") {
            return true
        }
        let fixed: Set<String> = [
            "macintosh hd", "macintosh hd - data", "macintosh hd - 데이터",
            "preboot", "recovery", "vm", "update", "xarts", "iscpreboot",
            "hardware", "home", "net", "timemachine", "mobilebackups"
        ]
        if fixed.contains(low) { return true }
        for image in ["exevery", "exevery community", "exevery storage"] {
            if low == image { return true }
            guard low.hasPrefix(image + " ") else { continue }
            let suffix = low.dropFirst(image.count + 1).utf8
            if let first = suffix.first, (48...57).contains(first),
               suffix.allSatisfy({ $0 == 46 || (48...57).contains($0) }) { return true }
        }
        return false
    }

    /// Whether a folder is on another disk than the one that holds it. One that is not was
    /// left behind where a disk was once mounted, or links into the system disk.
    public static func isMounted(_ path: String, in root: String) -> Bool {
        var folder = stat(), item = stat()
        guard stat(root, &folder) == 0, stat(path, &item) == 0 else { return false }
        return folder.st_dev != item.st_dev
    }

    private static func key(_ path: String) -> String {
        URL(fileURLWithPath: path, isDirectory: true).standardizedFileURL.path.precomposedStringWithCanonicalMapping
    }

    // Drive labels are editable. Two folders can have the same label even on one volume.
    static func identifier(_ path: String) -> String {
        "ext-" + SHA256.hash(data: Data(key(path).utf8)).map { String(format: "%02x", $0) }.joined()
    }

    private static let pool = (UInt8(ascii: "E")...UInt8(ascii: "Y")).map { String(UnicodeScalar($0)) }

    public static func letter(_ value: String) -> String? {
        let clean = value.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: ":")).uppercased()
        return pool.contains(clean) ? clean : nil
    }

    // A disconnected volume keeps its letter until the last free letter is taken.
    // Retain its preferences if another volume needs that letter.
    @discardableResult
    public static func pin(_ records: inout [ExternalDriveRecord],
                           detected: [(name: String, hostPath: String)], root: URL) -> Bool {
        let original = records
        var used = Set<String>()
        var unassigned = [Int]()
        for i in records.indices {
            if let l = letter(records[i].driveLetter), used.insert(l).inserted { continue }
            unassigned.append(i)
        }
        for i in unassigned {
            if let free = pool.first(where: { !used.contains($0) }) {
                records[i].driveLetter = free + ":"
                used.insert(free)
            } else {
                records[i].driveLetter = ""
            }
        }
        for item in detected {
            let path = key(item.hostPath)
            let index = records.firstIndex { key($0.hostPath) == path }
            if let index, !records[index].driveLetter.isEmpty { continue }
            let assignment: String
            if let free = pool.first(where: { !used.contains($0) }) {
                assignment = free + ":"
                used.insert(free)
            } else if let offline = records.firstIndex(where: {
                !$0.driveLetter.isEmpty && (key($0.hostPath) as NSString).deletingLastPathComponent == root.standardizedFileURL.path
                    && access($0.hostPath, F_OK) != 0 && errno == ENOENT
            }) {
                assignment = records[offline].driveLetter
                records[offline].driveLetter = ""
            } else {
                continue
            }
            if let index {
                records[index].driveLetter = assignment
            } else {
                records.append(ExternalDriveRecord(id: identifier(path), name: item.name, hostPath: path, driveLetter: assignment))
            }
        }
        return records != original
    }

    public static func connect(_ records: inout [ExternalDriveRecord], path: String, name: String?, requested: String?) throws -> ExternalDriveRecord {
        let path = key(path)
        let matches = records.indices.filter { key(records[$0].hostPath) == path }
        guard matches.count <= 1 else { throw Issue.ambiguous }
        let used = Set(records.indices.filter { $0 != matches.first }.compactMap { letter(records[$0].driveLetter) })
        let previous = matches.first.flatMap { letter(records[$0].driveLetter) }
        let chosen: String
        if let requested {
            // A reviewed letter must not silently turn into a different one.
            guard let exact = letter(requested), !used.contains(exact), previous == nil || previous == exact
            else { throw Issue.letterUnavailable }
            chosen = exact
        } else {
            guard let available = previous.flatMap({ used.contains($0) ? nil : $0 }) ?? pool.first(where: { !used.contains($0) })
            else { throw Issue.noLetter }
            chosen = available
        }
        if let index = matches.first {
            records[index].driveLetter = chosen + ":"
            records[index].autoMount = true
            if let name { records[index].name = name }
            return records[index]
        }
        let record = ExternalDriveRecord(id: identifier(path), name: name ?? (path as NSString).lastPathComponent,
                                         hostPath: path, driveLetter: chosen + ":")
        records.append(record)
        return record
    }

    public static func disconnect(_ records: inout [ExternalDriveRecord], id: String?, path: String?, drive: String?, root: URL) throws -> ExternalDriveRecord {
        let matches = records.indices.filter { i in
            let item = records[i]
            if let path, key(item.hostPath) != key(path) { return false }
            if let id, item.id.lowercased() != id.lowercased() && item.name.lowercased() != id.lowercased() { return false }
            if let drive, letter(drive) == nil || letter(item.driveLetter) != letter(drive) { return false }
            return path != nil || id != nil || drive != nil
        }
        guard matches.count == 1, let i = matches.first else { throw Issue.ambiguous }
        let record = records[i]
        if (key(record.hostPath) as NSString).deletingLastPathComponent == root.standardizedFileURL.path {
            records[i].autoMount = false
        } else {
            records.remove(at: i)
        }
        return record
    }

    /// Serialize read-modify-write with the core, including automatic discovery.
    public static func update<T>(at url: URL, fallback: URL? = nil, edit: (inout [ExternalDriveRecord]) throws -> T) throws -> T {
        let folder = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let fd = open(folder.appendingPathComponent(".external-drives.lock").path,
                      O_WRONLY | O_CREAT | O_EXLOCK | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw Issue.unavailable }
        defer { close(fd) }
        let data: Data
        do {
            data = try Data(contentsOf: url)
        } catch CocoaError.fileReadNoSuchFile {
            if let fallback, FileManager.default.fileExists(atPath: fallback.path) {
                data = try Data(contentsOf: fallback)
            } else {
                data = Data("[]".utf8)
            }
        }
        let original = try JSONDecoder().decode([ExternalDriveRecord].self, from: data)
        var records = original
        let result = try edit(&records)
        if records != original {
            guard Set(original.map { key($0.hostPath) }).count == original.count else { throw Issue.ambiguous }
            let encoder = JSONEncoder()
            let previous = try JSONSerialization.jsonObject(with: data) as? [[String: Any]]
            let next = try JSONSerialization.jsonObject(with: encoder.encode(records)) as? [[String: Any]]
            guard let previous, var rows = next else { throw Issue.unavailable }
            // Preserve fields introduced by a newer version of the app.
            for i in records.indices {
                if let index = original.firstIndex(where: { $0.hostPath == records[i].hostPath }) {
                    rows[i].merge(previous[index]) { current, _ in current }
                }
            }
            let saved = try JSONSerialization.data(withJSONObject: rows, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
            try saved.write(to: url, options: .atomic)
        }
        return result
    }
}
