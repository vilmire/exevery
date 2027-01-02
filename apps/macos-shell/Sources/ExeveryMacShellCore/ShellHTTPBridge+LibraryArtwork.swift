import Foundation
import ImageIO

/// Pictures for the library. First what is already on this Mac: what a game's
/// launcher keeps of it, and a program's own icon at its largest. Then, for a
/// game in the library, the picture its launcher publishes
/// (`LibraryArtworkSources`).
public enum LibraryArtworkKind: String, Sendable {
    case cover, hero, logo, icon, video

    /// File names Steam's client uses, best first.
    var steamNames: [String] {
        LibraryRules.bundled?.clientCache.fields[rawValue] ?? []
    }
}

/// How the page gets it: inside the answer, or by name (`PictureCache`), as
/// large as a screen needs or as a card of the shelf does.
public enum LibraryArtworkForm: Sendable { case dataURL, full, card }

extension ShellHTTPBridge {
    static let artworkMaximumBytes = 8 * 1024 * 1024

    /// `GET /library/artwork`: `data_url` is missing when there is no such
    /// picture, with `pending` when it may be there in a moment. `video` answers
    /// with the file itself. By name it is `picture` instead of `data_url`.
    func handleLibraryArtwork(instanceID: String, registrationID: String?, kind: LibraryArtworkKind,
                              form: LibraryArtworkForm = .dataURL) -> ShellHTTPResponse {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return jsonResponse(statusCode: 400, object: ["ok": false, "error": "invalid_instance_id"])
        }
        let prefix = URL(fileURLWithPath: Self.hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
        let registration = Self.registration(registrationID, instanceURL: instanceURL)
        let art = registration.flatMap(Self.scanArtwork)
        var match = art?[kind.rawValue].flatMap { Self.scanCandidate($0, prefix: prefix, instance: instanceURL) }
        if kind == .icon, case .file(let file) = match, file.pathExtension.lowercased() == "exe" {
            let icon = largestIcon(ofExecutable: file.path)
            if let icon {
                if form == .dataURL {
                    if let url = pictures.dataURL(icon) {
                        return jsonResponse(statusCode: 200, object: ["ok": true, "data_url": url])
                    }
                } else {
                    return jsonResponse(statusCode: 200, object: ["ok": true, "picture": icon])
                }
            }
            match = nil
        }
        if kind == .cover || kind == .logo, ShellTileEdit.artworkRevision(instanceURL) != nil {
            let file = ShellTileEdit.artworkFile(instanceURL, id:registrationID, field:kind == .cover ? .cover : .logo)
            if let bytes = LibraryArtworkSources.contents(file, maximum:Self.artworkMaximumBytes) { match = .data(bytes) }
        }
        if kind == .icon && match == nil {
            var object: [String: Any] = ["ok": true]
            let icon = largestProgramIcon(instanceURL: instanceURL, registrationID: registrationID)
            if form == .dataURL { object["data_url"] = icon.flatMap(pictures.dataURL) } else { object["picture"] = icon }
            return jsonResponse(statusCode: 200, object: object)
        }
        let pinned = FileManager.default.fileExists(atPath: instanceURL.appendingPathComponent("launcher-recipe.json").path)
        let view = pinned ? recipeView(instanceID) : nil
        let candidates = match.map { [$0] } ?? artworkCandidates(instanceURL: instanceURL, instanceID: instanceID,
            registrationID: registrationID, kind: kind, view: view)
        for candidate in candidates {
            var data: Data?
            var file: URL?
            switch candidate {
            case .file(let found): file = found
            case .data(let found): data = found
            }
            let titled = kind == .hero && registrationID.map(LibraryArtworkSources.hasTitleInHero) == true
            if form != .dataURL, kind != .video {
                guard let name = pictureName(file: file, data: data, kind: kind, card: form == .card) else { continue }
                return jsonResponse(statusCode: 200, object: ["ok": true, "picture": name, "titled": titled])
            }
            guard let data = data ?? file.flatMap({ LibraryArtworkSources.contents($0, maximum: Self.artworkMaximumBytes) }) else { continue }
            if kind == .video {
                guard let type = Self.videoType(data) else { continue }
                return ShellHTTPResponse(statusCode: 200, headers: ShellHTTPResponse.corsHeaders.merging(["content-type": type]) { $1 }, body: data)
            }
            if let picture = Self.pictureDataURL(data) {
                return jsonResponse(statusCode: 200, object: ["ok": true, "data_url": picture, "titled": titled])
            }
        }
        if kind == .hero, let id = registrationID, registration != nil {
            let rules = pinned ? view?.publisherArtwork : LibraryRules.bundled?.publisherArtwork
            if let rule = rules?.first(where: { $0.registration == id }),
               let name = publisherPicture(rule, card: form == .card) {
                if form != .dataURL {
                    return jsonResponse(statusCode: 200, object: ["ok": true, "picture": name])
                }
                if let url = pictures.dataURL(name) {
                    return jsonResponse(statusCode: 200, object: ["ok": true, "data_url": url])
                }
            }
        }
        return jsonResponse(statusCode: 200, object: ["ok": true])
    }

