import AppKit
import Foundation

/// Generated from trusted, bundled Luau only. An imported script cannot add
/// global URL handlers or certificate trust targets.
struct LauncherSettings: Decodable {
    struct Certificate: Decodable {
        let hostname: String
        let port: UInt16
    }
    let id, name: String
    let profile: Bool
    let schemes: [String]
    let certificate: Certificate?
    let recommended: Bool?

    static let all: [Self] = {
        let bytes = Data(PackageResources.launcherSettings_json)
        return (try? JSONDecoder().decode([Self].self, from:bytes)) ?? []
    }()
}

/// Only bundled policy can opt a launcher out of discovery. Direct links to
/// a reviewed revision remain usable, including for local testing.
public enum ShellLauncherCatalog {
    public static func isRecommended(_ id: String) -> Bool {
        LauncherSettings.all.first(where: { $0.id == id })?.recommended != false
    }
}

/// Launcher links: URIs like `battlenet://…` with which a game launcher's web
/// pages, such as a browser sign-in, return to the launcher. The launcher that
/// registered the scheme lives in a Wine prefix, where macOS cannot open it, so
/// Exevery takes the link and hands it over.
public enum ShellLauncherLinks {
    public struct Scheme: Equatable, Sendable {
        public let scheme: String
        public let launcher: String
    }

    public static let bundledIDs = LauncherSettings.all.map(\.id)
    public static let profileIDs = LauncherSettings.all.filter(\.profile).map(\.id)

    public static let schemes: [Scheme] = LauncherSettings.all.flatMap { entry in
        entry.schemes.map { Scheme(scheme:$0,launcher:entry.name) }
    }

    public static func scheme(of uri: String) -> String? {
        guard let colon = uri.firstIndex(of: ":") else { return nil }
        let scheme = uri[..<colon].lowercased()
        return schemes.contains { $0.scheme == scheme } ? scheme : nil
    }

    public static func launcher(for scheme: String) -> String? {
        schemes.first { $0.scheme == scheme }?.launcher
    }
}

/// Which app macOS opens a URL scheme with, and changing that.
public protocol ShellURLHandlerRegistry: AnyObject, Sendable {
    func currentHandler(forScheme scheme: String) -> URL?
    func makeDefault(appURL: URL, forScheme scheme: String) -> Bool
}

public final class NSWorkspaceURLHandlerRegistry: ShellURLHandlerRegistry {
    public init() {}

    public func currentHandler(forScheme scheme: String) -> URL? {
        guard let probe = URL(string: "\(scheme)://") else { return nil }
        return NSWorkspace.shared.urlForApplication(toOpen: probe)
    }

    public func makeDefault(appURL: URL, forScheme scheme: String) -> Bool {
        let done = DispatchSemaphore(value: 0)
        let succeeded = LockedBoolean(false)
        NSWorkspace.shared.setDefaultApplication(at: appURL, toOpenURLsWithScheme: scheme) { error in
            succeeded.set(error == nil)
            done.signal()
        }
        // Launch Services may ask the user to confirm; give them time.
        _ = done.wait(timeout: .now() + 60)
        return succeeded.get()
    }
}
