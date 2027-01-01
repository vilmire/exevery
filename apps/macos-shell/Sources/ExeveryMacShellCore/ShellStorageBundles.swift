import Darwin
import Foundation

extension ShellHTTPBridge {
    private struct BundleRequest: Decodable {
        enum Operation: String, Decodable { case create, copy, rename, move, trash, reconnect, disconnect }
        let operation: Operation
        let id: UUID?
        let expectedName: String?
        let expectedHost: UUID?
        let destination: UUID?
        let name: String?
        let confirmation: String?
    }

    private struct ManagedBundle {
        let id: UUID
        let url: URL
        let image: LibraryImage
        let location: LibraryLocation
        let mount: URL
        let identity: BundleIdentity
    }

    /// A drive can disappear and a different one take its place during a long copy.
    private struct BundleIdentity: Equatable {
        let device: dev_t
        let inode: ino_t
        init(_ url: URL) throws {
            var info = stat()
            guard lstat(url.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR else {
                throw bundleFailure("bundle_unavailable")
            }
            device = info.st_dev
            inode = info.st_ino
        }
    }

    private static func bundleFailure(_ code: String) -> LibraryImageError {
        LibraryImageError(code: code, message: "Refresh storage and choose a connected Exevery disk image.")
    }

    static func publishBundle(_ source: URL, as target: URL) throws {
        // Both names are on the same volume. Never overwrite a racing creation.
        guard renamex_np(source.path, target.path, UInt32(RENAME_EXCL)) == 0 else {
            let failure = errno
            if failure == EEXIST { throw bundleFailure("bundle_exists") }
            // exFAT lacks exclusive rename on some macOS versions. Foundation
            // refuses existing destinations on these volumes too.
            if [ENOTSUP, EINVAL, ENOSYS].contains(failure) {
                return try FileManager.default.moveItem(at: source, to: target)
            }
            throw POSIXError(POSIXErrorCode(rawValue: failure) ?? .EIO)
        }
    }

    static func bundleHosts() -> [HostVolume] {
        let candidates = externalHostVolumes().filter {
            $0.id != nil && $0.url.deletingLastPathComponent().path == "/Volumes" &&
                !FileManager.default.fileExists(atPath: $0.url.appendingPathComponent(storageVolumeMarker).path)
        }
        let counts = Dictionary(grouping: candidates, by: \.id)
        return candidates.filter { counts[$0.id]?.count == 1 }.sorted { $0.name < $1.name }
    }

    private static func bundleName(_ name: String?) throws -> String {
        guard let name, name == name.trimmingCharacters(in: .whitespacesAndNewlines),
              !name.isEmpty, name.utf8.count <= 180, !name.hasPrefix("."), !name.hasSuffix("."),
              !name.lowercased().hasSuffix(".sparsebundle"),
              name.rangeOfCharacter(from: CharacterSet(charactersIn: "/:\\*?\"<>|").union(.controlCharacters)) == nil else {
            throw bundleFailure("bundle_name")
        }
        return name + ".sparsebundle"
    }

    static func storageHosts() -> [[String: Any]] {
        bundleHosts().compactMap { volume in
            guard let id = volume.id else { return nil }
            return ["id": id.uuidString, "name": volume.name, "path": volume.url.path,
                    "freeBytes": volume.freeBytes, "format": Self.formatName(volume.format),
                    "capacity": Self.storageImageCapacity(freeBytes: volume.freeBytes) ?? 0]
        }
    }

    private func bundleInventory(originalKept: Bool = false) throws -> ShellHTTPResponse {
        let hosts = Self.storageHosts()
        let libraries = try refreshPrefixLibraries(volumes: Self.prefixLibraryVolumes())
        let local = Self.queryVolumeSpaceBytes(at: config.context.dataDirectory)
        return jsonResponse(statusCode: 200, object: ["ok": true, "hosts": hosts, "localFreeBytes": local.freeBytes,
            "prefixLibraries": libraries, "originalKept": originalKept])
    }

