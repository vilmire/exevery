import Foundation

/// Where a game's launcher keeps its pictures on this Mac. One rule per
/// launcher; nothing here knows a game and nothing is downloaded. A launcher's
/// accounts, tokens and cookies are never read.
public struct LibraryArtworkSources {
    enum Candidate: Equatable {
        case file(URL)
        case data(Data)
    }

    /// What identifies a game to its launcher.
    struct Game {
        var registrationID: String
        var storeAppID: String?
        var catalogID: String?
    }

    /// The Windows environment's folder (the one that has `drive_c`).
    let prefix: URL
    var selectedRules: [LibraryRules.Artwork]? = nil
    private var drive: URL { prefix.appendingPathComponent("drive_c", isDirectory: true) }

    static let videoMaximumBytes = 40 * 1024 * 1024

    /// Best first.
    func candidates(_ game: Game, kind: LibraryArtworkKind) -> [Candidate] {
        guard let rule = (selectedRules ?? LibraryRules.bundled?.artwork ?? []).first(where: { game.registrationID.hasPrefix($0.prefix) }) else { return [] }
        let key = String(game.registrationID.dropFirst(rule.prefix.count))
        if let folders = rule.folders { return folderImages(folders, id: game.storeAppID ?? key, kind: kind) }
        if let catalog = rule.catalog { return catalogImages(catalog, id: game.catalogID, kind: kind) }
        if let web = rule.web { return webImages(web, key: key, kind: kind) }
        return []
    }

    static func hasTitleInHero(_ registrationID: String) -> Bool {
        LibraryRules.artwork(for: registrationID)?.titleInHero == true
    }

    private func folderImages(_ rule: LibraryRules.Folders, id: String, kind: LibraryArtworkKind) -> [Candidate] {
        guard Self.isDigits(id), let part = rule.fields[kind.rawValue] else { return [] }
        return Self.folders(in: drive.appendingPathComponent(rule.root)).flatMap { user in
            Self.files(in: user.appendingPathComponent(rule.subfolder).appendingPathComponent(id))
                .filter { $0.lastPathComponent.contains(part) }.map { .file($0) }
        }
    }

    // The older launcher stores metadata in a base64 JSON catalog. Its browser
    // may have cached only a resized copy of the cover. Never fetch the URL.
    private func catalogImages(_ rule: LibraryRules.Catalog, id: String?, kind: LibraryArtworkKind) -> [Candidate] {
        guard let id, id.utf8.count == 32, id.allSatisfy(\.isHexDigit), let type = rule.fields[kind.rawValue] else { return [] }
        let root = drive.resolvingSymlinksInPath()
        let file = root.appendingPathComponent(rule.legacyFile)
        guard file.resolvingSymlinksInPath().path == file.path,
              let text = Self.catalog.address(file, id: id, type: type),
              let url = Self.cached(text), url.host == rule.host, !url.path.isEmpty else { return [] }
        let users = root.appendingPathComponent("users")
        guard users.resolvingSymlinksInPath().path == users.path else { return [] }
        for user in Self.folders(in: users) {
            let saved = users.appendingPathComponent(user.lastPathComponent).appendingPathComponent(rule.root)
            guard saved.resolvingSymlinksInPath().path == saved.path else { continue }
            let channels = Self.folders(in: saved).filter {
                $0.lastPathComponent == rule.channel || $0.lastPathComponent.hasPrefix(rule.channel + "_")
            }.sorted { Self.modified($0) > Self.modified($1) }
            for channel in channels.prefix(4) {
                let folder = saved.appendingPathComponent(channel.lastPathComponent).appendingPathComponent(rule.cache)
                guard folder.resolvingSymlinksInPath().path == folder.path else { continue }
                if let data = ChromiumDiskCache(folder: folder).body(of: url, maximum: ShellHTTPBridge.artworkMaximumBytes, resized: true) {
                    return [.data(data)]
                }
            }
        }
        return []
    }

    // A single catalog serves every game and both picture sizes.
    private static let catalog = PictureCatalog()
    private final class PictureCatalog: @unchecked Sendable {
        private let lock = NSLock()
        private var key = ""
        private var images: [String: [String: String]] = [:]

