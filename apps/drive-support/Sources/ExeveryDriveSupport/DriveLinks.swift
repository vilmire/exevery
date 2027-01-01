import Foundation
import Darwin

/// Wine and the shell share a prefix. Automatic mounts never take over
/// another mapping, even if its destination is temporarily disconnected.
public struct DriveLinks {
    private let devices: URL
    private let volumes: URL?
    private let prefix: URL

    private static func directory(_ url: URL) -> Bool {
        let fm = FileManager.default
        try? fm.createDirectory(at: url, withIntermediateDirectories: true)
        return (try? fm.attributesOfItem(atPath: url.path)[.type]) as? FileAttributeType == .typeDirectory
    }

    public init?(_ prefix: URL) {
        self.prefix = prefix
        devices = prefix.appendingPathComponent("dosdevices", isDirectory: true)
        let drive = prefix.appendingPathComponent("drive_c", isDirectory: true)
        guard Self.directory(devices), Self.directory(drive) else { return nil }
        let folder = drive.appendingPathComponent("Volumes", isDirectory: true)
        volumes = Self.directory(folder) ? folder : nil
    }

    private static func target(_ url: URL) -> String? {
        try? FileManager.default.destinationOfSymbolicLink(atPath: url.path)
    }

    private static func put(_ url: URL, _ target: String, reserved: Bool = false) -> Bool {
        let old = self.target(url)
        if old == target { return true }
        if old != nil {
            guard reserved, unlink(url.path) == 0 else { return false }
        }
        // symlink fails without overwriting an existing regular file or directory.
        if symlink(target, url.path) == 0 || self.target(url) == target { return true }
        if let old { _ = symlink(old, url.path) }
        return false
    }

    public func base() -> Bool {
        let c = devices.appendingPathComponent("c:")
        let valid = Self.target(c) == prefix.appendingPathComponent("drive_c").path
        return (valid || Self.put(c, "../drive_c", reserved: true))
            && Self.put(devices.appendingPathComponent("z:"), "/", reserved: true)
    }

    public func portable(_ target: String) -> Bool {
        guard Self.put(devices.appendingPathComponent("d:"), target, reserved: true) else { return false }
        for name in ["d::", "D::", "D:"] {
            let url = devices.appendingPathComponent(name)
            if let old = Self.target(url), name != "D:" || old != target { _ = unlink(url.path) }
        }
        return true
    }

    private func bridge(_ name: String) -> URL? {
        guard !name.isEmpty, name != ".", name != "..", !name.contains("/"), !name.utf8.contains(0) else { return nil }
        return volumes?.appendingPathComponent(name)
    }

    private func device(_ letter: String) -> URL? {
        guard letter.utf8.count == 1, ("e"..."y").contains(letter) else { return nil }
        return devices.appendingPathComponent(letter + ":")
    }

    private func released(_ url: URL, records: [ExternalDriveRecord]) -> Bool {
        guard let old = Self.target(url),
              let owner = records.first(where: { $0.driveLetter.isEmpty && $0.autoMount && $0.hostPath == old }),
              let alias = bridge(owner.name), Self.target(alias) == old else { return false }
        return access(old, F_OK) != 0 && errno == ENOENT
    }

    public func mount(letter: String, name: String, path: String, records: [ExternalDriveRecord]) -> Bool {
        guard let url = device(letter), path.hasPrefix("/"), !path.utf8.contains(0) else { return false }
        // Reuse an offline letter only when the table and the volume alias agree on its owner.
        guard Self.put(url, path) || (released(url, records: records) && Self.put(url, path, reserved: true)) else { return false }
        if let url = bridge(name) { _ = Self.put(url, path) }
        return true
    }

    public func disconnect(letter: String, name: String, path: String) -> Bool {
        guard let url = device(letter) else { return false }
        if let alias = bridge(name), Self.target(alias) == path { _ = unlink(alias.path) }
        return Self.target(url) == path && unlink(url.path) == 0
    }

    /// A letter can appear as a value name in unrelated registry sections.
    public func updateRegistry(_ types: [(String, String)], removing: [String] = []) {
        let url = prefix.appendingPathComponent("system.reg")
        guard (try? FileManager.default.destinationOfSymbolicLink(atPath: url.path)) == nil else { return }
        let original: String
        do {
            original = try String(contentsOf: url, encoding: .utf8)
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            original = "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n"
        } catch { return }
        let header = "[Software\\\\Wine\\\\Drives]"
        let bytes = Data(original.utf8)
        let newline = bytes.range(of: Data([13, 10])) == nil ? "\n" : "\r\n"
        // A launch with the same drives only needs to read the first Drives section.
        // Leave all edits to the full parser, including duplicate and noncanonical values.
        if removing.isEmpty, !original.hasPrefix(header),
           let match = bytes.range(of: Data((newline + header).utf8)) {
            let end = bytes.range(of: Data((newline + "[").utf8), in: match.upperBound..<bytes.endIndex)?.lowerBound ?? bytes.endIndex
            let start = match.lowerBound + newline.utf8.count
            let section = String(decoding: bytes[start..<end], as: UTF8.self).components(separatedBy: newline)
            if section.first?.hasPrefix(header) == true, types.allSatisfy({ letter, kind in
                let key = "\"\(letter):\"="
                let row = section.dropFirst().first { $0.trimmingCharacters(in: .whitespaces).lowercased().hasPrefix(key) }
                return row == key + "\"\(kind)\""
            }) { return }
        }
        var rows = original.components(separatedBy: newline)
        if !rows.contains(where: { $0.hasPrefix(header) }) {
            guard !types.isEmpty else { return }
            rows.append(header + " 1700000000")
            rows.append("")
        }
        guard let index = rows.firstIndex(where: { $0.hasPrefix(header) }) else { return }
        let start = index + 1
        let end = rows[start...].firstIndex(where: { $0.hasPrefix("[") }) ?? rows.count
        var section = Array(rows[start..<end])
        for letter in removing {
            section.removeAll { $0.trimmingCharacters(in: .whitespaces).lowercased().hasPrefix("\"\(letter):\"=") }
        }
        for (letter, kind) in types {
            let key = "\"\(letter):\"="
            let desired = key + "\"\(kind)\""
            if let i = section.firstIndex(where: { $0.trimmingCharacters(in: .whitespaces).lowercased().hasPrefix(key) }) {
                if letter != "d" || kind != "cdrom" { section[i] = desired }
            } else {
                section.insert(desired, at: 0)
            }
        }
        rows.replaceSubrange(start..<end, with: section)
        let updated = rows.joined(separator: newline)
        if updated != original { try? updated.write(to: url, atomically: true, encoding: .utf8) }
    }
}
