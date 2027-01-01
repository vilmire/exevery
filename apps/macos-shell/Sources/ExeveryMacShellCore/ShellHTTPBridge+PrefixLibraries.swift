import Darwin
import Foundation

extension ShellHTTPBridge {
    struct LibraryMarker: Codable {
        let schemaVersion: Int
        let id: UUID
    }

    struct LibraryLocation: Codable {
        let name: String
        let volumeID: UUID
        let relativePath: String
        /// The disk image the library is in, when it is in one.
        var image: LibraryImage?
    }

    struct LibraryVolume {
        let id: UUID
        let name: String
        let url: URL
    }

    static let prefixLibraryLock = NSLock()
    static let markerName = ".exevery-library.json"
    private static let directoryKeys: Set<URLResourceKey> = [.isDirectoryKey, .isSymbolicLinkKey]

    var prefixLibraryRoot: URL {
        URL(fileURLWithPath: config.context.dataDirectory).appendingPathComponent("prefix-libraries")
    }

    static func prefixLibraryVolumes() throws -> [LibraryVolume] {
        let keys: Set<URLResourceKey> = [.volumeUUIDStringKey, .volumeNameKey, .volumeIsLocalKey,
                                        .volumeIsInternalKey, .volumeIsReadOnlyKey]
        var mounts: UnsafeMutablePointer<statfs>?
        let count = Int(getmntinfo_r_np(&mounts, MNT_NOWAIT))
        guard let mounts, count > 0 else { throw CocoaError(.fileReadUnknown) }
        defer { free(mounts) }
        return UnsafeBufferPointer(start: mounts, count: count).compactMap { mount -> LibraryVolume? in
            let format = withUnsafeBytes(of: mount.f_fstypename) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
            guard format == "apfs" else { return nil }
            let path = withUnsafeBytes(of: mount.f_mntonname) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
            let url = URL(fileURLWithPath: path).resolvingSymlinksInPath()
            guard let values = try? url.resourceValues(forKeys: keys),
                  let rawID = values.volumeUUIDString, let id = UUID(uuidString: rawID),
                  values.volumeIsLocal == true, values.volumeIsInternal != true,
                  values.volumeIsReadOnly == false else { return nil }
            return LibraryVolume(id: id, name: values.volumeName ?? url.lastPathComponent, url: url)
        }
    }

    static func marker(at folder: URL) throws -> LibraryMarker {
        let url = folder.appendingPathComponent(markerName)
        let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true,
              let size = values.fileSize, size <= 4096 else { throw CocoaError(.fileReadCorruptFile) }
        let marker = try JSONDecoder().decode(LibraryMarker.self, from: Data(contentsOf: url))
        guard marker.schemaVersion == 1 else { throw CocoaError(.fileReadCorruptFile) }
        return marker
    }

    /// Look at the registered relative path on each mount and the previous
    /// parent if the folder was renamed. Only a marker match can be linked.
    private func matchLibrary(
        id: UUID, location: LibraryLocation, volumes: [LibraryVolume]
    ) -> (LibraryVolume, URL)? {
        guard !deniedLibraries.contains(id) else { return nil }
        func matches(_ folder: URL, on volume: LibraryVolume) -> Bool {
            guard !deniedLibraries.contains(id), folder.path.hasPrefix(volume.url.path + "/") else { return false }
            do { return try Self.marker(at: folder).id == id }
            catch {
                if volume.id == location.volumeID && Self.isLibraryAccessDenied(error) {
                    deniedLibraries.insert(id)
                }
                return false
            }
        }
        // Never probe every drive just to reconnect a known location.
        // The original UUID still needs a matching marker.
        if let volume = volumes.first(where: { $0.id == location.volumeID }) {
            let original = volume.url.appendingPathComponent(location.relativePath).resolvingSymlinksInPath()
            if matches(original, on: volume) { return (volume, original) }
            guard !deniedLibraries.contains(id) else { return nil }
            // One directory listing, without descending into game folders.
            let parent = volume.url.appendingPathComponent(location.relativePath).deletingLastPathComponent().resolvingSymlinksInPath()
            if parent.path == volume.url.path || parent.path.hasPrefix(volume.url.path + "/") {
                let siblings = (try? FileManager.default.contentsOfDirectory(
                    at: parent, includingPropertiesForKeys: Array(Self.directoryKeys), options: [.skipsHiddenFiles]
                )) ?? []
                let matches = siblings.filter { folder in
                    guard let values = try? folder.resourceValues(forKeys: Self.directoryKeys),
                          values.isDirectory == true, values.isSymbolicLink != true else { return false }
                    return (try? Self.marker(at: folder).id) == id
                }
                if matches.count == 1, let match = matches.first { return (volume, match) }
                if matches.count > 1 { return nil }
            }
        }
        let candidates = volumes.compactMap { volume -> (LibraryVolume, URL)? in
            guard volume.id != location.volumeID else { return nil }
            let folder = volume.url.appendingPathComponent(location.relativePath).resolvingSymlinksInPath()
            return matches(folder, on: volume) ? (volume, folder) : nil
        }
        return candidates.count == 1 ? candidates.first : nil
    }