    private func publisherPicture(_ rule: LibraryRules.PublisherArtwork, card: Bool) -> String? {
        let pixels = card ? LibraryPictureSize.cardPixels : LibraryPictureSize.largest(.hero)
        return pictures.name(from: "publisher \(rule.sha256) \(pixels)") {
            guard let data = PublisherArtworkDownload.image(rule) else { return nil }
            return LibraryPictureSize.sized(data, pixels: pixels, type: .jpeg)
        }
    }

    /// No larger than it is shown; what is small enough already stays as its launcher made it.
    private func pictureName(file: URL?, data: Data?, kind: LibraryArtworkKind, card: Bool) -> String? {
        let pixels = card ? LibraryPictureSize.cardPixels : LibraryPictureSize.largest(kind)
        guard let source = file.flatMap({ file in PictureCache.state(ofFileAt: file.path).map { "\(file.path) \($0)" } })
                ?? data.map(PictureCache.hash) else { return nil }
        return pictures.name(from: "\(source) \(kind.rawValue) \(pixels)") {
            guard let data = data ?? file.flatMap({ LibraryArtworkSources.contents($0, maximum: Self.artworkMaximumBytes) }),
                  let image = CGImageSourceCreateWithData(data as CFData, nil),
                  let size = CGImageSourceCopyPropertiesAtIndex(image, 0, nil) as? [CFString: Any],
                  let width = size[kCGImagePropertyPixelWidth] as? Int, let height = size[kCGImagePropertyPixelHeight] as? Int else { return nil }
            if max(width, height) <= pixels, PictureCache.type(of: data) != nil { return data }
            return LibraryPictureSize.sized(data, pixels: pixels, type: kind == .logo ? .png : .jpeg)
        }
    }

    private struct RecipeView: Decodable {
        let clientCache: LibraryRules.ClientCache
        let artwork: [LibraryRules.Artwork]
        let publisherArtwork: [LibraryRules.PublisherArtwork]?
    }

    // Never deserialize paths from an unverified receipt or from a community script.
    private func recipeView(_ id: String) -> RecipeView? {
        guard let data = try? executor.run(args: ["launcher-view", "--data-dir", config.context.dataDirectory, id])
        else { return nil }
        return try? JSONDecoder().decode(RecipeView.self, from: data)
    }