        func address(_ file: URL, id: String, type: String) -> String? {
            guard let state = PictureCache.state(ofFileAt: file.path) else { return nil }
            let revision = file.path + " " + state
            lock.lock()
            defer { lock.unlock() }
            if key != revision {
                guard let raw = contents(file, maximum: 64 * 1024 * 1024),
                      let data = Data(base64Encoded: raw),
                      let rows = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return nil }
                images.removeAll()
                for row in rows {
                    guard let item = row["id"] as? String, let pictures = row["keyImages"] as? [[String: Any]] else { continue }
                    for picture in pictures {
                        if let field = picture["type"] as? String, let url = picture["url"] as? String {
                            images[item.lowercased(), default: [:]][field] = url
                        }
                    }
                }
                key = revision
            }
            return images[id.lowercased()]?[type]
        }
    }

    private func webImages(_ rule: LibraryRules.Web, key: String, kind: LibraryArtworkKind) -> [Candidate] {
        guard !key.isEmpty, let field = rule.fields[kind.rawValue] else { return [] }
        for user in userFolders() {
            for channel in Self.folders(in: user.appendingPathComponent(rule.channels)) {
                let web = channel.appendingPathComponent(rule.root, isDirectory: true)
                guard let wallpaper = Self.wallpaper(rule, web: web, key: key, field: field) else { continue }
                let cache = ChromiumDiskCache(folder: web.appendingPathComponent(rule.cache))
                if let data = cache.body(of: wallpaper, maximum: Self.videoMaximumBytes) { return [.data(data)] }
                return []
            }
        }
        return []
    }

    private static func wallpaper(_ rule: LibraryRules.Web, web: URL, key: String, field: String) -> URL? {
        let marker = Data("{\"\(rule.list)\":".utf8)
        let entries = folders(in: web.appendingPathComponent(rule.responses))
            .flatMap { folders(in: $0) }.flatMap { files(in: $0) }
            .sorted { modified($0) > modified($1) }
        for file in entries.prefix(512) {
            guard let data = contents(file, maximum: 256 * 1024),
                  data.prefix(1024).range(of: Data(rule.endpoint.utf8)) != nil,
                  let start = data.range(of: marker)?.lowerBound,
                  let object = firstObject(in: data[start...]),
                  let games = object[rule.list] as? [[String: Any]] else { continue }
            for game in games {
                let id = rule.id.reduce(game as Any?) { ($0 as? [String: Any])?[$1] }
                guard let name = id as? String, !name.isEmpty,
                      key == name || key.hasPrefix(name + rule.separator) else { continue }
                for wall in game[rule.images] as? [[String: Any]] ?? [] {
                    let part = wall[field] as? [String: Any]
                    if let url = (part?[rule.url] as? String).flatMap(cached) { return url }
                }
            }
        }
        return nil
    }

    /// The JSON object `data` begins with, whatever follows it.
    static func firstObject(in data: Data) -> [String: Any]? {
        var depth = 0, inString = false, escaped = false
        for (offset, byte) in data.enumerated() {
            if inString {
                if escaped { escaped = false } else if byte == 0x5C { escaped = true } else if byte == 0x22 { inString = false }
                continue
            }
            switch byte {
            case 0x22: inString = true
            case 0x7B: depth += 1
            case 0x7D:
                depth -= 1
                if depth == 0 {
                    return (try? JSONSerialization.jsonObject(with: Data(data.prefix(offset + 1)))) as? [String: Any]
                }
            default: break
            }
        }
        return nil
    }

    /// The address the launcher's web cache files a picture under.
    private static func cached(_ text: String) -> URL? {
        guard var parts = URLComponents(string: text), parts.scheme == "https" else { return nil }
        parts.query = nil
        parts.fragment = nil
        return parts.url
    }

    // MARK: Files

    static func isDigits(_ text: String) -> Bool {
        (1...20).contains(text.utf8.count) && text.utf8.allSatisfy { (48...57).contains($0) }
    }
    private static func isWordByte(_ byte: UInt8) -> Bool {
        (48...57).contains(byte) || (65...90).contains(byte) || (97...122).contains(byte) || byte == 95 || byte == 45
    }
    private func userFolders() -> [URL] { Self.folders(in: drive.appendingPathComponent("users")) }

    /// Links are left alone: `drive_c/users` has some into the Mac's own folders.
    static func folders(in folder: URL) -> [URL] {
        entries(in: folder).filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
    }
    static func files(in folder: URL) -> [URL] {
        entries(in: folder).filter { (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true }
    }
    private static func entries(in folder: URL) -> [URL] {
        ((try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.isDirectoryKey, .isRegularFileKey],
                                                       options: .skipsHiddenFiles)) ?? [])
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
    }
    private static func modified(_ file: URL) -> Date {
        (try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
    }

    static func contents(_ file: URL, maximum: Int) -> Data? {
        guard let values = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]), values.isRegularFile == true,
              let size = values.fileSize, (1...maximum).contains(size) else { return nil }
        return try? Data(contentsOf: file, options: .mappedIfSafe)
    }
}