    private static func updateLibraryLink(_ link: URL, to target: URL?) throws {
        let fm = FileManager.default
        let previous = try? fm.destinationOfSymbolicLink(atPath: link.path)
        guard previous != target?.path else { return }
        guard let target else {
            if previous != nil { try fm.removeItem(at: link) }
            return
        }
        let temporary = link.deletingLastPathComponent().appendingPathComponent(".link-\(UUID())")
        try fm.createSymbolicLink(at: temporary, withDestinationURL: target)
        defer { try? fm.removeItem(at: temporary) }
        guard Darwin.rename(temporary.path, link.path) == 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
    }

    public static func isLibraryAccessDenied(_ error: Error) -> Bool {
        var cause: NSError? = error as NSError
        for _ in 0..<4 {
            guard let e = cause else { break }
            if e.domain == NSCocoaErrorDomain && e.code == NSFileReadNoPermissionError { return true }
            if e.domain == NSPOSIXErrorDomain && [Int(EACCES), Int(EPERM)].contains(e.code) { return true }
            cause = e.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }

    @discardableResult
    func refreshPrefixLibraries(reconnect: UUID? = nil) throws -> [[String: Any]] {
        Self.prefixLibraryLock.lock()
        defer { Self.prefixLibraryLock.unlock() }
        if let reconnect {
            deniedLibraries.remove(reconnect)
            Self.libraryImagesReclaimed(reconnect)
        }
        try openRegisteredLibraryImages(only: reconnect)
        return try refreshPrefixLibraries(volumes: Self.prefixLibraryVolumes())
    }

    func registeredLocation(_ id: UUID) -> (url: URL, location: LibraryLocation)? {
        let url = prefixLibraryRoot.appendingPathComponent(id.uuidString).appendingPathComponent("location.json")
        guard let data = try? Data(contentsOf: url),
              let location = try? JSONDecoder().decode(LibraryLocation.self, from: data) else { return nil }
        return (url, location)
    }

    /// Opens the images of libraries whose drive is connected but whose volume
    /// is not, and records the image of a library that was connected by hand.
    private func openRegisteredLibraryImages(only requested: UUID?) throws {
        let ids = ((try? FileManager.default.contentsOfDirectory(atPath: prefixLibraryRoot.path)) ?? [])
            .compactMap(UUID.init(uuidString:))
        guard !ids.isEmpty else { return }
        Self.clearLostLibraryImages()
        let volumes = try Self.prefixLibraryVolumes()
        for id in ids where requested == nil || requested == id {
            guard let (url, location) = registeredLocation(id) else { continue }
            if let (volume, _) = matchLibrary(id: id, location: location, volumes: volumes) {
                guard location.image == nil, let image = Self.discoverLibraryImage(id: id, mount: volume.url) else { continue }
                var updated = location
                updated.image = image
                try JSONEncoder().encode(updated).write(to: url, options: .atomic)
            } else if !deniedLibraries.contains(id), let image = location.image {
                _ = reopenLibraryImage(image, id: id)
            }
        }
    }

    func refreshPrefixLibraries(volumes: [LibraryVolume]) throws -> [[String: Any]] {
        let files = (try? FileManager.default.contentsOfDirectory(
            at: prefixLibraryRoot, includingPropertiesForKeys: Array(Self.directoryKeys)
        )) ?? []
        return try files.compactMap { directory in
            guard let id = UUID(uuidString: directory.lastPathComponent),
                  let info = try? directory.resourceValues(forKeys: Self.directoryKeys),
                  info.isDirectory == true, info.isSymbolicLink != true else { return nil }
            let locationURL = directory.appendingPathComponent("location.json")
            if let data = try? Data(contentsOf: locationURL) {
                guard let location = try? JSONDecoder().decode(LibraryLocation.self, from: data) else {
                    try Self.updateLibraryLink(directory.appendingPathComponent("library"), to: nil)
                    return Self.libraryRow(id: id, name: id.uuidString, folder: nil)
                }
                let match = matchLibrary(id: id, location: location, volumes: volumes)
                try Self.updateLibraryLink(directory.appendingPathComponent("library"), to: match?.1)
                if let (volume, folder) = match {
                    let relative = String(folder.path.dropFirst(volume.url.path.count + 1))
                    if relative != location.relativePath || volume.id != location.volumeID {
                        let updated = LibraryLocation(name: folder.lastPathComponent, volumeID: volume.id,
                                                      relativePath: relative, image: location.image)
                        try JSONEncoder().encode(updated).write(to: locationURL, options: .atomic)
                    }
                    return Self.libraryRow(id: id, name: folder.lastPathComponent, folder: folder, image: location.image)
                }
                var row = Self.libraryRow(id: id, name: location.name, folder: nil, image: location.image)
                if deniedLibraries.contains(id) { row["accessDenied"] = true }
                return row
            }
            // A library an older version registered by its volume alone.
            let volume = volumes.first(where: { $0.id == id })
            let folder = volume?.url.appendingPathComponent(Self.managedPrefixLibraryName)
            let existing = folder.flatMap { FileManager.default.fileExists(atPath: $0.path) ? $0 : nil }
            try Self.updateLibraryLink(directory.appendingPathComponent("volume"), to: existing == nil ? nil : volume?.url)
            let name = (try? String(contentsOf: directory.appendingPathComponent("name"), encoding: .utf8)) ?? id.uuidString
            return Self.libraryRow(id: id, name: name, folder: existing)
        }.sorted { ($0["name"] as? String ?? "") < ($1["name"] as? String ?? "") }
    }

    private static func libraryRow(id: UUID, name: String, folder: URL?, image: LibraryImage? = nil) -> [String: Any] {
        var row: [String: Any] = ["id": id.uuidString, "name": name, "connected": folder != nil]
        let host: HostVolume?
        if let image {
            host = externalHostVolumes().first { $0.id != nil && $0.id == image.volumeID }
        } else {
            host = folder.flatMap { hostVolume(containing: $0, in: externalHostVolumes()) }
            row["hostID"] = host?.id?.uuidString
        }
        if let image {
            row["image"] = true
            if folder == nil, libraryImageReleased(id) { row["manuallyDisconnected"] = true }
            row["bundleName"] = image.relativePath
            row["hostID"] = image.volumeID?.uuidString
            if image.relativePath != storageImageName && image.relativePath.hasSuffix(".sparsebundle") {
                row["name"] = (image.relativePath as NSString).deletingPathExtension
            }
        }
        if let host { row["driveName"] = host.name }
        if let folder {
            let space = queryVolumeSpaceBytes(at: folder.path)
            row["path"] = folder.path
            row["totalBytes"] = space.totalBytes
            // An image can only fill what its drive still has free.
            row["freeBytes"] = min(space.freeBytes, host?.freeBytes ?? space.freeBytes)
        }
        return row
    }

    private static let unusableLibrary = "Exevery could not register this library. Check the folder and its library marker."

    func libraryFailure(_ error: Error) -> ShellHTTPResponse {
        if let error = error as? LibraryImageError {
            return errorResponse(statusCode: 409, code: error.code, message: error.message)
        }
        return errorResponse(statusCode: 409, code: "invalid_prefix_library", message: Self.unusableLibrary)
    }

    func unavailableInstallLibrary() -> ShellHTTPResponse {
        errorResponse(statusCode: 409, code: "prefix_location_unavailable",
                      message: "Reconnect the selected Exevery library and try again.")
    }

    // Install requests carry an opaque registered library ID, never a host path.
    func appendInstallLibrary(_ value: Any?, args: inout [String]) -> ShellHTTPResponse? {
        guard let value else { return nil }
        guard let id = value as? String, UUID(uuidString: id) != nil,
              let rows = try? refreshPrefixLibraries(),
              rows.contains(where: { $0["id"] as? String == id && $0["connected"] as? Bool == true })
        else { return unavailableInstallLibrary() }
        args += ["--prefix-library", id]
        return nil
    }

    private func attachVolumeRoot(_ volume: HostVolume) throws -> ShellHTTPResponse {
        // Keep the selected mount open until registration is complete.
        let fd = Darwin.open(volume.url.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { return unavailableInstallLibrary() }
        defer { Darwin.close(fd) }
        guard let id = volume.id, try Self.prefixLibraryVolumes().contains(where: {
            $0.id == id && $0.url.path == volume.url.path
        }) else { return unavailableInstallLibrary() }
        let name = Self.storageLibraryName
        if mkdirat(fd, name, 0o700) != 0 && errno != EEXIST { throw CocoaError(.fileWriteNoPermission) }
        let folder = volume.url.appendingPathComponent(name, isDirectory: true)
        let info = try folder.resourceValues(forKeys: Self.directoryKeys)
        guard info.isDirectory == true, info.isSymbolicLink != true else { return unavailableInstallLibrary() }
        return try registerLibrary(folder: folder, image: nil)
    }

    func handlePrefixLibraryAttach(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body), let path = trimmedString("path", in: object), path.hasPrefix("/") else {
            return errorResponse(statusCode: 400, code: "invalid_prefix_library", message: "Choose a library folder.")
        }
        let createImage = object["createImage"] as? Bool == true
        Self.prefixLibraryLock.lock()
        defer { Self.prefixLibraryLock.unlock() }
        do {
            let folder = URL(fileURLWithPath: path).resolvingSymlinksInPath()
            let volume = Self.bundleHosts().first { $0.url.path == folder.path }
            if let expected = object["hostID"] {
                guard let id = expected as? String, volume?.id?.uuidString == id,
                      object["hostFormat"] as? String == volume.map({ Self.formatName($0.format) })
                else { return unavailableInstallLibrary() }
            }
            if let volume, volume.format == "apfs" {
                guard !createImage else { return unavailableInstallLibrary() }
                return try attachVolumeRoot(volume)
            }
            if let offer = storageImageOffer(for: folder) {
                guard createImage else { return offer }
                guard let volume = Self.hostVolume(containing: folder, in: Self.externalHostVolumes()), volume.format != "apfs" else {
                    return errorResponse(statusCode: 409, code: "library_image_open_failed",
                                         message: "macOS could not open the storage image. Reconnect the drive and try again.")
                }
                if let expected = object["hostID"] as? String, volume.id?.uuidString != expected {
                    return unavailableInstallLibrary()
                }
                let library = try openStorageLibrary(on: volume)
                return try registerLibrary(folder: library.folder, image: library.image)
            }
            return try registerLibrary(folder: folder, image: nil)
        } catch {
            return libraryFailure(error)
        }
    }

    func handlePrefixLibraryDisconnect(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body),
              let id = trimmedString("id", in: object).flatMap(UUID.init(uuidString:)) else {
            return errorResponse(statusCode: 400, code: "invalid_prefix_library", message: "Choose a library.")
        }
        Self.prefixLibraryLock.lock()
        defer { Self.prefixLibraryLock.unlock() }
        guard let location = registeredLocation(id)?.location, let image = location.image else {
            return errorResponse(statusCode: 409, code: "invalid_prefix_library", message: "This library is not in a storage image.")
        }
        do {
            try closeLibraryImage(image, id: id, name: location.name)
            return jsonResponse(statusCode: 200, object: [
                "ok": true, "prefixLibraries": try refreshPrefixLibraries(volumes: Self.prefixLibraryVolumes())
            ])
        } catch {
            return libraryFailure(error)
        }
    }