    private func artworkCandidates(instanceURL: URL, instanceID: String, registrationID: String?,
                                   kind: LibraryArtworkKind, view: RecipeView?) -> [LibraryArtworkSources.Candidate] {
        let prefix = URL(fileURLWithPath: Self.hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
        let cache = view?.clientCache ?? LibraryRules.bundled?.clientCache
        if let appID = cache.flatMap({ Self.steamAppID(registrationID ?? "", prefix: $0.prefix) })
            ?? features.lazy.compactMap({ $0.steamAppID(instanceID: instanceID) }).first {
            guard let rule = cache else { return [] }
            let drive = prefix.appendingPathComponent("drive_c")
            let clients = rule.clients.map { drive.appendingPathComponent($0) }
                // The Mac's own Steam keeps the same pictures.
                + [FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(rule.macClient)]
            return clients.flatMap { Self.steamArtwork(client: $0, appID: appID, kind: kind, rule: rule) }.map { .file($0) }
        }
        guard let registrationID, let registration = Self.registration(registrationID, instanceURL: instanceURL) else { return [] }
        let launch = registration["launch_override"] as? [String: Any]
        return LibraryArtworkSources(prefix: prefix, selectedRules: view?.artwork).candidates(.init(
            registrationID: registrationID, storeAppID: launch?["store_app_id"] as? String,
            catalogID: launch?["epic_catalog_id"] as? String), kind: kind)
    }

    static func scanArtwork(_ row: [String:Any]) -> [String:String]? {
        return (row["launch_override"] as? [String:Any])?["artwork"] as? [String:String]
    }

    static func scanCandidate(_ path: String, prefix: URL, instance: URL? = nil) -> LibraryArtworkSources.Candidate? {
        let parts = path.split(separator: "/", omittingEmptySubsequences: false)
        guard let letter = parts.first?.lowercased(), letter.count == 2, letter.last == ":",
              let code = letter.utf8.first, (97...121).contains(code), parts.count > 1,
              !parts.dropFirst().contains(where: { $0.isEmpty || $0 == "." || $0 == ".." || $0.contains(":") || $0.contains("\\") })
        else { return nil }
        let ownDrive = prefix.appendingPathComponent("drive_c").resolvingSymlinksInPath()
        let drive: URL
        if letter == "c:" {
            drive = ownDrive
        } else {
            guard let instance, Self.scanDriveAccess(instance),
                  !parts.dropFirst().contains(where: { ["users", "windows", "drive_c"].contains($0.lowercased()) })
            else { return nil }
            let link = prefix.appendingPathComponent("dosdevices").appendingPathComponent(letter)
            guard (try? link.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true else { return nil }
            drive = link.resolvingSymlinksInPath().standardizedFileURL
            let home = FileManager.default.homeDirectoryForCurrentUser.resolvingSymlinksInPath().path
            let hostPath = drive.path
            guard hostPath != "/", !home.hasPrefix(hostPath + "/"), home != hostPath,
                  !ownDrive.path.hasPrefix(hostPath + "/"), ownDrive.path != hostPath else { return nil }
        }
        let url = drive.appendingPathComponent(parts.dropFirst().joined(separator: "/"))
        guard url.resolvingSymlinksInPath().path == url.path,
              (try? url.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile == true else { return nil }
        return .file(url)
    }

    static func scanDriveAccess(_ instance: URL) -> Bool {
        func read(_ file: String) -> [String: Any]? {
            guard let data = LibraryArtworkSources.contents(instance.appendingPathComponent(file), maximum: 64 * 1024)
            else { return nil }
            return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }
        guard let record = read("instance.json"), let scan = read("library-scan.json"),
              let created = record["created_at"] as? String,
              record["instance_id"] as? String == instance.lastPathComponent,
              scan["instance_id"] as? String == instance.lastPathComponent,
              scan["created_at"] as? String == created else { return false }
        return scan["drives"] as? Bool == true
    }

    static func registration(_ id: String?, instanceURL: URL) -> [String: Any]? {
        let object = (try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")))
            .flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        guard let target = id ?? object?["primary_registration_id"] as? String else { return nil }
        return (object?["registrations"] as? [[String: Any]])?.first { $0["id"] as? String == target }
    }

    /// The Steam app behind a game of the Windows client (`steam-<appid>`).
    public static func steamAppID(registrationID: String?) -> String? {
        guard let rule = LibraryRules.bundled?.clientCache else { return nil }
        return steamAppID((registrationID ?? ""), prefix: rule.prefix)
    }

    /// The app id after `prefix`, when that is all `id` holds.
    public static func steamAppID(_ id: String, prefix: String) -> String? {
        guard id.hasPrefix(prefix) else { return nil }
        let digits = id.dropFirst(prefix.count)
        guard (1...10).contains(digits.utf8.count), digits.utf8.allSatisfy({ (48...57).contains($0) }) else { return nil }
        return String(digits)
    }

    /// Steam's client has kept these in three layouts: `<appid>_<name>` (old),
    /// `<appid>/<name>` and `<appid>/<hash>/<name>` (now, one folder per upload).
    public static func steamArtwork(client: URL, appID: String, kind: LibraryArtworkKind) -> [URL] {
        guard let rule = LibraryRules.bundled?.clientCache else { return [] }
        return steamArtwork(client: client, appID: appID, kind: kind, rule: rule)
    }

    private static func steamArtwork(client: URL, appID: String, kind: LibraryArtworkKind, rule: LibraryRules.ClientCache) -> [URL] {
        let cache = client.appendingPathComponent(rule.cache, isDirectory: true)
        let own = cache.appendingPathComponent(appID, isDirectory: true)
        let modified: (URL) -> Date = {
            (try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
        }
        let uploads = LibraryArtworkSources.folders(in: own).sorted { modified($0) > modified($1) }
        return kind.steamNames.flatMap { name in
            [own.appendingPathComponent(name)] + uploads.map { $0.appendingPathComponent(name) }
                + [cache.appendingPathComponent("\(appID)_\(name)")]
        }.filter { (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true }
    }

    /// By its content, whatever it is named.
    static func pictureDataURL(_ data: Data) -> String? {
        let type: String
        if data.starts(with: [0xFF, 0xD8, 0xFF]) { type = "jpeg" }
        else if data.starts(with: [0x89, 0x50, 0x4E, 0x47]) { type = "png" }
        else if data.starts(with: Array("RIFF".utf8)), data.dropFirst(8).starts(with: Array("WEBP".utf8)) { type = "webp" }
        else if data.dropFirst(4).starts(with: "ftypavif".utf8),
                let jpeg = LibraryPictureSize.screenSized(data, kind: .hero) {
            return "data:image/jpeg;base64," + jpeg.base64EncodedString()
        } else { return nil }
        return "data:image/\(type);base64," + data.base64EncodedString()
    }

    static func videoType(_ data: Data) -> String? {
        if data.starts(with: [0x1A, 0x45, 0xDF, 0xA3]) { return "video/webm" }
        return data.dropFirst(4).starts(with: Array("ftyp".utf8)) ? "video/mp4" : nil
    }

    /// The icon the library shows for a program, at its largest size. None when
    /// the library shows another one (chosen by the user, or its store's). Its name in `pictures`.
    private func largestProgramIcon(instanceURL: URL, registrationID: String?) -> String? {
        guard let data = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let registrations = object["registrations"] as? [[String: Any]] else { return nil }
        let appearance = ShellAppAppearance.load(from: instanceURL)
        let id = registrationID ?? object["primary_registration_id"] as? String ?? "main"
        guard let registration = registrations.first(where: { $0["id"] as? String == id }),
              appearance.programs[id]?.iconDataURL == nil, registrationID != nil || appearance.app.iconDataURL == nil,
              let target = ((registration["path"] as? String) ?? (registration["target_path"] as? String))?
                .replacingOccurrences(of: "\\", with: "/"),
              LibraryRules.bundled?.skipProgramIcons.contains((target as NSString).lastPathComponent.lowercased()) != true else { return nil }
        let prefixPath = Self.hostMetalPrefixPath(instanceURL: instanceURL)
        let onMac = { (path: String) in self.resolveWindowsOrGuestPathToHostPath(rawPath: path, instanceURL: instanceURL, prefixPath: prefixPath) }
        if let folder = (registration["launch_override"] as? [String: Any])?["install_dir"] as? String,
           !target.lowercased().hasPrefix(folder.replacingOccurrences(of: "\\", with: "/").lowercased() + "/") {
            // Started through its store's client: the icon is on the game's own program.
            var icon: String?
            _ = onMac(folder).flatMap { directory in
                ShellGameExecutableLocator.mainExecutable(inInstallDirectory: directory) { executable in
                    icon = largestIcon(ofExecutable: executable)
                    return icon != nil
                }
            }
            return icon
        }
        return onMac(target).flatMap(largestIcon)
    }

    private func largestIcon(ofExecutable path: String) -> String? {
        guard let source = PictureCache.state(ofFileAt: path) else { return nil }
        return pictures.name(from: "\(path) \(source) largest-icon") {
            Self.parsePEIconDataURL(fromExecutableAt: path, largest: true)?.split(separator: ",", maxSplits: 1).last
                .flatMap { Data(base64Encoded: String($0)) }
        }
    }
}
