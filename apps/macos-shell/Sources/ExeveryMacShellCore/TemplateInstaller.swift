import CryptoKit
import Darwin
import Foundation

/// One selected installer, with no inferred siblings. Keep the measured file
/// alive until onboarding has copied it into the new instance.
final class TemplateInstaller {
    let url: URL
    let digest: String
    private let directory: URL

    static func isDigest(_ value: String) -> Bool {
        value.utf8.count == 64 && value.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    // Lookup only reads the chosen file. Installation always checks the
    // bytes a second time while making the private copy it will actually use.
    static func checksum(path: String) throws -> String {
        let (input, size) = try openInput(path)
        defer { try? input.close() }
        return try measure(input, size: size)
    }

    private static func openInput(_ path: String) throws -> (FileHandle, Int64) {
        let ext = URL(fileURLWithPath: path).pathExtension.lowercased()
        guard path.hasPrefix("/"), !path.utf8.contains(0), ext == "exe" || ext == "msi" else {
            throw CocoaError(.fileReadInvalidFileName)
        }
        let fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { throw CocoaError(.fileReadNoPermission) }
        var info = stat()
        guard fstat(fd, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG, info.st_size > 0 else {
            close(fd)
            throw CocoaError(.fileReadCorruptFile)
        }
        return (FileHandle(fileDescriptor: fd, closeOnDealloc: true), info.st_size)
    }

    private static func measure(_ input: FileHandle, size: Int64, copyTo output: FileHandle? = nil) throws -> String {
        var hash = SHA256()
        var remaining = size
        while remaining > 0 {
            guard let chunk = try input.read(upToCount: Int(min(remaining, 1_048_576))), !chunk.isEmpty else {
                throw CocoaError(.fileReadCorruptFile)
            }
            try output?.write(contentsOf: chunk)
            hash.update(data: chunk)
            remaining -= Int64(chunk.count)
        }
        guard (try input.read(upToCount: 1))?.isEmpty != false else { throw CocoaError(.fileReadCorruptFile) }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    init(path: String) throws {
        let ext = URL(fileURLWithPath: path).pathExtension.lowercased()
        let (input, size) = try Self.openInput(path)
        defer { try? input.close() }
        let fm = FileManager.default
        // Only the temporary copy has a known size before extraction.
        let capacity = try? fm.temporaryDirectory.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        if let available = capacity?.volumeAvailableCapacityForImportantUsage, available < size {
            throw CocoaError(.fileWriteOutOfSpace)
        }
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try fm.createDirectory(at: root, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        do {
            let copy = root.appendingPathComponent("installer." + ext)
            guard fm.createFile(atPath: copy.path, contents: nil, attributes: [.posixPermissions: 0o600]) else {
                throw CocoaError(.fileWriteUnknown)
            }
            let output = try FileHandle(forWritingTo: copy)
            defer { try? output.close() }
            digest = try Self.measure(input, size: size, copyTo: output)
            try output.synchronize()
            url = copy
            directory = root
        } catch {
            try? fm.removeItem(at: root)
            throw error
        }
    }

    deinit { try? FileManager.default.removeItem(at: directory) }
}