    func registerLibrary(folder: URL, image: LibraryImage?) throws -> ShellHTTPResponse {
        let fm = FileManager.default
        let volumes = try Self.prefixLibraryVolumes()
        guard let volume = volumes.filter({ folder.path.hasPrefix($0.url.path + "/") }).max(by: { $0.url.path.count < $1.url.path.count }),
              try folder.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true else {
            return errorResponse(statusCode: 400, code: "invalid_prefix_library", message: "Choose a folder on a writable external APFS volume.")
        }
        let entries = try fm.contentsOfDirectory(atPath: folder.path)
        let marker: LibraryMarker
        if entries.contains(Self.markerName) {
            marker = try Self.marker(at: folder)
        } else {
            guard entries.allSatisfy({ $0 == ".DS_Store" }) else {
                return errorResponse(statusCode: 409, code: "invalid_prefix_library", message: "Choose an empty folder or an existing Exevery library.")
            }
            marker = LibraryMarker(schemaVersion: 1, id: UUID())
            try JSONEncoder().encode(marker).write(to: folder.appendingPathComponent(Self.markerName), options: .withoutOverwriting)
        }
        let registry = prefixLibraryRoot.appendingPathComponent(marker.id.uuidString)
        try fm.createDirectory(at: registry, withIntermediateDirectories: true)
        let info = try registry.resourceValues(forKeys: Self.directoryKeys)
        guard info.isDirectory == true, info.isSymbolicLink != true else { throw CocoaError(.fileWriteInvalidFileName) }
        let locationURL = registry.appendingPathComponent("location.json")
        if let data = try? Data(contentsOf: locationURL),
           let previous = try? JSONDecoder().decode(LibraryLocation.self, from: data),
           let match = matchLibrary(id: marker.id, location: previous, volumes: volumes),
           match.1.path != folder.path {
            return errorResponse(statusCode: 409, code: "duplicate_prefix_library", message: "A copy of this library is already connected. Disconnect it before connecting this copy.")
        }
        let location = LibraryLocation(name: folder.lastPathComponent, volumeID: volume.id,
                                       relativePath: String(folder.path.dropFirst(volume.url.path.count + 1)),
                                       image: image ?? Self.backingLibraryImage(mount: volume.url))
        try JSONEncoder().encode(location).write(to: locationURL, options: .atomic)
        deniedLibraries.remove(marker.id)
        Self.libraryImagesReclaimed(marker.id)
        return jsonResponse(statusCode: 200, object: ["ok": true, "attachedID": marker.id.uuidString,
            "prefixLibraries": try refreshPrefixLibraries(volumes: volumes)])
    }
}
