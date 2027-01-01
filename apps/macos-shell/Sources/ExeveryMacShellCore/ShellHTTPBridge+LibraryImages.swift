import CryptoKit
import Darwin
import Foundation

/// Where the disk image holding a library is kept, so it can be opened again
/// after a restart or when the drive comes back.
struct LibraryImage: Codable, Equatable {
    let volumeID: UUID?
    let relativePath: String
}

/// A Windows environment needs APFS (links, clones), and external drives are
/// usually exFAT. Each named image and the default image have this layout:
///
///     <drive>/Exevery Storage.sparsebundle   (grows as it fills)
///       Exevery Storage/                     (APFS volume)
///         .exevery-storage.json              (never given a Windows drive letter)
///         Exevery Library/                   (an ordinary Exevery library)
extension ShellHTTPBridge {
    static let storageImageName = "Exevery Storage.sparsebundle"
    static let storageVolumeName = "Exevery Storage"
    static let storageLibraryName = "Exevery Library"
    static let storageVolumeMarker = ".exevery-storage.json"
    static let unfinishedImagePrefix = ".exevery-storage-new-"
    private static let gigabyte: UInt64 = 1_000_000_000

    struct HostVolume {
        let id: UUID?
        let name: String
        let url: URL
        let format: String
        let freeBytes: UInt64
        let totalBytes: UInt64
    }

    struct LibraryImageError: Error {
        let code: String
        let message: String
    }

    private final class LibraryImageSession: @unchecked Sendable {
        private let lock = NSLock()
        private var opened: Set<String> = []
        private var released: Set<UUID> = []
        private var examined: Set<UUID> = []

        func didOpen(_ path: String) { lock.withLock { _ = opened.insert(path) } }
        func didClose(_ path: String) {
            lock.withLock { _ = opened.remove(path) }
            ShellHTTPBridge.removeStorageAlias(path)
        }
        var openedPaths: Set<String> { lock.withLock { opened } }
        func release(_ id: UUID) { lock.withLock { _ = released.insert(id) } }
        func reclaim(_ id: UUID) { lock.withLock { _ = released.remove(id) } }
        func isReleased(_ id: UUID) -> Bool { lock.withLock { released.contains(id) } }
        func shouldExamine(_ id: UUID) -> Bool { lock.withLock { examined.insert(id).inserted } }
    }

    private static let librarySession = LibraryImageSession()

    /// Capacity offered for a new image: most of what is free, so a full image
    /// cannot outgrow the drive it is on. It can be resized later in Storage.
    static func storageImageCapacity(freeBytes: UInt64) -> UInt64? {
        let capacity = min(freeBytes / 10 * 8, 128 * gigabyte) / gigabyte * gigabyte
        return capacity >= 16 * gigabyte ? capacity : nil
    }

    /// Writable external volumes of any format.
    static func externalHostVolumes() -> [HostVolume] {
        let keys: Set<URLResourceKey> = [.volumeUUIDStringKey, .volumeNameKey, .volumeIsLocalKey,
                                        .volumeIsInternalKey, .volumeIsReadOnlyKey]
        var mounts: UnsafeMutablePointer<statfs>?
        let count = Int(getmntinfo_r_np(&mounts, MNT_NOWAIT))
        guard let mounts, count > 0 else { return [] }
        defer { free(mounts) }
        return UnsafeBufferPointer(start: mounts, count: count).compactMap { mount in
            let format = withUnsafeBytes(of: mount.f_fstypename) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
            let path = withUnsafeBytes(of: mount.f_mntonname) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
            guard path.hasPrefix("/Volumes/") else { return nil }
            let url = URL(fileURLWithPath: path).resolvingSymlinksInPath()
            guard let values = try? url.resourceValues(forKeys: keys), values.volumeIsLocal == true,
                  values.volumeIsInternal != true, values.volumeIsReadOnly == false else { return nil }
            let space = queryVolumeSpaceBytes(at: url.path)
            return HostVolume(id: values.volumeUUIDString.flatMap(UUID.init(uuidString:)),
                              name: values.volumeName ?? url.lastPathComponent, url: url, format: format,
                              freeBytes: space.freeBytes, totalBytes: space.totalBytes)
        }
    }

    static func hostVolume(containing folder: URL, in volumes: [HostVolume]) -> HostVolume? {
        volumes.filter { folder.path == $0.url.path || folder.path.hasPrefix($0.url.path + "/") }
            .max { $0.url.path.count < $1.url.path.count }
    }

    static func formatName(_ format: String) -> String {
        switch format {
        case "exfat": return "exFAT"
        case "msdos": return "FAT32"
        case "ntfs", "ufsd_NTFS": return "NTFS"
        case "hfs": return "Mac OS Extended"
        default: return format.uppercased()
        }
    }

