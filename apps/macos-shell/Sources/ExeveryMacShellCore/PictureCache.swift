import CryptoKit
import Foundation

/// Icons and artwork the page shows, as files named by their content. The page
/// is told a picture's name and asks for it once: another picture has another
/// name, so what it has is never out of date and never fetched again.
///
/// A file is checked against its name whenever it is read. One that was damaged
/// is thrown away and made again from its source.
public final class PictureCache: @unchecked Sendable {
    public static let maximumStored = 192 * 1024 * 1024
    private static let touchAfter: TimeInterval = 86_400
    private static let pruneEvery: TimeInterval = 60

    private let folder: URL
    /// What a source (a file as it is now, at a size) gave: its picture's name.
    private let sources: URL
    private let maximumStored: Int
    private let lock = NSLock()
    /// Icons come as data URLs, the same ones for every poll.
    private var named: [String: String] = [:]
    /// Also what holds a picture that could not be written, with a full disk.
    private let recent = NSCache<NSString, NSData>()
    private var pruned = Date.distantPast

    public init(folder: URL, maximumStored: Int = PictureCache.maximumStored) {
        self.folder = folder
        self.sources = folder.appendingPathComponent("sources", isDirectory: true)
        self.maximumStored = maximumStored
        recent.totalCostLimit = 24 * 1024 * 1024
    }

    // MARK: Names

    static func hash(_ data: Data) -> String { SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() }

