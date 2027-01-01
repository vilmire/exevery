import Darwin
import Foundation

/// Wine stores a Windows link in the reparse data of a sibling named "name?".
/// Resolve only paths inside the same C: drive, never through a host symlink.
enum WineLinkedPath {
    static func resolve(_ relative: String, drive: URL) -> String? {
        var parts = relative.components(separatedBy: "/")
        var current = drive
        var links = 0
        var index = 0
        while index < parts.count {
            let part = parts[index]
            guard !part.isEmpty, part != ".", part != "..", !part.contains(":"),
                  !part.contains("\0"), !part.contains("\\") else { return nil }
            let next = current.appendingPathComponent(part)
            var info = stat()
            if lstat(next.path, &info) == 0 {
                guard info.st_mode & S_IFMT != S_IFLNK else { return nil }
                current = next
                index += 1
                continue
            }
            guard errno == ENOENT, links < 8,
                  let link = target(at: next.path + "?") else { return nil }
            var path = link.rooted ? [] : Array(parts.prefix(index))
            for step in link.name.components(separatedBy: "\\") {
                switch step {
                case "", ".": continue
                case "..": guard path.popLast() != nil else { return nil }
                default:
                    guard !step.contains("/"), !step.contains(":") else { return nil }
                    path.append(step)
                }
            }
            parts = path + parts.dropFirst(index + 1)
            current = drive
            index = 0
            links += 1
        }
        return links > 0 && !parts.isEmpty ? current.path : nil
    }

    private static func target(at path: String) -> (name: String, rooted: Bool)? {
        var bytes = [UInt8](repeating: 0, count: 16 * 1024)
        let count = bytes.withUnsafeMutableBytes {
            getxattr(path, "user.WINEREPARSE", $0.baseAddress, $0.count, 0, XATTR_NOFOLLOW)
        }
        guard count >= 16 else { return nil }
        func word(_ i: Int) -> Int { Int(bytes[i]) | Int(bytes[i + 1]) << 8 }
        let tag = word(0) | word(2) << 16
        let symlink = tag == 0xa000000c
        guard symlink || tag == 0xa0000003 else { return nil }
        let start = (symlink ? 20 : 16) + word(8)
        let length = word(10)
        guard length > 0, length.isMultiple(of: 2), start + length <= count,
              let name = String(bytes: bytes[start..<(start + length)], encoding: .utf16LittleEndian),
              !name.contains("\0") else { return nil }
        if symlink && word(16) & 1 != 0 {
            return (name, name.hasPrefix("\\"))
        }
        guard name.lowercased().hasPrefix("\\??\\c:\\") else { return nil }
        return (String(name.dropFirst(7)), true)
    }
}
