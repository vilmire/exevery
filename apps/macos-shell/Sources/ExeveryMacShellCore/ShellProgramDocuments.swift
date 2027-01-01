import Foundation
import Darwin
import CryptoKit

struct ShellProgramAppearance: Codable {
    var name: String?
    var icon: Data?

    var iconDataURL: String? { icon.map { "data:image/png;base64," + $0.base64EncodedString() } }
}

struct ShellAppAppearance: Codable {
    var environmentName: String?
    var app = ShellProgramAppearance()
    var programs: [String: ShellProgramAppearance] = [:]

    static func file(in instanceURL: URL) -> URL { instanceURL.appendingPathComponent("appearance.json") }

    static func load(from instanceURL: URL) -> Self {
        guard let data = try? Data(contentsOf: file(in: instanceURL)),
              let appearance = try? JSONDecoder().decode(Self.self, from: data) else { return Self() }
        return appearance
    }
}

/// What the user wants to see behind a game or app. It is kept in the environment's
/// own folder, with a copy of a picture of their own, so both go when the app is
/// deleted.
struct ShellBackground: Codable, Equatable {
    enum Source: String, Codable { case automatic, wide, box, own, none }
    var source = Source.automatic
    /// The part that stays in view, in percent of the picture; nil where nobody chose.
    var x: Int?
    var y: Int?
    /// How much darker, in percent.
    var dim = 0
    /// The file of the user's own picture, named by its content.
    var picture: String?

    static let maximumDim = 80
}

struct ShellBackgrounds: Codable {
    /// By program; the environment's own program is under "".
    var programs: [String: ShellBackground] = [:]

    static func folder(in instanceURL: URL) -> URL { instanceURL.appendingPathComponent("backgrounds", isDirectory: true) }
    static func list(in instanceURL: URL) -> URL { folder(in: instanceURL).appendingPathComponent("backgrounds.json") }
    static func file(_ picture: String, in instanceURL: URL) -> URL? {
        guard picture.utf8.count == 64, picture.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else { return nil }
        return folder(in: instanceURL).appendingPathComponent(picture + ".jpg")
    }

    static func load(from instanceURL: URL) -> Self {
        (try? Data(contentsOf: list(in: instanceURL))).flatMap { try? JSONDecoder().decode(Self.self, from: $0) } ?? Self()
    }
}

/// Displays may fall back to defaults. Saving must distinguish a missing file
/// from one that could not be read, including a broken symbolic link.
private func readDocument(_ file: URL) throws -> Data? {
    let fd = Darwin.open(file.path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK)
    guard fd >= 0 else {
        if errno == ENOENT { return nil }
        throw ProgramEdit.Failure.unreadable
    }
    let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
    defer { try? handle.close() }
    var info = stat()
    guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG else { throw ProgramEdit.Failure.unreadable }
    return try handle.readToEnd() ?? Data()
}

private typealias Document = [String: Any]

private func object(_ data: Data) throws -> Document {
    guard let dictionary = try JSONSerialization.jsonObject(with: data) as? Document else {
        throw ProgramEdit.Failure.unreadable
    }
    return dictionary
}

private func digest(_ data: Data) -> String {
    SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
}

/// Capture the installation and registration before opening a file picker.
/// Registration discovery and these edits share the core's sibling file lock.
struct ProgramEdit {
    enum Failure: Error { case missing, stale, unreadable, invalid }
    private let directory: URL
    private let file: URL
    private let registration: String?
    private let installation: String?
    private let inode: ino_t
    private let registrations: Data?
    fileprivate let original: Data?
    private let registered: Set<String>?

