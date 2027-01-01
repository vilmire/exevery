import Foundation
import Darwin
import IOKit.ps

/// A volume must not disappear while a bridge request is opening or modifying
/// an app. The operating system also refuses a non-forced eject if something
/// outside the bridge has the volume open.
final class ShellStorageImageGate: @unchecked Sendable {
    private let lock = NSLock()
    private var active = false
    private var mutations = 0
    private var terminating = false

    var isActive: Bool { lock.withLock { active } }

    func beginMaintenance() -> Bool {
        lock.withLock {
            guard !active, !terminating, mutations == 0 else { return false }
            active = true
            return true
        }
    }

    func finishMaintenance() { lock.withLock { active = false } }

    func beginMutation() -> Bool {
        lock.withLock {
            guard !active, !terminating else { return false }
            mutations += 1
            return true
        }
    }

    func finishMutation() { lock.withLock { mutations -= 1 } }

    func allowTermination() -> Bool {
        lock.withLock {
            guard !active else { return false }
            terminating = true
            return true
        }
    }
}

extension ShellHTTPBridge {
    static let storageImageGate = ShellStorageImageGate()
    public static func allowTerminationDuringStorageMaintenance() -> Bool {
        storageImageGate.allowTermination()
    }

    private struct ReviewedImage: Decodable, Hashable {
        let path: String
        let mountPath: String
        let identity: String
    }

    private static func reviewedImage(_ image: MountedImage) throws -> ReviewedImage {
        let file = try storageRecovery(path: image.path, mount: image.mount)
        let id = "\(file.fileSystem):\(file.fileNumber):\(image.device):\(image.readOnly)"
        return ReviewedImage(path: image.path, mountPath: image.mount, identity: id)
    }

    private struct ImageChange: Decodable {
        enum Operation: String, Decodable { case plan, resize, compact, reconnect }
        let operation: Operation
        let path: String
        let sizeBytes: UInt64?
        let approvedImages: [ReviewedImage]?
    }

    private struct ImageRecovery: Codable {
        let path: String
        let mountPath: String
        let volumeID: String?
        let fileSystem: UInt64
        let fileNumber: UInt64
        var readOnly: Bool?
        var children: [ImageRecovery]?
    }

    private struct MountedImage {
        let path: String
        let mount: String
        let device: String
        let readOnly: Bool
    }

    private struct ImageMaintenanceError: Error {
        let code: String
        let message: String
    }

    var imageRecoveryURL: URL {
        URL(fileURLWithPath: config.context.dataDirectory).appendingPathComponent("cache/storage-image-recovery.json")
    }

    private static let resizeIsAvailable =
        (try? storageCommand("/usr/sbin/diskutil", ["image", "resize", "--help"])) != nil

    private static let storageImageHostingExevery = ImageMaintenanceError(
        code: "storage_image_hosting_exevery",
        message: "Exevery is running from this image or keeps its settings here. Quit Exevery before changing this image."
    )

    func handleStorageImageMaintenanceStatus() -> ShellHTTPResponse {
        var response: [String: Any] = ["busy": Self.storageImageGate.isActive, "canResize": Self.resizeIsAvailable]
        if let attached = try? Self.storageAttachedImages() {
            let mounts = Set(attached.flatMap(Self.storageMountPaths).filter(storageOwnFilesUseMount))
            if !mounts.isEmpty {
                response["hostingExeveryMounts"] = mounts.sorted()
            }
        }
        if let recovery = try? readImageRecovery() {
            response["recovery"] = ["path": recovery.path, "mountPath": recovery.mountPath]
        }
        return jsonResponse(statusCode: 200, object: response)
    }

