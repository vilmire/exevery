import Foundation

/// Compiled from the bundled library rules. Shared recipes cannot add file
/// readers or public store identities.
public struct LibraryRules: Decodable, Sendable {
    struct Identity: Decodable, Sendable {
        let store: String
        let registration, uri, prefix: String?
        let fold, dash, lowercaseKey: Bool?
    }
    struct Web: Decodable, Sendable {
        let channels, root, responses, cache, endpoint, list, separator, images, url: String
        let id: [String]
        let fields: [String:String]
    }
    struct Catalog: Decodable, Sendable {
        let legacyFile, root, channel, cache, host: String
        let fields: [String:String]
    }
    struct Folders: Decodable, Sendable {
        let root, subfolder: String
        let fields: [String:String]
    }
    struct Artwork: Decodable, Sendable {
        let prefix: String
        let titleInHero: Bool?
        let web: Web?
        let catalog: Catalog?
        let folders: Folders?
    }
    struct PublisherArtwork: Decodable, Sendable {
        let registration, url, sha256: String
    }
    struct ClientCache: Decodable, Sendable {
        let prefix, cache, macClient: String
        let clients: [String]
        let fields: [String:[String]]
    }
    struct Shell: Decodable, Sendable {
        struct Client: Decodable, Sendable {
            let id, scheme, prefix: String
            let clientLaunch, directChoice: Bool?
            let registration: String?
            let folders, paths: [String]?
        }
        struct Repair: Decodable, Sendable {
            let path, program: String
            let args: [String]
        }
        let clients: [Client]
        let repairs: [String:Repair]
        let siblings: [String:String]
        let excludedInstances, background, bridges, reservedSchemes: [String]
        let installed, indexes, search: [String]
        let common, indexField: String
    }
    struct Reporting: Decodable, Sendable {
        struct Store: Decodable, Sendable {
            struct Manifest: Decodable, Sendable {
                let prefix, suffix, id, tasks, primary, path: String
            }
            struct Registry: Decodable, Sendable {
                let marker, folder: String
                let roots: [String]
            }
            let store: String
            let manifest: Manifest?
            let registry: Registry?
        }
        let stores: [Store]
    }
    let reporting: Reporting
    let skipProgramIcons: [String]
    let shell: Shell

    public static func usesLauncherRoute(_ id: String) -> Bool {
        guard let shell = bundled?.shell else { return true }
        return shell.clients.contains { ($0.directChoice == true || $0.clientLaunch == true) && id.hasPrefix($0.prefix) }
    }

    public static func acceptsGameArguments(_ id: String, uri: String) -> Bool {
        bundled?.shell.clients.contains {
            $0.clientLaunch == true && (id.hasPrefix($0.prefix) || uri.lowercased().hasPrefix($0.scheme + "://"))
        } == true
    }
    static let launcherIDs = Set(bundled?.shell.clients.compactMap(\.registration) ?? [])
    public static func reservedLauncherScheme(_ name: String) -> Bool {
        guard let policy = bundled?.shell else { return true }
        return policy.reservedSchemes.contains(name) || policy.clients.contains { $0.scheme == name }
            || ShellLauncherLinks.launcher(for: name) != nil
    }

    let clientCache: ClientCache
    let identities: [Identity]
    let artwork: [Artwork]
    let publisherArtwork: [PublisherArtwork]?
    static let bundled = try? JSONDecoder().decode(Self.self, from: Data(PackageResources.libraryRules_json))

    static func artwork(for registration: String) -> Artwork? {
        bundled?.artwork.first { registration.hasPrefix($0.prefix) }
    }

    enum IdentityError: Error { case conflictingIDs }

    public static func productKey(registration: String, storeID: String?, uri: String?) throws -> String? {
        func extract(_ pattern: String?, _ value: String?) -> String? {
            guard let pattern, let value,
                  let expression = try? NSRegularExpression(pattern: pattern)
            else { return nil }
            let text = value.lowercased()
            guard let match = expression.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)),
                  match.numberOfRanges > 1, let range = Range(match.range(at: 1), in: text) else { return nil }
            return String(text[range])
        }
        for rule in bundled?.identities ?? [] {
            if let pattern = rule.registration {
                let registered = extract(pattern, registration)
                let linked = extract(rule.uri, uri)
                guard let id = registered ?? linked else { continue }
                if let linked, linked != id { throw IdentityError.conflictingIDs }
                if let storeID, !storeID.isEmpty, storeID != id { throw IdentityError.conflictingIDs }
                return rule.store + ":" + id
            }
            guard let prefix = rule.prefix, let storeID,
                  storeID.range(of: #"^[A-Za-z0-9_-]{1,100}\z"#, options: .regularExpression) != nil else { continue }
            let key = rule.fold == true ? storeID.lowercased() : storeID
            let suffix = rule.dash == true ? key.replacingOccurrences(of: "_", with: "-") : key
            if registration == prefix + suffix {
                return rule.store + ":" + (rule.lowercaseKey == true ? key : storeID)
            }
        }
        return nil
    }
}