    init(directory: URL, file: URL, fields: [String: Any]) throws {
        self.directory = directory
        self.file = file
        let target = try Self.instance(directory)
        installation = target.created
        inode = target.inode
        guard fields["created_at"] as? String == installation,
              fields["created_at"] == nil || installation != nil else { throw Failure.stale }
        registration = fields["registration_id"] as? String
        if fields["registration_id"] != nil && registration?.isEmpty != false { throw Failure.missing }
        if fields["registration_path"] != nil && registration == nil { throw Failure.stale }
        registrations = try readDocument(directory.appendingPathComponent("registrations.json"))
        if fields["registrations_revision"] != nil || (registrations != nil && installation != nil) {
            guard let registrations, fields["registrations_revision"] as? String == digest(registrations) else {
                throw Failure.stale
            }
        }
        if let registrations {
            guard let rows = try object(registrations)["registrations"] as? [Document] else { throw Failure.unreadable }
            let ids = Set(rows.compactMap { $0["id"] as? String })
            guard ids.count == rows.count, !ids.contains("") else { throw Failure.unreadable }
            if let registration {
                guard let row = rows.first(where: { $0["id"] as? String == registration }) else { throw Failure.missing }
                if fields["registration_path"] != nil {
                    let path = row["path"] as? String ?? row["target_path"] as? String
                    guard let path, fields["registration_path"] as? String == path else { throw Failure.stale }
                }
            }
            registered = ids.isEmpty || rows.contains(where: {
                ($0["path"] as? String ?? $0["target_path"] as? String ?? "").isEmpty
            }) ? nil : ids
        } else {
            guard registration == nil else { throw Failure.missing }
            registered = nil
        }
        try Self.checkFolder(file)
        original = try readDocument(file)
    }