    func handleStorageBundles(body: Data?, write: Bool) -> ShellHTTPResponse {
        if write {
            guard Self.storageImageGate.beginMaintenance() else {
                return errorResponse(statusCode: 409, code: "storage_image_busy", message: "Wait for the current Exevery operation to finish.")
            }
        }
        defer { if write { Self.storageImageGate.finishMaintenance() } }
        Self.prefixLibraryLock.lock()
        defer { Self.prefixLibraryLock.unlock() }
        do {
            if !write { return try bundleInventory() }
            // An install goes on after its request was answered, so the gate does not see it.
            guard Self.customInstallDispatchLock.withLock({ Self.inFlightCustomInstallDispatches.isEmpty }) else {
                return errorResponse(statusCode: 409, code: "storage_image_busy", message: "Wait for the current Exevery operation to finish.")
            }
            guard let body, let request = try? JSONDecoder().decode(BundleRequest.self, from: body),
                  !FileManager.default.fileExists(atPath: imageRecoveryURL.path) else {
                throw Self.bundleFailure("bundle_unavailable")
            }
            return try changeBundle(request)
        } catch let problem as LibraryImageError {
            return libraryFailure(problem)
        } catch {
            return libraryFailure(Self.bundleFailure("bundle_failed"))
        }
    }

    private func managedBundle(_ request: BundleRequest) throws -> ManagedBundle {
        guard let id = request.id, let (_, location) = registeredLocation(id),
              let image = location.image, image.relativePath == request.expectedName,
              image.volumeID == request.expectedHost,
              image.relativePath.hasSuffix(".sparsebundle"), !image.relativePath.contains("/"),
              !image.relativePath.hasPrefix("."), location.relativePath == Self.storageLibraryName,
              let url = Self.locateLibraryImage(image, in: Self.bundleHosts()) else {
            throw Self.bundleFailure("bundle_unavailable")
        }
        let identity = try BundleIdentity(url)
        if request.operation == .reconnect {
            _ = try Self.attachLibraryImage(url)
        }
        guard let mount = try Self.mountedLibraryImage(Self.storageCanonicalPath(url.path)),
              try Self.validBundleMount(mount, volumeID: location.volumeID, libraryID: id) else {
            throw Self.bundleFailure("bundle_unavailable")
        }
        return ManagedBundle(id: id, url: url, image: image, location: location, mount: mount, identity: identity)
    }

    private static func validBundleMount(_ mount: URL, volumeID: UUID?, libraryID: UUID) throws -> Bool {
        let volume = try mount.resourceValues(forKeys: [.volumeUUIDStringKey]).volumeUUIDString.flatMap(UUID.init(uuidString:))
        let folder = mount.appendingPathComponent(storageLibraryName)
        let markerURL = mount.appendingPathComponent(storageVolumeMarker)
        let info = try markerURL.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard volume != nil, volumeID == nil || volume == volumeID, info.isRegularFile == true,
              info.isSymbolicLink != true, (info.fileSize ?? Int.max) <= 4096,
              let header = try JSONSerialization.jsonObject(with: Data(contentsOf: markerURL)) as? [String: Any],
              header["schemaVersion"] as? Int == 1,
              storageCanonicalPath(folder.path) == folder.path else { return false }
        return try marker(at: folder).id == libraryID
    }

    private func checkDeletion(_ source: ManagedBundle, confirmation: String?) throws {
        guard confirmation == source.url.lastPathComponent else { throw Self.bundleFailure("bundle_confirmation") }
        let fm = FileManager.default
        // Exevery and Exevery Community can both use an image, each from its own data folder.
        let data = URL(fileURLWithPath: config.context.dataDirectory)
        let folders = Set([data] + ["Exevery", "Exevery Community"].map { data.deletingLastPathComponent().appendingPathComponent($0) })
        for root in folders.map({ $0.appendingPathComponent("instances") }) where fm.fileExists(atPath: root.path) {
            for dir in try fm.contentsOfDirectory(at: root, includingPropertiesForKeys: nil) {
                let file = dir.appendingPathComponent("instance.json")
                if !fm.fileExists(atPath: file.path) { continue }
                guard let record = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any] else {
                    throw Self.bundleFailure("bundle_referenced")
                }
                if let path = record["prefix_path_override"] as? String,
                   Self.libraryID(ofPrefix: path) == source.id || Self.storageCanonicalPath(path).hasPrefix(source.mount.path + "/") {
                    throw Self.bundleFailure("bundle_referenced")
                }
            }
        }
        // A second registered folder on the same volume also owns part of this image.
        for entry in try fm.contentsOfDirectory(atPath: prefixLibraryRoot.path) {
            guard let id = UUID(uuidString: entry), id != source.id else { continue }
            if registeredLocation(id)?.location.volumeID == source.location.volumeID || id == source.location.volumeID {
                throw Self.bundleFailure("bundle_referenced")
            }
        }
    }

