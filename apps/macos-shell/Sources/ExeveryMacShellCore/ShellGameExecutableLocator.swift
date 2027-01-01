import Foundation

/// Finds a game's own executable in its install folder, for its icon.
///
/// A general rule, not a list of games: the largest `.exe` within two levels
/// of the install folder, skipping the helpers every store ships beside the
/// game (launchers, crash reporters, installers, editors, redistributables).
/// A game's main binary is almost always its largest; its launcher, which
/// usually carries a store's badge rather than the game's art, is not.
/// Deeper levels (`Game/Binaries/Win64`) count only when nothing nearer is accepted.
public enum ShellGameExecutableLocator {
    static let helperWords = [
        "launcher", "crash", "report", "unins", "setup", "install", "update", "patch",
        "redist", "vcredist", "dxsetup", "prereq", "helper", "agent", "bootstrap",
        "subprocess", "cefprocess", "easyanticheat", "battleye", "anticheat", "benchmark",
        "editor",
    ]
    /// Reading folders on an external drive is slow, so a huge game is not walked whole.
    static let maxFolders = 300

    public static func isHelper(_ fileName: String) -> Bool {
        let lower = fileName.lowercased()
        return helperWords.contains { lower.contains($0) }
    }

    public static func mainExecutable(
        inInstallDirectory dir: String,
        maxDepth: Int = 4,
        where accept: (String) -> Bool = { _ in true }
    ) -> String? {
        let fm = FileManager.default
        var isDir: ObjCBool = false
        guard fm.fileExists(atPath: dir, isDirectory: &isDir), isDir.boolValue else { return nil }
        var found: [(path: String, size: Int)] = []
        var frontier = [URL(fileURLWithPath: dir, isDirectory: true)]
        var visited = 0
        for depth in 1...max(maxDepth, 1) {
            var next: [URL] = []
            for folder in frontier where visited < maxFolders {
                visited += 1
                guard let items = try? fm.contentsOfDirectory(
                    at: folder,
                    includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey],
                    options: [.skipsHiddenFiles]
                ) else { continue }
                for item in items {
                    let name = item.lastPathComponent
                    guard !isHelper(name) else { continue }
                    let values = try? item.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey])
                    if values?.isDirectory == true {
                        next.append(item)
                    } else if name.lowercased().hasSuffix(".exe") {
                        found.append((item.path, values?.fileSize ?? 0))
                    }
                }
            }
            frontier = next
            guard depth >= min(2, maxDepth) else { continue }
            if let best = found.sorted(by: { $0.size > $1.size }).first(where: { accept($0.path) }) { return best.path }
            found.removeAll()
        }
        return nil
    }
}