/// Reads one file out of a Chromium web cache (the "blockfile" layout: `data_1`
/// has the entries, `data_2`/`data_3` small bodies, `f_xxxxxx` large ones). A
/// video is there in pieces of 1 MB, each an entry of its own.
struct ChromiumDiskCache {
    let folder: URL
    private static let header = 8192
    private static let blockSizes: [UInt32: Int] = [2: 256, 3: 1024, 4: 4096]

    /// Whole or nil: a video the launcher had not finished loading is no use.
    func body(of url: URL, maximum: Int, resized: Bool = false) -> Data? {
        guard let index = LibraryArtworkSources.contents(folder.appendingPathComponent("data_1"), maximum: 64 * 1024 * 1024),
              index.count >= Self.header + 256 else { return nil }
        let address = Data(url.absoluteString.utf8)
        var whole: Data?
        // By run (the same video can be there twice), then by place in it.
        var pieces: [String: [Int: (address: UInt32, size: Int)]] = [:]
        var offset = Self.header
        while offset + 256 <= index.count {
            defer { offset += 256 }
            let length = Int(Self.word(index, offset + 32))
            guard length >= address.count, length < 2048, Self.word(index, offset + 36) == 0, Self.word(index, offset + 20) == 0,
                  offset + 96 + length <= index.count else { continue }
            let key = index.subdata(in: offset + 96..<offset + 96 + length)
            guard let place = key.range(of: address) else { continue }
            let size = Int(Self.word(index, offset + 44)), where_ = Self.word(index, offset + 60)
            guard size > 0, size <= maximum else { continue }
            if resized {
                let suffix = key[place.upperBound...]
                guard place.lowerBound == key.startIndex, suffix.isEmpty || suffix.starts(with: "?resize=".utf8) else { continue }
                if let data = read(where_, size), data.count > (whole?.count ?? 0) { whole = data }
            } else if key.starts(with: Data("Range_".utf8)) {
                let tail = String(decoding: key[place.upperBound...], as: UTF8.self).split(separator: ":")
                guard tail.count == 2, let number = Int(tail[1], radix: 16) else { continue }
                pieces[String(tail[0]), default: [:]][number] = (where_, size)
            } else if place.upperBound == key.endIndex {
                whole = read(where_, size)
            }
        }
        if let whole { return whole }
        let piece = 1 << 20
        for run in pieces.values {
            // A last piece that is full may not be the last one.
            guard run.count * piece <= maximum + piece, (0..<run.count).allSatisfy({ run[$0] != nil }),
                  (0..<run.count - 1).allSatisfy({ run[$0]!.size == piece }), run[run.count - 1]!.size < piece else { continue }
            var data = Data()
            for number in 0..<run.count {
                guard let part = read(run[number]!.address, run[number]!.size) else { data = Data(); break }
                data.append(part)
            }
            if !data.isEmpty { return data }
        }
        return nil
    }

    private func read(_ address: UInt32, _ size: Int) -> Data? {
        guard address & 0x8000_0000 != 0 else { return nil }
        let type = address >> 28 & 7
        if type == 0 {
            let name = String(format: "f_%06x", address & 0x0FFF_FFFF)
            return LibraryArtworkSources.contents(folder.appendingPathComponent(name), maximum: size).flatMap { $0.count == size ? $0 : nil }
        }
        guard let block = Self.blockSizes[type],
              let data = LibraryArtworkSources.contents(folder.appendingPathComponent("data_\(address >> 16 & 0xFF)"), maximum: 64 * 1024 * 1024) else { return nil }
        let start = Self.header + Int(address & 0xFFFF) * block
        return start + size <= data.count ? data.subdata(in: start..<start + size) : nil
    }

    private static func word(_ data: Data, _ offset: Int) -> UInt32 {
        (0..<4).reduce(0) { $0 | UInt32(data[data.startIndex + offset + $1]) << (8 * UInt32($1)) }
    }
}