    /// What the app asks before it makes an image on a drive that is not APFS.
    func storageImageOffer(for folder: URL) -> ShellHTTPResponse? {
        guard let volume = Self.hostVolume(containing: folder, in: Self.externalHostVolumes()), volume.format != "apfs" else {
            return nil
        }
        let exists = FileManager.default.fileExists(atPath: volume.url.appendingPathComponent(Self.storageImageName).path)
        var details: [String: Any] = [
            "volumeName": volume.name, "volumePath": volume.url.path,
            "format": Self.formatName(volume.format), "freeBytes": volume.freeBytes, "exists": exists
        ]
        if !exists {
            guard let capacity = Self.storageImageCapacity(freeBytes: volume.freeBytes) else {
                return errorResponse(statusCode: 409, code: "library_image_no_space",
                                     message: "This drive needs at least 20 GB of free space for Windows environments.")
            }
            details["capacityBytes"] = capacity
        }
        return errorResponse(statusCode: 409, code: "library_image_needed",
                             message: "This drive needs an Exevery storage image for Windows environments.", details: details)
    }

    /// Opens the drive's storage image, making it first if there is none, and
    /// returns the library folder inside it.
    func openStorageLibrary(on volume: HostVolume) throws -> (folder: URL, image: LibraryImage) {
        let fm = FileManager.default
        let image = volume.url.appendingPathComponent(Self.storageImageName)
        if !fm.fileExists(atPath: image.path) {
            try Self.createStorageImage(at: image, on: volume)
        }
        let mount = try Self.attachLibraryImage(image)
        let volumeMarker = mount.appendingPathComponent(Self.storageVolumeMarker)
        if !fm.fileExists(atPath: volumeMarker.path) {
            try Data(#"{"schemaVersion":1}"#.utf8).write(to: volumeMarker)
        }
        let folder = mount.appendingPathComponent(Self.storageLibraryName, isDirectory: true)
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        return (folder.resolvingSymlinksInPath(), LibraryImage(volumeID: volume.id, relativePath: Self.storageImageName))
    }

    static func createStorageImage(at image: URL, on volume: HostVolume, size: UInt64? = nil) throws {
        guard let capacity = size ?? storageImageCapacity(freeBytes: volume.freeBytes) else {
            throw LibraryImageError(code: "library_image_no_space",
                                    message: "This drive needs at least 20 GB of free space for Windows environments.")
        }
        // Interrupted bundles may contain data. Never infer ownership from a filename.
        let working = volume.url.appendingPathComponent("\(unfinishedImagePrefix)\(UUID().uuidString).sparsebundle")
        do {
            _ = try storageCommand("/usr/bin/hdiutil", [
                "create", "-plist", "-sectors", String(capacity / 512), "-type", "SPARSEBUNDLE",
                "-fs", "APFS", "-volname", storageVolumeName, working.path
            ], plist: true)
            try publishBundle(working, as: image)
        } catch {
            removeStaging(working)
            throw LibraryImageError(code: "library_image_create_failed",
                                    message: "macOS could not make the storage image on this drive. Check its free space and try again.")
        }
    }

    // hdiutil can create but fail to attach an image via a non-ASCII
    // exFAT path. Keep an ASCII link while mounted. All inventory and
    // identity checks continue to use the actual backing path.
    static func storageAlias(_ path: String) -> String {
        let key = SHA256.hash(data: Data(path.precomposedStringWithCanonicalMapping.utf8))
            .map { String(format: "%02x", $0) }.joined()
        return FileManager.default.temporaryDirectory.appendingPathComponent("exevery-\(key).sparsebundle").path
    }

    static func storageAttachPath(_ path: String) throws -> String {
        guard path.hasSuffix(".sparsebundle"), !path.utf8.allSatisfy({ $0 < 128 }) else { return path }
        let link = storageAlias(path)
        if symlink(path, link) != 0 {
            guard errno == EEXIST, try FileManager.default.destinationOfSymbolicLink(atPath: link) == path else {
                throw POSIXError(.EEXIST)
            }
        }
        return link
    }

    static func removeStorageAlias(_ path: String) {
        guard !path.utf8.allSatisfy({ $0 < 128 }) else { return }
        let link = storageAlias(path)
        if (try? FileManager.default.destinationOfSymbolicLink(atPath: link)) == path { _ = unlink(link) }
    }

    /// The image's volume, opening the image when it is not open already.
    static func attachLibraryImage(_ image: URL) throws -> URL {
        let path = storageCanonicalPath(image.path)
        let failure = LibraryImageError(code: "library_image_open_failed",
                                        message: "macOS could not open the storage image. Reconnect the drive and try again.")
        let images = try storageAttachedImages()
        if let mount = mountedLibraryImage(path, in: images) { return mount }
        // A drive unplugged with its image open leaves the image listed with no
        // volume, and macOS cannot open it again until that entry is cleared.
        clearOrphanedStorageImages(images)
        clearImageEntry(path)
        // Do not repeat attach on failure (it can ask for volume access).
        // Disk Arbitration may publish the mount after a successful attach.
        do {
            _ = try storageCommand("/usr/bin/hdiutil", ["attach", "-plist", "-noautoopen", try storageAttachPath(path)], plist: true)
        } catch { throw failure }
        guard let mount = try waitForLibraryMount(path) else { throw failure }
        librarySession.didOpen(path)
        return mount
    }

    static func waitForLibraryMount(_ path: String) throws -> URL? {
        for attempt in 0...16 {
            if attempt != 0 { Thread.sleep(forTimeInterval: 0.25) }
            if let mount = try mountedLibraryImage(path) { return mount }
        }
        return nil
    }

    static func detachBundle(_ url: URL, mount: URL) throws {
        _ = try storageCommand("/usr/bin/hdiutil", ["detach", mount.path])
        librarySession.didClose(storageCanonicalPath(url.path))
    }

    private static func clearImageEntry(_ path: String, lostHost: Bool = false) {
        guard let entry = (try? storageAttachedImages())?.first(where: { storageImagePath($0) == path }),
              lostHost || storageMountPaths(entry).isEmpty,
              let device = (entry["system-entities"] as? [[String: Any]])?.compactMap({ $0["dev-entry"] as? String })
                  .first(where: { $0.range(of: "^/dev/disk[0-9]+$", options: .regularExpression) != nil }) else { return }
        _ = try? storageCommand("/usr/bin/hdiutil", ["detach", "-force", device])
    }

    // A pulled drive can leave a helper alive across app restarts. When
    // exFAT reuses its device and file numbers, hdiutil tries to remount
    // that old device even if the new image has a different path.
    static func orphanedStorageDevice(_ entry: [String: Any], missing: (String) -> Bool) -> String? {
        guard entry["owner-uid"] as? Int == Int(getuid()),
              entry["image-type"] as? String == "sparse bundle disk image",
              let path = entry["image-path"] as? String, !path.utf8.contains(0),
              let entities = entry["system-entities"] as? [[String: Any]],
              entities.allSatisfy({ $0["mount-point"] == nil }),
              let disk = entities.first(where: { $0["content-hint"] as? String == "GUID_partition_scheme" }),
              let device = disk["dev-entry"] as? String,
              device.wholeMatch(of: #/\/dev\/disk[0-9]+/#) != nil else { return nil }
        let parts = path.split(separator: "/", omittingEmptySubsequences: false)
        guard parts.count == 4, parts[0].isEmpty, parts[1] == "Volumes",
              !parts[2].isEmpty, parts[2] != ".", parts[2] != "..", parts[3] == storageImageName,
              missing("/Volumes/" + parts[2]) else { return nil }
        return device
    }

    private static func clearOrphanedStorageImages(_ images: [[String: Any]]) {
        for image in images {
            let device = orphanedStorageDevice(image) { host in
                var info = stat()
                return lstat(host, &info) == -1 && errno == ENOENT
            }
            guard let device, let entities = image["system-entities"] as? [[String: Any]] else { continue }
            // Recheck the live mount table before detaching a previous session's device.
            let devices = Set(entities.compactMap { $0["dev-entry"] as? String })
            var mounts: UnsafeMutablePointer<statfs>?
            let count = Int(getmntinfo_r_np(&mounts, MNT_NOWAIT))
            guard let mounts, count > 0 else { continue }
            defer { free(mounts) }
            let inUse = UnsafeBufferPointer(start: mounts, count: count).contains { mount in
                withUnsafeBytes(of: mount.f_mntfromname) {
                    devices.contains(String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self))
                }
            }
            if !inUse { _ = try? storageCommand("/usr/bin/hdiutil", ["detach", device]) }
        }
    }

    /// Images this run opened whose drive has gone: nothing on them can be read
    /// any more, and macOS would keep their volumes on screen for a while.
    static func clearLostLibraryImages() {
        for path in librarySession.openedPaths where !FileManager.default.fileExists(atPath: path) {
            // A permission denial is not evidence that the drive was pulled.
            let host = URL(fileURLWithPath: path).deletingLastPathComponent().path
            var mounts: UnsafeMutablePointer<statfs>?
            let count = Int(getmntinfo_r_np(&mounts, MNT_NOWAIT))
            guard let mounts, count > 0 else { continue }
            defer { free(mounts) }
            let stillMounted = UnsafeBufferPointer(start: mounts, count: count).contains { mount in
                withUnsafeBytes(of: mount.f_mntonname) {
                    String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) == host
                }
            }
            guard !stillMounted else { continue }
            clearImageEntry(path, lostHost: true)
            librarySession.didClose(path)
        }
    }