    /// Nothing else is ever part of a path here.
    public static func isName(_ text: String) -> Bool {
        text.utf8.count == 64 && text.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    /// By its content, whatever it is called.
    public static func type(of data: Data) -> String? {
        if data.starts(with: [0xFF, 0xD8, 0xFF]) { return "image/jpeg" }
        if data.starts(with: [0x89, 0x50, 0x4E, 0x47]) { return "image/png" }
        if data.starts(with: Array("RIFF".utf8)), data.dropFirst(8).starts(with: Array("WEBP".utf8)) { return "image/webp" }
        if data.starts(with: [0, 0, 1, 0]) { return "image/x-icon" }
        return nil
    }

    /// A file as it is now: another one in its place, or a change to it, is another source.
    static func state(ofFileAt path: String) -> String? {
        var info = stat()
        guard stat(path, &info) == 0, info.st_mode & S_IFMT == S_IFREG else { return nil }
        return "\(info.st_mtimespec.tv_sec).\(info.st_mtimespec.tv_nsec):\(info.st_size)"
    }

    // MARK: Pictures

    /// Keeps a picture and returns its name; nil for what is not a picture.
    @discardableResult public func keep(_ data: Data) -> String? {
        guard Self.type(of: data) != nil else { return nil }
        let name = Self.hash(data)
        recent.setObject(data as NSData, forKey: name as NSString, cost: data.count)
        let file = folder.appendingPathComponent(name)
        if !FileManager.default.fileExists(atPath: file.path) {
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try? data.write(to: file, options: .atomic)
            prune()
        }
        return name
    }

    public func picture(_ name: String) -> Data? {
        guard Self.isName(name) else { return nil }
        if let data = recent.object(forKey: name as NSString) { return data as Data }
        let file = folder.appendingPathComponent(name)
        if let data = try? Data(contentsOf: file), Self.hash(data) == name {
            touch(file)
            recent.setObject(data as NSData, forKey: name as NSString, cost: data.count)
            return data
        }
        // Damaged or gone: whoever names it next makes it again.
        try? FileManager.default.removeItem(at: file)
        lock.lock()
        named = named.filter { $0.value != name }
        lock.unlock()
        return nil
    }

    /// The name of an icon given as a data URL.
    func name(ofDataURL url: String) -> String? {
        lock.lock()
        let known = named[url]
        lock.unlock()
        if let known { return known }
        guard let comma = url.firstIndex(of: ","), let data = Data(base64Encoded: String(url[url.index(after: comma)...])),
              let name = keep(data) else { return nil }
        lock.lock()
        if named.count > 4000 { named.removeAll() }
        named[url] = name
        lock.unlock()
        return name
    }

    func dataURL(_ name: String) -> String? {
        picture(name).flatMap { data in Self.type(of: data).map { "data:\($0);base64,\(data.base64EncodedString())" } }
    }

    /// What `source` gave before, or what `make` gives now.
    func name(from source: String, make: () -> Data?) -> String? {
        let note = sources.appendingPathComponent(Self.hash(Data(source.utf8)))
        if let name = try? String(contentsOf: note, encoding: .utf8), Self.isName(name), has(name) {
            touch(note)
            touch(folder.appendingPathComponent(name))
            return name
        }
        guard let data = make(), let name = keep(data) else { return nil }
        try? FileManager.default.createDirectory(at: sources, withIntermediateDirectories: true)
        try? Data(name.utf8).write(to: note, options: .atomic)
        return name
    }

    private func has(_ name: String) -> Bool {
        recent.object(forKey: name as NSString) != nil
            || FileManager.default.fileExists(atPath: folder.appendingPathComponent(name).path)
    }

    // MARK: Size

    /// Once a day is enough to tell what is still shown.
    private func touch(_ file: URL) {
        guard let date = (try? file.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate,
              Date().timeIntervalSince(date) > Self.touchAfter else { return }
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: file.path)
    }

    private func prune() {
        lock.lock()
        let due = Date().timeIntervalSince(pruned) > Self.pruneEvery
        if due { pruned = Date() }
        lock.unlock()
        if due { removeOldest() }
    }

    /// What was shown longest ago goes first, until the rest fits.
    public func removeOldest() {
        let keys: Set<URLResourceKey> = [.fileSizeKey, .contentModificationDateKey]
        let files = (LibraryArtworkSources.files(in: folder) + LibraryArtworkSources.files(in: sources)).compactMap { file -> (URL, Int, Date)? in
            guard let values = try? file.resourceValues(forKeys: keys) else { return nil }
            return (file, max(values.fileSize ?? 0, 512), values.contentModificationDate ?? .distantPast)
        }
        var total = files.reduce(0) { $0 + $1.1 }
        for (file, size, _) in files.sorted(by: { $0.2 < $1.2 }) where total > maximumStored {
            try? FileManager.default.removeItem(at: file)
            total -= size
        }
    }
}

extension ShellHTTPBridge {
    /// `GET /library/picture`: the picture of that name. It never changes, so
    /// whoever has it need not ask again.
    func handleLibraryPicture(name: String, known: String?) -> ShellHTTPResponse {
        guard PictureCache.isName(name) else {
            return errorResponse(statusCode: 400, code: "invalid_picture", message: "Invalid picture name.")
        }
        var headers = ["etag": "\"\(name)\"", "cache-control": "private, max-age=31536000, immutable"]
        if known?.contains("\"\(name)\"") == true {
            return ShellHTTPResponse(statusCode: 304, headers: headers, body: Data())
        }
        guard let data = pictures.picture(name), let type = PictureCache.type(of: data) else {
            return errorResponse(statusCode: 404, code: "picture_not_found", message: "This picture is not kept any more.")
        }
        headers["content-type"] = type
        return ShellHTTPResponse(statusCode: 200, headers: headers, body: data)
    }

    /// The library is read every second or two: it names its icons instead of carrying them.
    func namingIcons(_ item: [String: Any]) -> [String: Any] {
        func named(_ object: [String: Any]) -> [String: Any] {
            guard let icon = object["icon_data_url"] as? String, let name = pictures.name(ofDataURL: icon) else { return object }
            var object = object
            object["icon_data_url"] = nil
            object["icon_picture"] = name
            return object
        }
        var item = named(item)
        if let registrations = item["registrations"] as? [[String: Any]] { item["registrations"] = registrations.map(named) }
        return item
    }
}