    private static func instance(_ directory: URL) throws -> (inode: ino_t, created: String?) {
        var info = stat()
        guard lstat(directory.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR,
              let data = try readDocument(directory.appendingPathComponent("instance.json")) else { throw Failure.missing }
        let record = try object(data)
        if record["instance_id"] != nil && record["instance_id"] as? String != directory.lastPathComponent {
            throw Failure.stale
        }
        let created = record["created_at"] ?? record["installed_at"]
        if let created, (created as? String)?.isEmpty != false { throw Failure.unreadable }
        return (info.st_ino, created as? String)
    }

    private static func checkFolder(_ file: URL) throws {
        var info = stat()
        if lstat(file.deletingLastPathComponent().path, &info) == 0 {
            guard info.st_mode & S_IFMT == S_IFDIR else { throw Failure.unreadable }
        } else if errno != ENOENT { throw Failure.unreadable }
    }

    private func checkTarget() throws {
        let current = try Self.instance(directory)
        var info = stat()
        guard current.inode == inode, current.created == installation,
              lstat(directory.appendingPathComponent("action.lock").path, &info) != 0, errno == ENOENT,
              try readDocument(directory.appendingPathComponent("registrations.json")) == registrations else {
            throw Failure.stale
        }
        try Self.checkFolder(file)
    }

    private func commit(removeEmpty: Bool = false, afterSave: (() -> Void)? = nil, _ update: () throws -> Data) throws {
        let lock = directory.appendingPathComponent(".registrations.json.lock")
        try checkTarget()
        let fd = Darwin.open(lock.path, O_WRONLY | O_CREAT | O_EXLOCK | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { throw Failure.unreadable }
        defer { Darwin.close(fd) }
        try checkTarget()
        guard try readDocument(file) == original else { throw Failure.stale }
        let data = try update()
        try checkTarget()
        guard try readDocument(file) == original else { throw Failure.stale }
        if removeEmpty && data.isEmpty {
            if original != nil, unlink(file.path) != 0 { throw Failure.unreadable }
            return
        }
        try data.write(to: file, options: .atomic)
        if let afterSave, (try? checkTarget()) != nil, (try? readDocument(file)) == data { afterSave() }
    }

    func saveArtwork(_ bytes: Data?) throws {
        try commit(removeEmpty:true) {
            if let bytes {
                let folder = file.deletingLastPathComponent()
                if !FileManager.default.fileExists(atPath:folder.path) {
                    try FileManager.default.createDirectory(at:folder,withIntermediateDirectories:false)
                }
                return bytes
            }
            return Data()
        }
    }

    func saveAppearance(name: String?, environmentName: String?, changeIcon: Bool, icon: Data?) throws {
        try commit {
            // Decode the whole known schema first, then patch the original
            // object so fields added by another version survive.
            if let original { _ = try JSONDecoder().decode(ShellAppAppearance.self, from: original) }
            var root: Document = try original.map(object) ?? ["programs": Document(), "app": Document()]
            guard var programs = root["programs"] as? [String: Document],
                  let app = root["app"] as? Document else { throw Failure.unreadable }
            var target = registration.map { programs[$0] ?? [:] } ?? app
            if let name { target["name"] = name.isEmpty ? nil : name }
            if let environmentName { root["environmentName"] = environmentName.isEmpty ? nil : environmentName }
            if changeIcon { target["icon"] = icon?.base64EncodedString() }
            if let registration {
                programs[registration] = target.isEmpty ? nil : target
                root["programs"] = programs
            } else {
                root["app"] = target
            }
            return try JSONSerialization.data(withJSONObject: root)
        }
    }

    func saveBackground(reset: Bool, picture: Data?, placement: ShellBackground? = nil, change: (inout ShellBackground) throws -> Void) throws -> ShellBackground {
        let key = registration ?? ""
        var background = ShellBackground()
        var unused = Set<String>()
        try commit(afterSave: {
            // Only release content that this edit stopped referencing. Other
            // files here may belong to a different version, or to the user.
            for name in unused {
                guard let url = ShellBackgrounds.file(name, in: directory),
                      let data = try? readDocument(url), data.starts(with: [0xff, 0xd8, 0xff]), digest(data) == name else { continue }
                _ = unlink(url.path)
            }
        }) {
            let saved = try original.map { try JSONDecoder().decode(ShellBackgrounds.self, from: $0) } ?? ShellBackgrounds()
            var root: Document = try original.map(object) ?? ["programs": Document()]
            guard var programs = root["programs"] as? [String: Document] else { throw Failure.unreadable }
            let known: Set<String> = ["source", "picture", "x", "y", "dim"]
            let canPrune = (registered != nil || registrations == nil) && root.keys.allSatisfy { $0 == "programs" }
                && programs.values.allSatisfy { known.isSuperset(of: $0.keys) }
            for value in saved.programs.values {
                guard (0...ShellBackground.maximumDim).contains(value.dim), (0...100).contains(value.x ?? 0), (0...100).contains(value.y ?? 0),
                      value.source != .own || value.picture != nil else { throw Failure.unreadable }
                if let name = value.picture, ShellBackgrounds.file(name, in: directory) == nil { throw Failure.unreadable }
            }
            if !reset, let old = saved.programs[key] { background = old }
            try change(&background)
            let folder = ShellBackgrounds.folder(in: directory)
            if !FileManager.default.fileExists(atPath: folder.path) {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
            }
            if let picture {
                let name = digest(picture)
                guard let url = ShellBackgrounds.file(name, in: directory) else { throw Failure.invalid }
                if let existing = try readDocument(url) {
                    guard existing == picture else { throw Failure.unreadable }
                } else {
                    try picture.write(to: url, options: .withoutOverwriting)
                }
                background.picture = name
                background.source = .own
                background.x = nil
                background.y = nil
            }
            if let placement {
                guard background.picture == placement.picture else { throw Failure.stale }
                background = placement
            }
            var entry = programs[key] ?? [:]
            for field in known { entry.removeValue(forKey: field) }
            if background != ShellBackground() || !entry.isEmpty {
                entry.merge(try object(JSONEncoder().encode(background))) { _, new in new }
            }
            programs[key] = entry.isEmpty ? nil : entry
            if canPrune {
                if let registered {
                    programs = programs.filter { $0.key.isEmpty || registered.contains($0.key) }
                }
                unused = Set(saved.programs.values.compactMap(\.picture))
                    .subtracting(programs.values.compactMap { $0["picture"] as? String })
            }
            root["programs"] = programs
            return try JSONSerialization.data(withJSONObject: root)
        }
        return background
    }
}


/// A reversible edit of one field. Other fields and other registrations survive a restore.
public struct ShellTileEdit {
    public enum Field: String { case background, icon, name, cover, logo }

    static func artworkFolder(_ directory: URL) -> URL { directory.appendingPathComponent("tile-art", isDirectory:true) }
    static func artworkFile(_ directory: URL, id: String?, field: Field) -> URL {
        artworkFolder(directory).appendingPathComponent(field.rawValue + "-" + digest(Data((id ?? "").utf8)))
    }
    static func artworkRevision(_ directory: URL) -> String? {
        var info = stat()
        guard lstat(artworkFolder(directory).path,&info) == 0, info.st_mode & S_IFMT == S_IFDIR else { return nil }
        return "\(info.st_mtimespec.tv_sec).\(info.st_mtimespec.tv_nsec)"
    }
    public struct Value: Equatable {
        fileprivate let field: Field
        public fileprivate(set) var name: String?
        public fileprivate(set) var image: Data?
        fileprivate var wall = ShellBackground()

        public var description: [String: Any] {
            if field == .name { return ["override": name ?? ""] }
            if field == .icon || field == .cover || field == .logo { return ["source": image == nil ? "automatic" : "own"] }
            var info: [String: Any] = ["source":wall.source.rawValue, "dim":wall.dim, "has_custom":image != nil]
            info["x"] = wall.x
            info["y"] = wall.y
            return info
        }

        public func changing(file: URL? = nil, name: String? = nil, source: String? = nil,
                             x: Int? = nil, y: Int? = nil, dim: Int? = nil, reset: Bool = false) throws -> Value {
            if reset { return Value(field: field) }
            var next = self
            switch field {
            case .name:
                guard let name, !name.isEmpty, name.count <= 80, name.rangeOfCharacter(from: .controlCharacters) == nil
                else { throw ProgramEdit.Failure.invalid }
                next.name = name
            case .cover, .logo:
                guard let file, let data = LibraryArtworkSources.contents(file, maximum:ShellHTTPBridge.backgroundMaximumBytes),
                      let image = LibraryPictureSize.screenSized(data, kind:field == .cover ? .cover : .logo),
                      image.count <= ShellHTTPBridge.artworkMaximumBytes else { throw ProgramEdit.Failure.invalid }
                next.image = image
            case .icon:
                guard let file, let bytes = ShellHTTPBridge.appIconPNG(at: file.path) else { throw ProgramEdit.Failure.invalid }
                next.image = bytes
            case .background:
                if let file {
                    let bytes = try ShellHTTPBridge.backgroundPicture(at: file.path).get()
                    next.image = bytes
                    next.wall.picture = digest(bytes)
                    next.wall.source = .own
                    next.wall.x = nil
                    next.wall.y = nil
                }
                if let source {
                    guard let choice = ShellBackground.Source(rawValue:source), choice != .own || next.image != nil
                    else { throw ProgramEdit.Failure.invalid }
                    next.wall.source = choice
                }
                guard (0...100).contains(x ?? 0), (0...100).contains(y ?? 0),
                      (0...ShellBackground.maximumDim).contains(dim ?? 0) else { throw ProgramEdit.Failure.invalid }
                next.wall.x = x ?? next.wall.x
                next.wall.y = y ?? next.wall.y
                next.wall.dim = dim ?? next.wall.dim
            }
            return next
        }
    }

    private let edit: ProgramEdit
    public let value: Value

    public init(directory: URL, fields: [String:String], field: Field) throws {
        let id = fields["registration_id"]
        let file: URL
        switch field {
        case .background: file = ShellBackgrounds.list(in:directory)
        case .cover, .logo: file = Self.artworkFile(directory,id:id,field:field)
        case .icon, .name: file = ShellAppAppearance.file(in:directory)
        }
        edit = try ProgramEdit(directory:directory, file:file, fields:fields)
        var current = Value(field:field)
        if let data = edit.original {
            switch field {
            case .background:
                let saved = try JSONDecoder().decode(ShellBackgrounds.self, from:data)
                current.wall = saved.programs[id ?? ""] ?? ShellBackground()
                if let key = current.wall.picture {
                    guard let url = ShellBackgrounds.file(key, in:directory), let bytes = try readDocument(url),
                          digest(bytes) == key else { throw ProgramEdit.Failure.unreadable }
                    current.image = bytes
                }
            case .cover, .logo: current.image = data
            case .icon, .name:
                let saved = try JSONDecoder().decode(ShellAppAppearance.self, from:data)
                let item = id.map { saved.programs[$0] ?? ShellProgramAppearance() } ?? saved.app
                if field == .icon { current.image = item.icon } else { current.name = item.name }
            }
        }
        value = current
    }

    public func save(_ next: Value) throws {
        guard next.field == value.field else { throw ProgramEdit.Failure.invalid }
        switch next.field {
        case .cover, .logo: try edit.saveArtwork(next.image)
        case .name: try edit.saveAppearance(name:next.name ?? "", environmentName:nil, changeIcon:false, icon:nil)
        case .icon: try edit.saveAppearance(name:nil, environmentName:nil, changeIcon:true, icon:next.image)
        case .background:
            _ = try edit.saveBackground(reset:true, picture:next.image, placement:next.wall) { _ in }
        }
    }
}