    private func changeBundle(_ request: BundleRequest) throws -> ShellHTTPResponse {
        let fm = FileManager.default
        let op = request.operation
        let source = op == .create ? nil : try managedBundle(request)
        if let source, op == .reconnect {
            Self.libraryImagesReclaimed(source.id)
            deniedLibraries.remove(source.id)
            return try bundleInventory()
        }
        if let source, op == .disconnect {
            try closeLibraryImage(source.image, id: source.id, name: source.location.name)
            return try bundleInventory()
        }
        if let source, op == .trash {
            try checkDeletion(source, confirmation: request.confirmation)
            try takeOffline(source)
            let registry = prefixLibraryRoot.appendingPathComponent(source.id.uuidString)
            let retired = prefixLibraryRoot.appendingPathComponent(".removed-\(UUID())")
            do {
                try fm.moveItem(at: registry, to: retired)
                do { try trashDetached(source) }
                catch { try fm.moveItem(at: retired, to: registry); throw error }
            } catch {
                try? restoreBundle(source)
                throw Self.bundleFailure("bundle_trash_failed")
            }
            // The registry contains a link, not the library itself.
            _ = unlink(retired.appendingPathComponent("library").path)
            _ = unlink(retired.appendingPathComponent("location.json").path)
            _ = rmdir(retired.path)
            return try bundleInventory()
        }

        let hostID = op == .rename ? source?.image.volumeID : request.destination
        guard let host = Self.bundleHosts().first(where: { $0.id == hostID }),
              op != .move || source?.image.volumeID != host.id else { throw Self.bundleFailure("bundle_unavailable") }
        let filename: String
        if op == .move, let source {
            filename = source.image.relativePath
            if let required = Self.storageImageAllocatedBytes(source.url.path), host.freeBytes <= required {
                throw Self.bundleFailure("bundle_space")
            }
        } else {
            filename = try Self.bundleName(request.name)
        }
        let target = host.url.appendingPathComponent(filename)
        guard !fm.fileExists(atPath: target.path) else { throw Self.bundleFailure("bundle_exists") }
        let targetImage = LibraryImage(volumeID: host.id, relativePath: filename)
        if op == .create || op == .copy {
            return try newBundle(on: host, target: target, image: targetImage, copying: source)
        }
        guard let source else { throw Self.bundleFailure("bundle_unavailable") }
        try takeOffline(source)
        let renamed = op == .rename
        var published = false
        var destinationMount: URL?
        do {
            if renamed {
                try Self.publishBundle(source.url, as: target)
            } else {
                let work = Self.stagingBundle(on: host)
                defer { Self.removeStaging(work) }
                try fm.copyItem(at: source.url, to: work)
                try Self.compareTree(source.url, work)
                try checkDetached(source)
                try Self.checkDestination(host)
                try Self.publishBundle(work, as: target)
            }
            published = true
            let mount = try Self.attachLibraryImage(target)
            destinationMount = mount
            guard try Self.validBundleMount(mount, volumeID: source.location.volumeID, libraryID: source.id) else {
                throw Self.bundleFailure("bundle_unavailable")
            }
            var updated = source.location
            updated.image = targetImage
            guard let (url, prior) = registeredLocation(source.id), prior.image == source.image else {
                throw Self.bundleFailure("bundle_unavailable")
            }
            try Self.checkDestination(host)
            try JSONEncoder().encode(updated).write(to: url, options: .atomic)
            Self.libraryImagesReclaimed(source.id)
        } catch {
            var closed = true
            if published, let mount = try? Self.mountedLibraryImage(target.path) {
                do { try Self.detachBundle(target, mount: mount) } catch { closed = false }
            }
            if renamed && published {
                if closed { try? Self.publishBundle(target, as: source.url) }
                // Still open under its new name, or not to be renamed back: record
                // where it is, so that its apps find it.
                if !fm.fileExists(atPath: source.url.path), let (url, prior) = registeredLocation(source.id), prior.image == source.image {
                    var moved = prior
                    moved.image = targetImage
                    try JSONEncoder().encode(moved).write(to: url, options: .atomic)
                    if (try? Self.attachLibraryImage(target)) != nil { Self.libraryImagesReclaimed(source.id) }
                    return try bundleInventory()
                }
            }
            try? restoreBundle(source)
            throw error
        }
        let inventory = try bundleInventory()
        if !renamed {
            // Only retire the old package after the registry link actually points
            // to the verified library on the destination drive.
            let link = prefixLibraryRoot.appendingPathComponent(source.id.uuidString).appendingPathComponent("library")
            do {
                try Self.checkDestination(host)
                guard let mount = destinationMount,
                      try Self.mountedLibraryImage(target.path)?.path == mount.path,
                      Self.storageCanonicalPath(link.path) == mount.appendingPathComponent(Self.storageLibraryName).path,
                      try Self.validBundleMount(mount, volumeID: source.location.volumeID, libraryID: source.id) else {
                    return try bundleInventory(originalKept: true)
                }
                try trashDetached(source)
            } catch { return try bundleInventory(originalKept: true) }
        }
        return inventory
    }

