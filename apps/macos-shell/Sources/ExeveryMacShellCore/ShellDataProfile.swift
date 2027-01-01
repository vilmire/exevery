import CryptoKit
import Foundation

/// Where the app keeps its data, and whether `EXEVERY_DATA_DIR` chose it. A chosen
/// folder gets its own WebKit storage and preferences; the default one uses
/// `WKWebsiteDataStore.default()` and the standard preferences.
public struct ShellDataProfile: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case productionDefault
        case explicitDataDirectory(canonicalPath: String)
    }

    public let kind: Kind
    public let dataDirectoryURL: URL

    public var isExplicitDataDirectoryOverride: Bool {
        if case .explicitDataDirectory = kind { return true }
        return false
    }

    /// Stable identifier for `WKWebsiteDataStore(forIdentifier:)` for this profile.
    /// Identical canonical paths map to the same store across process launches.
    public var webKitDataStoreIdentifier: UUID {
        switch kind {
        case .productionDefault:
            return Self.productionDefaultWebKitIdentifier
        case .explicitDataDirectory(let canonicalPath):
            return Self.deterministicWebKitIdentifier(forCanonicalDataPath: canonicalPath)
        }
    }

    public static func resolve(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        packageDirectory: URL = ShellRuntimePaths.packageDirectory(),
        applicationSupportDirectory: URL? = nil
    ) -> ShellDataProfile {
        let resolved = ShellRuntimePaths.resolveExeveryDataDirectory(
            environment: environment,
            packageDirectory: packageDirectory,
            applicationSupportDirectory: applicationSupportDirectory
        )
        if resolved.isExplicitEnvironmentOverride {
            let canonical = canonicalDataDirectoryPath(resolved.url)
            return ShellDataProfile(
                kind: .explicitDataDirectory(canonicalPath: canonical),
                dataDirectoryURL: URL(fileURLWithPath: canonical, isDirectory: true)
            )
        }
        return ShellDataProfile(
            kind: .productionDefault,
            dataDirectoryURL: resolved.url
        )
    }

    public func preferences() -> ShellPreferenceStore {
        ShellPreferenceStore.forProfile(self)
    }

    public func resolveShellPreferenceString(forKey key: String, preferences: ShellPreferenceStore? = nil) -> String? {
        let store = preferences ?? self.preferences()
        if isExplicitDataDirectoryOverride {
            let value = store.string(forKey: key)
            if let value, !value.isEmpty {
                return value
            }
            return nil
        }
        if let value = store.string(forKey: key), !value.isEmpty {
            return value
        }
        return ShellRuntimePaths.resolveMigratedUserDefaultString(forKey: key)
    }

    public static func canonicalDataDirectoryPath(_ url: URL) -> String {
        url.standardizedFileURL.resolvingSymlinksInPath().path
    }

    private static let productionDefaultWebKitIdentifier = UUID(uuidString: "00000000-0000-4000-8000-000000000001")!

    private static func deterministicWebKitIdentifier(forCanonicalDataPath path: String) -> UUID {
        let digest = SHA256.hash(data: Data(path.utf8))
        var bytes = Array(digest.prefix(16))
        bytes[6] = (bytes[6] & 0x0F) | 0x40
        bytes[8] = (bytes[8] & 0x3F) | 0x80
        return UUID(uuid: (
            bytes[0], bytes[1], bytes[2], bytes[3],
            bytes[4], bytes[5], bytes[6], bytes[7],
            bytes[8], bytes[9], bytes[10], bytes[11],
            bytes[12], bytes[13], bytes[14], bytes[15]
        ))
    }
}

#if canImport(WebKit)
import WebKit

public enum ShellWebKitDataStoreResolution: Equatable, Sendable {
    case useDefault
    case usePersistentIdentifier(UUID)
    case unsupportedExplicitIsolation(message: String)

    @MainActor
    public func makeWebsiteDataStore() -> Result<WKWebsiteDataStore, ShellWebKitDataStoreError> {
        switch self {
        case .useDefault:
            return .success(WKWebsiteDataStore.default())
        case .usePersistentIdentifier(let identifier):
            if #available(macOS 14.0, *) {
                return .success(WKWebsiteDataStore(forIdentifier: identifier))
            }
            return .failure(ShellWebKitDataStoreError(
                reason: .persistentStoreUnavailable,
                userMessage: "Isolated WebKit profiles for EXEVERY_DATA_DIR require macOS 14.0 or newer. Remove EXEVERY_DATA_DIR or upgrade macOS."
            ))
        case .unsupportedExplicitIsolation(let message):
            return .failure(ShellWebKitDataStoreError(
                reason: .persistentStoreUnavailable,
                userMessage: message
            ))
        }
    }
}

public struct ShellWebKitDataStoreError: Error, Equatable, Sendable {
    public enum Reason: Equatable, Sendable {
        case persistentStoreUnavailable
    }

    public let reason: Reason
    public let userMessage: String
}

public enum ShellWebKitDataStorePolicy {
    public static func resolution(for profile: ShellDataProfile) -> ShellWebKitDataStoreResolution {
        switch profile.kind {
        case .productionDefault:
            return .useDefault
        case .explicitDataDirectory:
            if #available(macOS 14.0, *) {
                return .usePersistentIdentifier(profile.webKitDataStoreIdentifier)
            }
            return .unsupportedExplicitIsolation(
                message: "EXEVERY_DATA_DIR requires macOS 14.0+ for an isolated WebKit profile. Remove EXEVERY_DATA_DIR or upgrade macOS."
            )
        }
    }
}
#endif