    static func mountedLibraryImage(_ path: String) throws -> URL? {
        try mountedLibraryImage(path, in: storageAttachedImages())
    }

    private static func mountedLibraryImage(_ path: String, in images: [[String: Any]]) -> URL? {
        images.first { storageImagePath($0) == path }
            .flatMap { storageMountPaths($0).first }.map { URL(fileURLWithPath: $0) }
    }

    /// Finds a registered image on the drives connected now.
    static func locateLibraryImage(_ image: LibraryImage, in volumes: [HostVolume]) -> URL? {
        guard !image.relativePath.isEmpty, !image.relativePath.hasPrefix("/"),
              !image.relativePath.split(separator: "/").contains(".."),
              let volume = volumes.first(where: { $0.id != nil && $0.id == image.volumeID }) else { return nil }
        let url = volume.url.appendingPathComponent(image.relativePath)
        return FileManager.default.fileExists(atPath: url.path) ? url : nil
    }

    /// Opens a library's image if its drive is connected. Never while image
    /// maintenance has the image closed, and not after the user disconnected
    /// the library to take the drive away.
    func reopenLibraryImage(_ image: LibraryImage, id: UUID) -> Bool {
        guard !Self.librarySession.isReleased(id),
              !FileManager.default.fileExists(atPath: imageRecoveryURL.path),
              Self.storageImageGate.beginMutation() else { return false }
        defer { Self.storageImageGate.finishMutation() }
        guard let url = Self.locateLibraryImage(image, in: Self.externalHostVolumes()) else { return false }
        return (try? Self.attachLibraryImage(url)) != nil
    }