    private static func checkDestination(_ host: HostVolume) throws {
        guard bundleHosts().contains(where: { $0.id == host.id && $0.url.path == host.url.path }) else {
            throw bundleFailure("bundle_unavailable")
        }
    }

    private func takeOffline(_ source: ManagedBundle) throws {
        try closeLibraryImage(source.image, id: source.id, name: source.location.name)
        do { try checkDetached(source) } catch {
            try? restoreBundle(source)
            throw error
        }
    }

    private func checkDetached(_ source: ManagedBundle) throws {
        guard try BundleIdentity(source.url) == source.identity,
              Self.locateLibraryImage(source.image, in: Self.bundleHosts()) == source.url,
              try !Self.storageAttachedImages().contains(where: { Self.storageImagePath($0) == source.url.path }) else {
            throw Self.bundleFailure("bundle_unavailable")
        }
    }

    private func trashDetached(_ source: ManagedBundle) throws {
        try checkDetached(source)
        try FileManager.default.trashItem(at: source.url, resultingItemURL: nil)
    }

    private func restoreBundle(_ source: ManagedBundle) throws {
        guard try BundleIdentity(source.url) == source.identity else { return }
        _ = try Self.attachLibraryImage(source.url)
        Self.libraryImagesReclaimed(source.id)
    }

    private static func stagingBundle(on volume: HostVolume) -> URL {
        volume.url.appendingPathComponent(".exevery-storage-new-\(UUID()).sparsebundle")
    }

    /// Removes this operation's own unpublished bundle, which nothing shows and
    /// which can fill the drive. It stays if macOS still has it open.
    static func removeStaging(_ work: URL) {
        guard work.lastPathComponent.hasPrefix(unfinishedImagePrefix),
              let attached = try? storageAttachedImages(),
              !attached.contains(where: { storageImagePath($0) == storageCanonicalPath(work.path) }) else { return }
        try? FileManager.default.removeItem(at: work)
    }

