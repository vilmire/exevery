import Foundation

/// Whether the app was opened straight from its disk image, without being
/// dragged to the Applications folder first.
public enum ShellInstallerDisk {
    /// macOS runs a downloaded app that was never moved from a hidden
    /// read-only copy; its path names that instead of the disk image.
    public static func isRunningFromInstaller(bundleURL: URL, volumeIsReadOnly: Bool) -> Bool {
        let path = bundleURL.standardizedFileURL.path
        guard path.hasSuffix(".app") else { return false }
        return path.contains("/AppTranslocation/") || (path.hasPrefix("/Volumes/") && volumeIsReadOnly)
    }

    /// Put a copy of `bundle` into `folder`, replacing an earlier version of
    /// the same app but never another app that has its name.
    public static func install(bundle: URL, into folder: URL, bundleIdentifier: String) throws -> URL {
        let fm = FileManager.default
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        let target = folder.appendingPathComponent(bundle.lastPathComponent, isDirectory: true)
        if fm.fileExists(atPath: target.path), identifier(of: target) != bundleIdentifier {
            throw CocoaError(.fileWriteFileExists)
        }
        let copy = folder.appendingPathComponent(".\(UUID().uuidString).app", isDirectory: true)
        defer { try? fm.removeItem(at: copy) }
        try fm.copyItem(at: bundle, to: copy)
        // The user has already agreed to open this download, and with the mark
        // left on, macOS would go on running it from a read-only copy.
        removeDownloadMark(copy)
        if fm.fileExists(atPath: target.path) {
            _ = try fm.replaceItemAt(target, withItemAt: copy)
        } else {
            try fm.moveItem(at: copy, to: target)
        }
        return target
    }

    /// Mounted read-only volumes that hold this app: the disk image it came on.
    public static func installerVolumes(appName: String, bundleIdentifier: String) -> [URL] {
        let keys: [URLResourceKey] = [.volumeIsReadOnlyKey]
        return (FileManager.default.mountedVolumeURLs(includingResourceValuesForKeys: keys) ?? []).filter {
            $0.path.hasPrefix("/Volumes/")
                && (try? $0.resourceValues(forKeys: Set(keys)))?.volumeIsReadOnly == true
                && identifier(of: $0.appendingPathComponent(appName)) == bundleIdentifier
        }
    }

    private static func identifier(of app: URL) -> String? {
        let plist = app.appendingPathComponent("Contents/Info.plist")
        guard let data = try? Data(contentsOf: plist),
              let info = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any]
        else { return nil }
        return info["CFBundleIdentifier"] as? String
    }

    private static func removeDownloadMark(_ app: URL) {
        let mark = "com.apple.quarantine"
        removexattr(app.path, mark, XATTR_NOFOLLOW)
        let files = FileManager.default.enumerator(at: app, includingPropertiesForKeys: nil)
        while let file = files?.nextObject() as? URL { removexattr(file.path, mark, XATTR_NOFOLLOW) }
    }
}