    /// The image a library already lives in, when it was connected by hand. Asked
    /// once per library and run: a library on a real APFS drive has none.
    static func discoverLibraryImage(id: UUID, mount: URL) -> LibraryImage? {
        librarySession.shouldExamine(id) ? backingLibraryImage(mount: mount) : nil
    }

    static func backingLibraryImage(mount: URL) -> LibraryImage? {
        let mountPath = storageCanonicalPath(mount.path)
        guard let path = (try? storageAttachedImages())?.first(where: { storageMountPaths($0).contains(mountPath) })
            .flatMap(storageImagePath),
              let host = hostVolume(containing: URL(fileURLWithPath: path), in: externalHostVolumes()),
              host.id != nil else { return nil }
        return LibraryImage(volumeID: host.id, relativePath: String(path.dropFirst(host.url.path.count + 1)))
    }

    /// The registered library a prefix path goes through
    /// (`…/prefix-libraries/<id>/library/<app>`).
    static func libraryID(ofPrefix path: String) -> UUID? {
        let parts = path.split(separator: "/")
        guard let index = parts.lastIndex(of: "prefix-libraries"), index + 1 < parts.count else { return nil }
        return UUID(uuidString: String(parts[index + 1]))
    }

    static func libraryImageReleased(_ id: UUID) -> Bool {
        librarySession.isReleased(id)
    }

    static func libraryImagesReclaimed(_ id: UUID) {
        librarySession.reclaim(id)
    }

    /// Closes a library's image so the drive it is on can be ejected: macOS
    /// refuses to eject a drive while an image on it is open.
    func closeLibraryImage(_ image: LibraryImage, id: UUID, name: String) throws {
        guard let url = Self.locateLibraryImage(image, in: Self.externalHostVolumes()),
              let mount = try Self.mountedLibraryImage(Self.storageCanonicalPath(url.path)) else {
            Self.librarySession.release(id)
            return
        }
        let busy = LibraryImageError(code: "storage_image_in_use",
                                     message: "Close Windows apps and files using \(name), then try again.")
        guard !storageOwnFilesUseMount(mount.path), !Self.storageWineUsesMount(mount.path) else { throw busy }
        do {
            _ = try Self.storageCommand("/usr/bin/hdiutil", ["detach", mount.path])
        } catch {
            throw busy
        }
        Self.librarySession.didClose(Self.storageCanonicalPath(url.path))
        Self.librarySession.release(id)
    }

    /// Only close images opened by this session. As for manual ejection, an
    /// unrelated Wine process may have hot-plugged the volume. Actual use
    /// still blocks the request and the system detach is never forced.
    public func closeOpenedLibraryImages() {
        for path in Self.librarySession.openedPaths {
            guard let mount = try? Self.mountedLibraryImage(path), !storageOwnFilesUseMount(mount.path),
                  !Self.storageWineUsesMount(mount.path) else { continue }
            if (try? Self.storageCommand("/usr/bin/hdiutil", ["detach", mount.path])) != nil {
                Self.librarySession.didClose(path)
            }
        }
    }
}