    /// An ordinary file copy of a sparsebundle duplicates both its APFS UUID
    /// and library marker. Instead, copy the contents into a fresh APFS image.
    private func newBundle(on host: HostVolume, target: URL, image: LibraryImage,
                           copying source: ManagedBundle?) throws -> ShellHTTPResponse {
        let fm = FileManager.default
        let work = Self.stagingBundle(on: host)
        let newID = UUID()
        var size: UInt64?
        if let source {
            let space = Self.queryVolumeSpaceBytes(at: source.mount.path)
            guard space.totalBytes > 0, host.freeBytes > space.totalBytes - min(space.totalBytes, space.freeBytes) else {
                throw Self.bundleFailure("bundle_space")
            }
            size = space.totalBytes
        } else if Self.storageImageCapacity(freeBytes: host.freeBytes) == nil {
            throw Self.bundleFailure("library_image_no_space")
        }
        defer { Self.removeStaging(work) }
        try Self.createStorageImage(at: work, on: host, size: size)
        let fresh = try Self.attachLibraryImage(work)
        var staged = true
        defer { if staged { try? Self.detachBundle(work, mount: fresh) } }
        let library = fresh.appendingPathComponent(Self.storageLibraryName)
        if let source {
            try takeOffline(source)
            do {
                try copyReadOnly(source, to: fresh)
                try restoreBundle(source)
            } catch {
                try? restoreBundle(source)
                throw error
            }
        } else {
            try fm.createDirectory(at: library, withIntermediateDirectories: false)
            try Data(#"{"schemaVersion":1}"#.utf8).write(to: fresh.appendingPathComponent(Self.storageVolumeMarker))
        }
        let marker = LibraryMarker(schemaVersion: 1, id: newID)
        try JSONEncoder().encode(marker).write(to: library.appendingPathComponent(Self.markerName), options: .atomic)
        try Self.detachBundle(work, mount: fresh)
        staged = false
        try Self.checkDestination(host)
        try Self.publishBundle(work, as: target)
        let mount = try Self.attachLibraryImage(target)
        guard try Self.validBundleMount(mount, volumeID: nil, libraryID: newID) else {
            throw Self.bundleFailure("bundle_unavailable")
        }
        let response = try registerLibrary(folder: mount.appendingPathComponent(Self.storageLibraryName), image: image)
        guard response.statusCode == 200 else { return response }
        return try bundleInventory()
    }

    private func copyReadOnly(_ source: ManagedBundle, to destination: URL) throws {
        _ = try Self.storageCommand("/usr/bin/hdiutil", [
            "attach", "-readonly", "-nobrowse", "-noautoopen", "-plist", try Self.storageAttachPath(source.url.path)
        ], plist: true)
        guard let mount = try Self.waitForLibraryMount(source.url.path) else { throw Self.bundleFailure("bundle_unavailable") }
        var attached = true
        defer { if attached { try? Self.detachBundle(source.url, mount: mount) } }
        guard try mount.resourceValues(forKeys: [.volumeIsReadOnlyKey]).volumeIsReadOnly == true,
              try Self.validBundleMount(mount, volumeID: source.location.volumeID, libraryID: source.id) else {
            throw Self.bundleFailure("bundle_unavailable")
        }
        let fm = FileManager.default
        let system: Set<String> = [".Trashes", ".Spotlight-V100", ".fseventsd", ".TemporaryItems", ".DocumentRevisions-V100"]
        for name in try fm.contentsOfDirectory(atPath: mount.path) where !system.contains(name) {
            let original = mount.appendingPathComponent(name)
            let copy = destination.appendingPathComponent(name)
            try fm.copyItem(at: original, to: copy)
            try Self.compareTree(original, copy)
        }
        try Self.detachBundle(source.url, mount: mount)
        attached = false
    }

    /// Verify the closed package before moving it, or the mounted contents
    /// during a logical copy. Wine links (notably Z:) are never followed.
    private static func compareTree(_ original: URL, _ copy: URL) throws {
        let fm = FileManager.default
        let error = bundleFailure("bundle_verify")
        let a = try fm.attributesOfItem(atPath: original.path)
        let b = try fm.attributesOfItem(atPath: copy.path)
        guard let kind = a[.type] as? FileAttributeType, b[.type] as? FileAttributeType == kind else { throw error }
        switch kind {
        case .typeDirectory:
            let names = try fm.contentsOfDirectory(atPath: original.path)
            guard try Set(names) == Set(fm.contentsOfDirectory(atPath: copy.path)) else { throw error }
            for name in names {
                try autoreleasepool {
                    try compareTree(original.appendingPathComponent(name), copy.appendingPathComponent(name))
                }
            }
        case .typeSymbolicLink:
            guard try fm.destinationOfSymbolicLink(atPath: original.path) == fm.destinationOfSymbolicLink(atPath: copy.path)
                else { throw error }
        case .typeRegular:
            guard a[.size] as? NSNumber == b[.size] as? NSNumber else { throw error }
            let left = try FileHandle(forReadingFrom: original)
            defer { try? left.close() }
            let right = try FileHandle(forReadingFrom: copy)
            defer { try? right.close() }
            while try autoreleasepool(invoking: {
                let chunk = try left.read(upToCount: 1024 * 1024)
                guard try right.read(upToCount: 1024 * 1024) == chunk else { throw error }
                return !(chunk?.isEmpty ?? true)
            }) {}
        default: throw error
        }
    }
}