    func handleStorageImageMaintenance(body: Data?) -> ShellHTTPResponse {
        guard let body, let request = try? JSONDecoder().decode(ImageChange.self, from: body),
              request.path.hasPrefix("/") else {
            return errorResponse(statusCode: 400, code: "storage_image_request_invalid", message: "Choose a disk image and a valid operation.")
        }
        let path = Self.storageCanonicalPath(request.path)
        guard ["sparsebundle", "sparseimage"].contains(URL(fileURLWithPath: path).pathExtension.lowercased()) else {
            return errorResponse(statusCode: 400, code: "storage_image_request_invalid", message: "Choose a writable sparse disk image.")
        }
        guard Self.storageImageGate.beginMaintenance() else {
            return errorResponse(statusCode: 409, code: "storage_image_busy", message: "Wait for the current Exevery operation to finish.")
        }
        defer { Self.storageImageGate.finishMaintenance() }

        do {
            let recovery = try readImageRecovery()
            if request.operation == .reconnect {
                guard let recovery, recovery.path == path else {
                    throw ImageMaintenanceError(code: "storage_image_unavailable", message: "There is no disk image waiting to reconnect.")
                }
                try reconnectStorageTree(recovery)
                try FileManager.default.removeItem(at: imageRecoveryURL)
                return jsonResponse(statusCode: 200, object: ["ok": true])
            }
            guard recovery == nil else {
                throw ImageMaintenanceError(code: "storage_image_reconnect_required", message: "Reconnect the previous disk image before starting another operation.")
            }
            if request.operation == .plan {
                let mounted = try storageOperationImages(path: path)
                return jsonResponse(statusCode: 200, object: [
                    "ok": true,
                    "mountedImages": try ([mounted.root] + mounted.children).map {
                        let image = try Self.reviewedImage($0)
                        return ["path": image.path, "mountPath": image.mountPath, "identity": image.identity]
                    }
                ])
            }
            if request.operation == .resize {
                guard Self.resizeIsAvailable else {
                    throw ImageMaintenanceError(code: "storage_image_unsupported", message: "This macOS version does not support disk image resizing.")
                }
                guard let bytes = request.sizeBytes, bytes > 0, bytes <= UInt64(Int64.max) else {
                    throw ImageMaintenanceError(code: "storage_image_size_invalid", message: "Enter a valid image capacity.")
                }
            }
            return try changeStorageImage(path: path, request: request)
        } catch let error as ImageMaintenanceError {
            return errorResponse(statusCode: 409, code: error.code, message: error.message)
        } catch {
            return errorResponse(statusCode: 502, code: "storage_image_operation_failed", message: "The disk image operation could not be completed.")
        }
    }

