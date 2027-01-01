import Foundation

/// The shell's own preferences: language and, for a chosen data folder, the window's
/// frame. The default app uses `UserDefaults.standard`; an explicit `EXEVERY_DATA_DIR`
/// keeps a plist inside that folder and writes nothing to `~/Library/Preferences`.
public final class ShellPreferenceStore: @unchecked Sendable {
    public static let nativePreferencesFileName = "shell-native-preferences.plist"
    public static let localeKey = "exevery_locale"
    public static let mainWindowFrameKey = "main_window_frame"

    private let storageURL: URL?
    private let standardDefaults: UserDefaults
    private let preload: [String: Any]
    // The window and language menu hold separate stores for the same profile.
    private static let fileLock = NSLock()

    public init(
        storageURL: URL?,
        standardDefaults: UserDefaults = .standard,
        preload: [String: Any] = [:]
    ) {
        self.storageURL = storageURL
        self.standardDefaults = standardDefaults
        self.preload = preload
    }

    private func values(at file: URL) -> [String: Any] {
        guard let data = FileManager.default.contents(atPath: file.path),
              let values = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any]
        else { return preload }
        return values
    }

    public static func forProfile(_ profile: ShellDataProfile) -> ShellPreferenceStore {
        if profile.isExplicitDataDirectoryOverride {
            let url = profile.dataDirectoryURL.appendingPathComponent(nativePreferencesFileName, isDirectory: false)
            return ShellPreferenceStore(storageURL: url)
        }
        return ShellPreferenceStore(storageURL: nil)
    }

    public func string(forKey key: String) -> String? {
        guard let storageURL else { return standardDefaults.string(forKey: key) }
        return Self.fileLock.withLock { values(at: storageURL)[key] as? String }
    }

    public func set(_ value: String?, forKey key: String) {
        guard let storageURL else {
            if let value { standardDefaults.set(value, forKey: key) }
            else { standardDefaults.removeObject(forKey: key) }
            return
        }
        Self.fileLock.withLock {
            var latest = values(at: storageURL)
            latest[key] = value
            guard let data = try? PropertyListSerialization.data(fromPropertyList: latest, format: .xml, options: 0) else { return }
            try? FileManager.default.createDirectory(at: storageURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: storageURL, options: .atomic)
        }
    }
}

public enum ShellMainWindowFramePolicy {
    /// The name AppKit keeps the window's frame under in the app's preferences; nil for an
    /// explicit data folder, which keeps its own.
    public static func systemAutosaveName(for profile: ShellDataProfile) -> String? {
        // A new name starts every install from the default size again.
        profile.isExplicitDataDirectoryOverride ? nil : "ExeveryMainWindow2"
    }
}
