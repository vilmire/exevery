import Foundation
import Darwin

/// An exclusive copy of exactly the selected file or folder, kept only while the
/// app is set up. It is made relative to open descriptors, never resolves symlinks
/// or takes in neighbouring files, and cleanup removes only what it created.
final class PrivateAssetStaging {
    struct Rejection: Error { let line: UInt; let systemError: Int32 }
    let path: String
    private let dataFD: Int32
    private let stageFD: Int32
    private let name: String
    private let owned: [String: stat]

    private static func require(_ condition: Bool, line: UInt = #line) throws {
        if !condition { throw Rejection(line: line, systemError: 0) }
    }
    private static func checkSystem<T: BinaryInteger>(_ result: T, line: UInt = #line) throws {
        if result < 0 { throw Rejection(line: line, systemError: errno) }
    }
    private static func info(_ fd: Int32) throws -> stat {
        var value = stat()
        try checkSystem(fstat(fd, &value))
        return value
    }
    private static func same(_ a: stat, _ b: stat) -> Bool {
        a.st_dev == b.st_dev && a.st_ino == b.st_ino && a.st_mode == b.st_mode
            && a.st_nlink == b.st_nlink && a.st_size == b.st_size
            && a.st_mtimespec.tv_sec == b.st_mtimespec.tv_sec
            && a.st_mtimespec.tv_nsec == b.st_mtimespec.tv_nsec
            && a.st_ctimespec.tv_sec == b.st_ctimespec.tv_sec
            && a.st_ctimespec.tv_nsec == b.st_ctimespec.tv_nsec
    }
    private static func components(_ path: String) throws -> [String] {
        try require(path.hasPrefix("/") && !path.utf8.contains(0))
        let parts = path.split(separator: "/", omittingEmptySubsequences: false).dropFirst().map(String.init)
        try require(!parts.isEmpty && parts.allSatisfy { !$0.isEmpty && $0 != "." && $0 != ".." })
        return parts
    }
    /// Walk from / with O_NOFOLLOW on every component, never canonicalize input.
    private static func openPath(_ path: String, directory: Bool, excludingAncestor: stat? = nil) throws -> Int32 {
        let parts = try components(path)
        var fd = open("/", O_RDONLY | O_DIRECTORY | O_CLOEXEC)
        try checkSystem(fd)
        do {
            for (index, part) in parts.enumerated() {
                let flags = O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC
                    | ((index < parts.count - 1 || directory) ? O_DIRECTORY : 0)
                let next = openat(fd, part, flags)
                try checkSystem(next)
                close(fd)
                fd = next
                if let excluded = excludingAncestor {
                    let current = try info(fd)
                    try require(current.st_dev != excluded.st_dev || current.st_ino != excluded.st_ino)
                }
            }
            return fd
        } catch { close(fd); throw error }
    }
    private static func names(_ fd: Int32) throws -> [String] {
        // A new open file description avoids sharing readdir offsets with callers.
        let copy = openat(fd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC)
        try checkSystem(copy)
        guard let stream = fdopendir(copy) else {
            let failure = errno
            close(copy)
            throw Rejection(line: #line, systemError: failure)
        }
        defer { closedir(stream) }
        var result: [String] = []
        errno = 0
        while let entry = readdir(stream) {
            let name = withUnsafePointer(to: &entry.pointee.d_name) {
                $0.withMemoryRebound(to: CChar.self, capacity: Int(MAXNAMLEN) + 1) { String(cString: $0) }
            }
            if name != "." && name != ".." { result.append(name) }
            errno = 0
        }
        if errno != 0 { throw Rejection(line: #line, systemError: errno) }
        return result.sorted()
    }
    private struct Snapshot {
        let metadata: stat
        let children: [String: Snapshot]
    }
    private static func capture(_ fd: Int32) throws -> Snapshot {
        let before = try info(fd)
        let kind = before.st_mode & S_IFMT
        try require(kind == S_IFDIR || (kind == S_IFREG && before.st_nlink == 1))
        var children: [String: Snapshot] = [:]
        if kind == S_IFDIR {
            for name in try names(fd) {
                let child = openat(fd, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
                try checkSystem(child)
                defer { close(child) }
                children[name] = try capture(child)
            }
            try require(try names(fd) == children.keys.sorted())
        }
        try require(same(before, try info(fd)))
        return Snapshot(metadata: before, children: children)
    }
    private static func copy(_ source: Int32, _ parent: Int32, _ name: String,
                             relative: String, expected: Snapshot, owned: inout [String: stat]) throws -> Snapshot {
        let before = try info(source)
        try require(same(before, expected.metadata))
        let kind = before.st_mode & S_IFMT
        try require(kind == S_IFDIR || (kind == S_IFREG && before.st_nlink == 1))
        var children: [String: Snapshot] = [:]
        if kind == S_IFDIR {
            try checkSystem(mkdirat(parent, name, 0o700))
            let dest = openat(parent, name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
            try checkSystem(dest)
            defer { close(dest) }
            owned[relative] = try info(dest)
            let entries = try names(source)
            try require(entries == expected.children.keys.sorted())
            for child in entries {
                let input = openat(source, child, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
                try checkSystem(input)
                defer { close(input) }
                children[child] = try copy(input, dest, child, relative: relative + "/" + child, expected: expected.children[child]!, owned: &owned)
            }
            try require(try names(source) == entries)
        } else {
            let dest = openat(parent, name, O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
            try checkSystem(dest)
            defer { close(dest) }
            owned[relative] = try info(dest)
            var buffer = [UInt8](repeating: 0, count: 64 * 1024)
            while true {
                let position = lseek(source, 0, SEEK_CUR)
                try checkSystem(position)
                try require(position <= before.st_size)
                let limit = Int(min(Int64(buffer.count), Int64(before.st_size - position) + 1))
                let count = read(source, &buffer, limit)
                try checkSystem(count)
                try require(Int64(count) <= Int64(before.st_size - position))
                if count == 0 { break }
                var offset = 0
                while offset < count {
                    let wrote = buffer.withUnsafeBytes { write(dest, $0.baseAddress!.advanced(by: offset), count - offset) }
                    try checkSystem(wrote)
                    try require(wrote > 0)
                    offset += wrote
                }
            }
            try checkSystem(fsync(dest))
            let output = try info(dest)
            try require(output.st_nlink == 1 && output.st_size == before.st_size
                && !(output.st_dev == before.st_dev && output.st_ino == before.st_ino))
            // Compare bytes from the still-open source a second time, not hashes
            // of pathnames that could have been swapped during the copy.
            try checkSystem(lseek(source, 0, SEEK_SET))
            try checkSystem(lseek(dest, 0, SEEK_SET))
            var other = buffer
            while true {
                let count = read(source, &buffer, buffer.count)
                try checkSystem(count)
                var offset = 0
                while offset < count {
                    let got = other.withUnsafeMutableBytes { read(dest, $0.baseAddress!.advanced(by: offset), count - offset) }
                    try checkSystem(got)
                    try require(got > 0)
                    offset += got
                }
                try require(buffer.prefix(count) == other.prefix(count))
                if count == 0 { break }
            }
        }
        try require(same(before, try info(source)))
        return Snapshot(metadata: before, children: children)
    }
    private static func verify(_ fd: Int32, _ snapshot: Snapshot) throws {
        try require(same(try info(fd), snapshot.metadata))
        if snapshot.metadata.st_mode & S_IFMT == S_IFDIR {
            try require(try names(fd) == snapshot.children.keys.sorted())
            for (name, child) in snapshot.children {
                let input = openat(fd, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
                try checkSystem(input)
                defer { close(input) }
                try verify(input, child)
            }
        }
    }
    init(data: String, source: String) throws {
        let parts = try Self.components(source)
        let dataParts = try Self.components(data)
        // The selection must not contain the destination being built.
        try Self.require(!(dataParts.count >= parts.count && Array(dataParts.prefix(parts.count)) == parts))
        let input = try Self.openPath(source, directory: false)
        defer { close(input) }
        // Identity containment handles case-insensitive and Unicode aliases too.
        dataFD = try Self.openPath(data, directory: true, excludingAncestor: try Self.info(input))
        name = ".private-asset-" + UUID().uuidString
        let root = data + "/" + name
        path = root + "/" + parts.last!
        var stage: Int32 = -1
        var created: [String: stat] = [:]
        do {
            try Self.require(try Self.info(dataFD).st_uid == geteuid())
            // Record the whole tree before copying anything, so a file changed before
            // its turn is refused too.
            let expected = try Self.capture(input)
            try Self.checkSystem(mkdirat(dataFD, name, 0o700))
            stage = openat(dataFD, name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
            try Self.checkSystem(stage)
            let snapshot = try Self.copy(input, stage, parts.last!, relative: parts.last!, expected: expected, owned: &created)
            let reopened = try Self.openPath(source, directory: false)
            defer { close(reopened) }
            try Self.verify(reopened, snapshot)
            let currentData = try Self.openPath(data, directory: true)
            defer { close(currentData) }
            let a = try Self.info(dataFD), b = try Self.info(currentData)
            try Self.require(a.st_dev == b.st_dev && a.st_ino == b.st_ino)
        } catch {
            if stage >= 0 { Self.cleanup(parent: dataFD, name: name, fd: stage, owned: created, relative: ""); close(stage) }
            close(dataFD)
            throw error
        }
        stageFD = stage
        owned = created
    }
    deinit {
        Self.cleanup(parent: dataFD, name: name, fd: stageFD, owned: owned, relative: "")
        close(stageFD)
        close(dataFD)
    }
    /// Fail closed on directory replacement; never follow a cleanup symlink.
    private static func cleanup(parent: Int32, name: String, fd: Int32, owned: [String: stat], relative: String) {
        var entry = stat()
        guard let directory = try? info(fd), fstatat(parent, name, &entry, AT_SYMLINK_NOFOLLOW) == 0,
              entry.st_dev == directory.st_dev, entry.st_ino == directory.st_ino,
              entry.st_uid == geteuid(), let entries = try? names(fd) else { return }
        for child in entries {
            var item = stat()
            let key = relative.isEmpty ? child : relative + "/" + child
            guard let expected = owned[key], fstatat(fd, child, &item, AT_SYMLINK_NOFOLLOW) == 0,
                  item.st_dev == expected.st_dev, item.st_ino == expected.st_ino else { return }
            if item.st_mode & S_IFMT == S_IFDIR {
                let sub = openat(fd, child, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
                guard sub >= 0 else { return }
                guard let opened = try? info(sub), opened.st_dev == expected.st_dev,
                      opened.st_ino == expected.st_ino else { close(sub); return }
                cleanup(parent: fd, name: child, fd: sub, owned: owned, relative: key)
                close(sub)
            } else { guard unlinkat(fd, child, 0) == 0 else { return } }
        }
        guard fstatat(parent, name, &entry, AT_SYMLINK_NOFOLLOW) == 0,
              entry.st_dev == directory.st_dev, entry.st_ino == directory.st_ino else { return }
        _ = unlinkat(parent, name, AT_REMOVEDIR)
    }
}