    private func storageOperationImages(path: String) throws -> (root: MountedImage, children: [MountedImage]) {
        let report = handleStorageLocationsGet(refresh: false)
        guard report.statusCode == 200,
              let locations = (try JSONSerialization.jsonObject(with: report.body) as? [String: Any])?["locations"] as? [[String: Any]],
              locations.contains(where: { $0["category"] as? String == "disk-image" && $0["path"] as? String == path }) else {
            throw ImageMaintenanceError(code: "storage_image_unavailable", message: "Refresh storage and choose a connected Exevery disk image.")
        }

        let attached = try Self.storageAttachedImages()
        guard let image = attached.first(where: { Self.storageImagePath($0) == path }),
              image["writeable"] as? Bool == true, image["image-encrypted"] as? Bool == false,
              let entities = image["system-entities"] as? [[String: Any]],
              let whole = entities.first(where: { $0["content-hint"] as? String == "GUID_partition_scheme" })?["dev-entry"] as? String,
              whole.range(of: "^/dev/disk[0-9]+$", options: .regularExpression) != nil,
              let mount = Self.storageMountPaths(image).first, Self.storageMountPaths(image).count == 1 else {
            throw ImageMaintenanceError(code: "storage_image_unsupported", message: "Management requires a writable, unencrypted APFS disk image with one mounted volume.")
        }
        let diskInfo = try Self.storagePlist(try Self.storageCommand("/usr/sbin/diskutil", ["info", "-plist", mount], plist: true))
        guard diskInfo["FilesystemType"] as? String == "apfs", diskInfo["Encryption"] as? Bool == false,
              diskInfo["WritableVolume"] as? Bool == true else {
            throw ImageMaintenanceError(code: "storage_image_unsupported", message: "Management requires a writable, unencrypted APFS disk image with one mounted volume.")
        }
        guard !storageOwnFilesUseMount(mount) else {
            throw Self.storageImageHostingExevery
        }

        let root = MountedImage(path: path, mount: mount, device: whole, readOnly: false)
        var children: [MountedImage] = []
        var seen: Set<String> = [path]
        func collect(from parent: String) throws {
            for other in attached {
                guard let backing = Self.storageImagePath(other),
                      let nearestMount = attached.flatMap(Self.storageMountPaths)
                        .filter({ backing.hasPrefix($0 + "/") }).max(by: { $0.count < $1.count }),
                      nearestMount == parent else { continue }
                guard seen.insert(backing).inserted else {
                    throw ImageMaintenanceError(code: "storage_image_unavailable", message: "The mounted images changed. Refresh Storage and try again.")
                }
                let mounts = Self.storageMountPaths(other)
                guard mounts.count == 1, let childMount = mounts.first,
                      other["image-encrypted"] as? Bool == false,
                      let writeable = other["writeable"] as? Bool,
                      let members = other["system-entities"] as? [[String: Any]],
                      let device = members.compactMap({ $0["dev-entry"] as? String }).first(where: {
                          $0.range(of: "^/dev/disk[0-9]+$", options: .regularExpression) != nil
                      }) else {
                    throw ImageMaintenanceError(code: "storage_image_unsupported",
                        message: "Cannot automatically reconnect the nested image \(URL(fileURLWithPath: backing).lastPathComponent).")
                }
                guard !storageOwnFilesUseMount(childMount) else {
                    throw Self.storageImageHostingExevery
                }
                children.append(.init(path: backing, mount: childMount, device: device, readOnly: !writeable))
                try collect(from: childMount)
            }
        }
        try collect(from: mount)
        return (root, children)
    }

    private func changeStorageImage(path: String, request: ImageChange) throws -> ShellHTTPResponse {
        let mounted = try storageOperationImages(path: path)
        let affected = [mounted.root] + mounted.children
        let current = try affected.map(Self.reviewedImage)
        guard let reviewed = request.approvedImages, reviewed.count == current.count,
              Set(reviewed) == Set(current) else {
            throw ImageMaintenanceError(code: "storage_image_nested_open", message: "Confirm the images to disconnect and reconnect.")
        }
        let installInProgress = Self.customInstallDispatchLock.withLock { !Self.inFlightCustomInstallDispatches.isEmpty }
        if installInProgress {
            throw ImageMaintenanceError(code: "storage_image_in_use", message: "An installation is active. Wait for it to finish, then try again.")
        }
        if let busy = affected.first(where: { Self.storageWineUsesMount($0.mount) }) {
            throw ImageMaintenanceError(code: "storage_image_in_use",
                message: "Close apps and files using \(URL(fileURLWithPath: busy.mount).lastPathComponent), then try again.")
        }

        // hdiutil compact refuses battery power by default, so check before
        // unmounting anything. If power changes later, hdiutil's own check and the
        // normal reconnect path still apply.
        if request.operation == .compact,
           let sources = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
           let source = IOPSGetProvidingPowerSourceType(sources)?.takeUnretainedValue(),
           (source as String) == kIOPSBatteryPowerValue {
            throw ImageMaintenanceError(code: "storage_image_requires_power",
                message: "Connect your Mac to power before reclaiming space.")
        }

        var recovery = try Self.storageRecovery(path: path, mount: mounted.root.mount)
        recovery.children = try mounted.children.map { image in
            var record = try Self.storageRecovery(path: image.path, mount: image.mount)
            record.readOnly = image.readOnly
            return record
        }
        let before = Self.storageImageAllocatedBytes(path)
        try FileManager.default.createDirectory(at: imageRecoveryURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(recovery).write(to: imageRecoveryURL, options: .atomic)
        for image in affected.reversed() {
            do {
                let current = try Self.storageAttachedImages()
                guard current.contains(where: { candidate in
                    Self.storageImagePath(candidate) == image.path
                        && Self.storageMountPaths(candidate) == [image.mount]
                        && (candidate["system-entities"] as? [[String: Any]])?.contains { $0["dev-entry"] as? String == image.device } == true
                }) else {
                    throw ImageMaintenanceError(code: "storage_image_unavailable", message: "The mounted images changed.")
                }
                _ = try Self.storageCommand("/usr/bin/hdiutil", ["detach", image.device])
            } catch {
                do {
                    try reconnectStorageTree(recovery)
                    try FileManager.default.removeItem(at: imageRecoveryURL)
                } catch {
                    throw ImageMaintenanceError(code: "storage_image_reconnect_required",
                        message: "Reconnect the disk images from Storage before retrying.")
                }
                throw ImageMaintenanceError(code: "storage_image_in_use",
                    message: "Could not disconnect \(URL(fileURLWithPath: image.mount).lastPathComponent). Close apps or files using it and try again.")
            }
        }

        var failure: Error?
        do {
            if request.operation == .resize, let bytes = request.sizeBytes {
                let limits = try Self.storagePlist(try Self.storageCommand("/usr/sbin/diskutil", ["image", "resize", "--plist", path], plist: true))
                guard let minimum = (limits["min"] as? NSNumber)?.uint64Value,
                      let maximum = (limits["max"] as? NSNumber)?.uint64Value, bytes >= minimum, bytes <= maximum else {
                    throw ImageMaintenanceError(code: "storage_image_size_invalid", message: "The requested size is outside the image’s allowed range. Free more space inside the image or choose a larger size.")
                }
                _ = try Self.storageCommand("/usr/sbin/diskutil", ["image", "resize", "--size", String(bytes), path])
            } else {
                _ = try Self.storageCommand("/usr/bin/hdiutil", ["compact", path])
            }
        } catch {
            failure = error
        }
        let after = Self.storageImageAllocatedBytes(path)
        do {
            try reconnectStorageTree(recovery)
            try FileManager.default.removeItem(at: imageRecoveryURL)
        } catch {
            throw ImageMaintenanceError(code: "storage_image_reconnect_required", message: "The disk image needs to reconnect. Reconnect it in Storage before retrying the operation.")
        }
        if let failure { throw failure }
        var response: [String: Any] = ["ok": true]
        if let before, let after {
            response["reclaimedBytes"] = before > after ? before - after : 0
        }
        return jsonResponse(statusCode: 200, object: response)
    }

    private func readImageRecovery() throws -> ImageRecovery? {
        do {
            return try JSONDecoder().decode(ImageRecovery.self, from: Data(contentsOf: imageRecoveryURL))
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            return nil
        }
    }

    private func reconnectStorageTree(_ recovery: ImageRecovery) throws {
        try reconnectStorageImage(recovery)
        var firstError: Error?
        for child in recovery.children ?? [] {
            do {
                try reconnectStorageImage(child)
            } catch {
                if firstError == nil { firstError = error }
            }
        }
        if let firstError { throw firstError }
    }

    private func reconnectStorageImage(_ recovery: ImageRecovery) throws {
        let current = try Self.storageRecovery(path: recovery.path, mount: recovery.mountPath)
        let sameVolume = recovery.volumeID.map { current.volumeID == $0 } ?? (current.fileSystem == recovery.fileSystem)
        guard sameVolume, current.fileNumber == recovery.fileNumber else {
            throw ImageMaintenanceError(code: "storage_image_unavailable", message: "Reconnect the drive containing the original image, then try again.")
        }
        if try Self.storageImageMounted(recovery) { return }
        let active = try Self.storageAttachedImages()
        guard !active.contains(where: { Self.storageImagePath($0) == recovery.path || Self.storageMountPaths($0).contains(recovery.mountPath) }) else {
            throw ImageMaintenanceError(code: "storage_image_reconnect_required", message: "The original mount location is occupied. Eject the other volume and reconnect the image.")
        }
        var args = ["attach", "-plist", "-mountpoint", recovery.mountPath]
        if recovery.readOnly == true { args.append("-readonly") }
        args.append(try Self.storageAttachPath(recovery.path))
        _ = try Self.storageCommand("/usr/bin/hdiutil", args, plist: true)
        guard try Self.storageImageMounted(recovery) else {
            throw ImageMaintenanceError(code: "storage_image_reconnect_required", message: "The disk image could not be reconnected to its original location.")
        }
    }

    static func storageCanonicalPath(_ path: String) -> String {
        // Match the core's fs::canonicalize. Foundation rewrites /private/tmp
        // as /tmp and could make a tracked disk image disappear at maintenance.
        // A detached volume may not exist yet while reconnecting.
        guard !path.utf8.contains(0), let resolved = realpath(path, nil) else {
            return URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path
        }
        defer { free(resolved) }
        return String(cString: resolved)
    }

    func storageOwnFilesUseMount(_ mount: String) -> Bool {
        [Bundle.main.bundlePath, config.context.dataDirectory].contains { path in
            let canonical = Self.storageCanonicalPath(path)
            return canonical == mount || canonical.hasPrefix(mount + "/")
        }
    }

    static func storageImagePath(_ image: [String: Any]) -> String? {
        guard let path = image["image-path"] as? String, path.hasPrefix("/") else { return nil }
        if let target = try? FileManager.default.destinationOfSymbolicLink(atPath: path), target.hasPrefix("/"),
           storageAlias(target) == path {
            return storageCanonicalPath(target)
        }
        return storageCanonicalPath(path)
    }

    static func storageMountPaths(_ image: [String: Any]) -> [String] {
        (image["system-entities"] as? [[String: Any]] ?? []).compactMap { entry in
            (entry["mount-point"] as? String).map(storageCanonicalPath)
        }
    }

    private static func storageImageMounted(_ recovery: ImageRecovery) throws -> Bool {
        try storageAttachedImages().contains {
            storageImagePath($0) == recovery.path && storageMountPaths($0).contains(recovery.mountPath)
        }
    }

    // Wine mountmgr hot-plugs a letter for every new volume even in an
    // unrelated prefix. Ignore only a matching root + raw device pair for
    // a non-forced detach. Explicit mappings and active paths still block it.
    public static func storageRawDevice(_ mount: String) -> String? {
        var fs = statfs()
        guard statfs(mount, &fs) == 0 else { return nil }
        let source = withUnsafeBytes(of: &fs.f_mntfromname) {
            String(decoding: $0.prefix(while: { $0 != 0 }), as: UTF8.self)
        }
        guard source.hasPrefix("/dev/disk") else { return nil }
        return "/dev/r" + source.dropFirst(5)
    }

    public static func storagePassiveDrive(_ link: URL, mount: String, rawDevice: String?) -> Bool {
        let fm = FileManager.default
        let name = link.lastPathComponent
        guard let rawDevice, name.count == 2, let letter = name.first, ("d"..."y").contains(letter), name.last == ":",
              (try? fm.destinationOfSymbolicLink(atPath: link.path)) == mount,
              (try? fm.destinationOfSymbolicLink(atPath: link.path + ":")) == rawDevice else { return false }
        let prefix = link.deletingLastPathComponent().deletingLastPathComponent()
        // Per-instance drive_mounts can lack a named alias. The core marks
        // their letters in system.reg even for relocated prefixes. A reused
        // letter with an old raw-device link must remain protected.
        guard let registry = try? Data(contentsOf: prefix.appendingPathComponent("system.reg")) else { return false }
        // mountmgr can persist "floppy" while the removable volume is
        // attached and remove it again on eject. Exevery writes "hd" for
        // configured folders. Keep other or unrecognized values protected.
        if let key = registry.range(of: Data("\n\"\(name)\"=".utf8)),
           !registry[key.upperBound...].starts(with: "\"floppy\"\n".utf8) { return false }
        let volumes = prefix.appendingPathComponent("drive_c/Volumes")
        // Explicit mappings also create a named link, which may be renamed.
        guard fm.fileExists(atPath: volumes.path) else { return true }
        guard let aliases = try? fm.contentsOfDirectory(at: volumes, includingPropertiesForKeys: nil) else { return false }
        return !aliases.contains { storageCanonicalPath($0.path) == mount }
    }

    static func storageWineUsesMount(_ mount: String) -> Bool {
        func usesMount(_ path: String) -> Bool {
            let canonical = storageCanonicalPath(path)
            return canonical == mount || canonical.hasPrefix(mount + "/")
        }
        hostMetalSyncLock.lock()
        let starting = launchInFlightPrefixes
        hostMetalSyncLock.unlock()
        if starting.contains(where: usesMount) { return true }
        let rawDevice = storageRawDevice(mount)
        var inspected = Set<String>()
        return snapshotActiveWineProcesses(useCache: false).contains { process in
            if let cwd = process.cwd, usesMount(cwd) { return true }
            guard let prefix = process.prefix, inspected.insert(prefix).inserted else { return false }
            if usesMount(prefix) { return true }
            let drives = URL(fileURLWithPath: prefix).appendingPathComponent("dosdevices")
            let links = (try? FileManager.default.contentsOfDirectory(at: drives, includingPropertiesForKeys: nil)) ?? []
            return links.contains {
                usesMount($0.path) && !storagePassiveDrive($0, mount: mount, rawDevice: rawDevice)
            }
        }
    }

    private static func storageRecovery(path: String, mount: String) throws -> ImageRecovery {
        let attributes = try FileManager.default.attributesOfItem(atPath: path)
        guard let fileSystem = (attributes[.systemNumber] as? NSNumber)?.uint64Value,
              let fileNumber = (attributes[.systemFileNumber] as? NSNumber)?.uint64Value else {
            throw ImageMaintenanceError(code: "storage_image_unavailable", message: "Could not identify the disk image.")
        }
        let id = (try? URL(fileURLWithPath: path).resourceValues(forKeys: [.volumeUUIDStringKey]))?.volumeUUIDString
        return ImageRecovery(path: path, mountPath: mount, volumeID: id, fileSystem: fileSystem, fileNumber: fileNumber)
    }

    static func storageImageAllocatedBytes(_ path: String) -> UInt64? {
        let image = URL(fileURLWithPath: path)
        if image.pathExtension.lowercased() == "sparseimage" {
            return (try? image.resourceValues(forKeys: [.totalFileAllocatedSizeKey]))?.totalFileAllocatedSize.map(UInt64.init)
        }
        let files = try? FileManager.default.contentsOfDirectory(
            at: image.appendingPathComponent("bands"),
            includingPropertiesForKeys: [.totalFileAllocatedSizeKey]
        )
        return files?.reduce(into: UInt64(0)) { bytes, file in
            if let count = (try? file.resourceValues(forKeys: [.totalFileAllocatedSizeKey]))?.totalFileAllocatedSize {
                bytes += UInt64(count)
            }
        }
    }

    static func storageAttachedImages() throws -> [[String: Any]] {
        let result = try storagePlist(try storageCommand("/usr/bin/hdiutil", ["info", "-plist"], plist: true))
        return result["images"] as? [[String: Any]] ?? []
    }

    private static func storagePlist(_ data: Data) throws -> [String: Any] {
        guard let plist = try PropertyListSerialization.propertyList(from: data, options: [], format: nil) as? [String: Any] else {
            throw ImageMaintenanceError(code: "storage_image_operation_failed", message: "macOS did not return valid disk image information.")
        }
        return plist
    }

    static func storageCommand(_ executable: String, _ arguments: [String], plist: Bool = false) throws -> Data {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        process.standardInput = FileHandle.nullDevice
        let output = Pipe()
        process.standardOutput = output
        process.standardError = plist ? FileHandle.nullDevice : output
        try process.run()
        let data = output.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            throw ImageMaintenanceError(code: "storage_image_operation_failed", message: "macOS could not complete the disk image operation. Check the requested capacity, available drive space and power connection.")
        }
        return data
    }
}
