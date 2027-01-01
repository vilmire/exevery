import Foundation
import ExeveryDriveSupport
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    private static var externalVolumesRootOverride: URL? {
        #if DEBUG
        if let path = ProcessInfo.processInfo.environment["EXEVERY_EXTERNAL_VOLUMES_ROOT"], path.hasPrefix("/") {
            return URL(fileURLWithPath: path, isDirectory: true).standardizedFileURL
        }
        #endif
        return nil
    }

    public static func externalVolumesRootURL() -> URL {
        if let root = externalVolumesRootOverride { return root }
        return URL(fileURLWithPath: "/Volumes", isDirectory: true)
    }

    public static func isExcludedSystemOrDmgVolumeName(_ name: String) -> Bool {
        VolumePolicy.excluded(name)
    }

    public static func extractExternalVolumeRoot(_ rawPath: String) -> (volumeName: String, volumeRoot: String)? {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let volumesRoot = externalVolumesRootURL()
        let rootPrefix = volumesRoot.path.hasSuffix("/") ? volumesRoot.path : (volumesRoot.path + "/")
        let stdPath = (trimmed as NSString).standardizingPath
        let candidates = [trimmed, stdPath]
        for cand in candidates {
            if cand.hasPrefix(rootPrefix) {
                let after = String(cand.dropFirst(rootPrefix.count))
                if let firstComp = after.split(separator: "/").first {
                    let volName = String(firstComp).precomposedStringWithCanonicalMapping
                    if !isExcludedSystemOrDmgVolumeName(volName) {
                        let volRoot = volumesRoot.appendingPathComponent(volName, isDirectory: true).path
                        return (volumeName: volName, volumeRoot: volRoot)
                    }
                }
            } else if cand.hasPrefix("/Volumes/") {
                let after = String(cand.dropFirst("/Volumes/".count))
                if let firstComp = after.split(separator: "/").first {
                    let volName = String(firstComp).precomposedStringWithCanonicalMapping
                    if !isExcludedSystemOrDmgVolumeName(volName) {
                        return (volumeName: volName, volumeRoot: "/Volumes/\(volName)")
                    }
                }
            }
        }
        return nil
    }

    public static func isExternalVolumePath(_ rawPath: String) -> Bool {
        extractExternalVolumeRoot(rawPath) != nil
    }

    public static func isCrossDeviceOrExternal(srcURL: URL, dstURL: URL) -> Bool {
        if isExternalVolumePath(srcURL.path) {
            return true
        }
        var srcStat = stat()
        guard stat(srcURL.path, &srcStat) == 0 else {
            return false
        }
        var probeURL: URL? = dstURL
        while let cur = probeURL {
            var dstStat = stat()
            if stat(cur.path, &dstStat) == 0 {
                return srcStat.st_dev != dstStat.st_dev
            }
            let parent = cur.deletingLastPathComponent()
            if parent.path == cur.path { break }
            probeURL = parent
        }
        return false
    }

    public static func shouldSymlinkExternalGameAsset(at srcURL: URL, fileSize: UInt64) -> Bool {
        let ext = srcURL.pathExtension.lowercased()
        let mutableOrCodeExts: Set<String> = [
            "exe", "dll", "bat", "cmd", "msi", "asi", "flt", "m3d",
            "ini", "cfg", "sav", "opt", "json", "xml", "reg", "log",
            "txt", "toml", "yaml", "yml"
        ]
        if mutableOrCodeExts.contains(ext) {
            return false
        }
        if fileSize > 4 * 1024 * 1024 {
            return true
        }
        let archiveOrAssetExts: Set<String> = [
            "pak", "mpq", "xp3", "arc", "dat", "bin", "fld", "wlk", "pck", "upk",
            "assets", "rpa", "rgssad", "rgss2a", "rgss3a", "wolf", "nsa", "sar",
            "ogg", "wav", "mp3", "flac", "wmv", "avi", "bik", "bk2", "smk", "mp4",
            "mkv", "mov", "cas", "toc", "bundle", "ress", "resource", "ba2", "bsa",
            "vpk", "wad", "pk3", "pk4", "iso", "cue", "mdf", "mds", "img", "grp",
            "hog", "gob", "lod", "snd", "vid", "med", "pal", "chr", "map", "bgm"
        ]
        return archiveOrAssetExts.contains(ext)
    }

    @discardableResult
    public static func stageOrSymlinkPortableFile(from srcURL: URL, to dstURL: URL, crossOrExternal: Bool) -> Bool {
        let fm = FileManager.default
        let srcSize = ((try? fm.attributesOfItem(atPath: srcURL.path))?[.size] as? UInt64) ?? 0
        if crossOrExternal && shouldSymlinkExternalGameAsset(at: srcURL, fileSize: srcSize) {
            let parentURL = dstURL.deletingLastPathComponent()
            if !fm.fileExists(atPath: parentURL.path) {
                try? fm.createDirectory(at: parentURL, withIntermediateDirectories: true)
            }
            if fm.fileExists(atPath: dstURL.path) || ((try? fm.attributesOfItem(atPath: dstURL.path)) != nil) {
                try? fm.removeItem(at: dstURL)
            }
            let targetPath = srcURL.standardizedFileURL.resolvingSymlinksInPath().path
            do {
                try fm.createSymbolicLink(atPath: dstURL.path, withDestinationPath: targetPath)
                return true
            } catch {
                return cloneOrCopyFile(from: srcURL, to: dstURL)
            }
        }
        return cloneOrCopyFile(from: srcURL, to: dstURL)
    }

    public static func resolvedFileOrSymlinkTargetSize(at itemURL: URL) -> UInt64 {
        let fm = FileManager.default
        if let symTarget = try? fm.destinationOfSymbolicLink(atPath: itemURL.path) {
            let resolvedURL: URL
            if symTarget.hasPrefix("/") {
                resolvedURL = URL(fileURLWithPath: symTarget)
            } else {
                resolvedURL = itemURL.deletingLastPathComponent().appendingPathComponent(symTarget).standardizedFileURL
            }
            return ((try? fm.attributesOfItem(atPath: resolvedURL.path))?[.size] as? UInt64) ?? 0
        }
        return ((try? fm.attributesOfItem(atPath: itemURL.path))?[.size] as? UInt64) ?? 0
    }

    private static func installedExecutable(_ instance: URL, registrationID: String?) -> Bool {
        guard let data = try? Data(contentsOf: instance.appendingPathComponent("registrations.json")),
              let store = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let id = registrationID ?? (store["primary_registration_id"] as? String),
              let entries = store["registrations"] as? [[String: Any]],
              let raw = entries.first(where: { ($0["id"] as? String) == id })?["path"] as? String,
              raw.lowercased().hasSuffix(".exe") else { return false }
        let drive = URL(fileURLWithPath: hostMetalPrefixPath(instanceURL: instance)).appendingPathComponent("drive_c")
        let path = raw.replacingOccurrences(of: "\\", with: "/")
        let target: URL
        if path.lowercased().hasPrefix("c:/") {
            target = drive.appendingPathComponent(String(path.dropFirst(3)))
        } else {
            guard path.hasPrefix("/") else { return false }
            target = URL(fileURLWithPath: path)
        }
        let file = target.resolvingSymlinksInPath()
        return file.path.hasPrefix(drive.resolvingSymlinksInPath().path + "/")
            && (try? file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
    }

    public static func checkUnmountedExternalDriveForInstance(
        instanceURL: URL, registrationID: String? = nil, utility: Bool = false
    ) -> (volumeName: String, volumeRoot: String, sourcePath: String, message: String)? {
        let fm = FileManager.default
        var candidatePaths: [String] = []
        var installed: Bool?
        func needsSource(_ path: String) -> Bool {
            guard !utility, ["exe", "msi", "msix", "msu"].contains((path as NSString).pathExtension.lowercased()) else { return true }
            if installed == nil { installed = installedExecutable(instanceURL, registrationID: registrationID) }
            return installed != true
        }
        if !Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL),
               let rawSrc = try? String(contentsOf: instanceURL.appendingPathComponent("source-folder.txt"), encoding: .utf8) {
            let t = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty { candidatePaths.append(t) }
        }
        if let onbData = try? Data(contentsOf: instanceURL.appendingPathComponent("onboarding.json")),
           let onbObj = try? JSONSerialization.jsonObject(with: onbData) as? [String: Any] {
            if let pa = onbObj["primary_asset"] as? [String: Any],
               let sp = (pa["source_path"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
               !sp.isEmpty, needsSource(sp) {
                candidatePaths.append(sp)
            }
            if let ps = onbObj["plan_snapshot"] as? [String: Any],
               let psPa = ps["primary_asset"] as? [String: Any],
               let sp = (psPa["source_path"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
               !sp.isEmpty, needsSource(sp) {
                candidatePaths.append(sp)
            }
        }
        if let instData = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
           let instObj = try? JSONSerialization.jsonObject(with: instData) as? [String: Any] {
            for key in ["installer_path", "source_folder"] {
                if let val = (instObj[key] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !val.isEmpty,
                   key != "installer_path" || needsSource(val) {
                    candidatePaths.append(val)
                }
            }
            // A drive letter mapped onto an external volume needs it too.
            if let cfg = instObj["container_config"] as? [String: Any],
               let mounts = cfg["drive_mounts"] as? [[String: Any]] {
                for mount in mounts {
                    if let hp = (mount["host_path"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !hp.isEmpty {
                        candidatePaths.append(hp)
                    }
                }
            }
        }
        let primaryDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        if let entries = try? fm.contentsOfDirectory(atPath: primaryDir.path) {
            for entry in entries {
                let p = primaryDir.appendingPathComponent(entry).path
                if let symDest = try? fm.destinationOfSymbolicLink(atPath: p) {
                    candidatePaths.append(symDest)
                }
            }
        }

        for raw in candidatePaths {
            if let vol = extractExternalVolumeRoot(raw) {
                var isDir: ObjCBool = false
                if !fm.fileExists(atPath: vol.volumeRoot, isDirectory: &isDir) || !isDir.boolValue {
                    let msg = "The external drive (/Volumes/\(vol.volumeName)) is not connected. Connect it and try again."
                    return (volumeName: vol.volumeName, volumeRoot: vol.volumeRoot, sourcePath: raw, message: msg)
                }
            }
        }
        return nil
    }

    // MARK: - External Drive (/Volumes/*) Discovery, Connection & Wine Prefix Mounting

    public typealias PersistedExternalDriveRecord = ExternalDriveRecord

    func primaryExternalDrivesFileURL() -> URL {
        URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("external-drives.json", isDirectory: false)
    }

    static func globalAppSupportExternalDrivesFileURL() -> URL? {
        let home = FileManager.default.homeDirectoryForCurrentUser
        guard !home.path.isEmpty else { return nil }
        return ShellRuntimePaths.appFolder("external-drives.json")
    }

    private func withDriveTable<T>(_ edit: (inout [ExternalDriveRecord]) throws -> T) throws -> T {
        let primary = primaryExternalDrivesFileURL()
        let legacy = Self.externalVolumesRootOverride == nil
            ? Self.globalAppSupportExternalDrivesFileURL() : nil
        return try VolumePolicy.update(at: primary, fallback: legacy, edit: edit)
    }

    public func readPersistedExternalDrives() -> [PersistedExternalDriveRecord] {
        (try? withDriveTable { $0 }) ?? []
    }

    @discardableResult
    public func writePersistedExternalDrives(_ records: [PersistedExternalDriveRecord]) -> Bool {
        (try? withDriveTable { $0 = records }) != nil
    }

    public static func pinDiscoveredExternalDriveLetters(
        _ persisted: inout [PersistedExternalDriveRecord],
        detected: [(name: String, hostPath: String)],
        volumesRoot: URL
    ) -> Bool {
        VolumePolicy.pin(&persisted, detected: detected, root: volumesRoot)
    }

    private func driveError(_ error: Error) -> ShellHTTPResponse {
        switch error {
        case VolumePolicy.Issue.ambiguous:
            return errorResponse(statusCode: 409, code: "external_drive_ambiguous",
                                 message: "Refresh the drive list and select the exact folder.")
        case VolumePolicy.Issue.letterUnavailable:
            return errorResponse(statusCode: 409, code: "drive_letter_unavailable",
                                 message: "The drive letter is no longer available. Refresh the list and choose another letter.")
        case VolumePolicy.Issue.noLetter:
            return errorResponse(statusCode: 409, code: "external_drive_letters_full",
                                 message: "All drive letters are in use. Disconnect a folder first.")
        default:
            return errorResponse(statusCode: 500, code: "external_drive_settings_failed",
                                 message: "Could not read or save the drive settings.")
        }
    }

    public static func queryVolumeSpaceBytes(at path: String) -> (totalBytes: UInt64, freeBytes: UInt64) {
        let url = URL(fileURLWithPath: path, isDirectory: true)
        if let vals = try? url.resourceValues(forKeys: [
            .volumeTotalCapacityKey,
            .volumeAvailableCapacityForImportantUsageKey,
            .volumeAvailableCapacityKey
        ]) {
            let total = UInt64(max(0, vals.volumeTotalCapacity ?? 0))
            let availImportant = vals.volumeAvailableCapacityForImportantUsage.map { UInt64(max(0, $0)) }
            let availStd = vals.volumeAvailableCapacity.map { UInt64(max(0, $0)) }
            // An external exFAT drive reports 0 for "important usage" capacity,
            // so take whichever figure is larger.
            let free = max(availImportant ?? 0, availStd ?? 0)
            if total > 0 {
                return (totalBytes: total, freeBytes: free)
            }
        }
        var vfs = statvfs()
        if statvfs(path, &vfs) == 0 {
            let frsize = vfs.f_frsize > 0 ? UInt64(vfs.f_frsize) : UInt64(vfs.f_bsize)
            let total = UInt64(vfs.f_blocks) &* frsize
            let free = UInt64(vfs.f_bavail) &* frsize
            return (totalBytes: total, freeBytes: free)
        }
        return (totalBytes: 0, freeBytes: 0)
    }

    public static func discoverMountedExternalVolumes() -> [(name: String, hostPath: String, totalBytes: UInt64, freeBytes: UInt64)] {
        let fm = FileManager.default
        let volumesRoot = externalVolumesRootURL()
        guard let items = try? fm.contentsOfDirectory(
            at: volumesRoot,
            includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
            options: [.skipsHiddenFiles]
        ) else {
            return []
        }
        var results: [(name: String, hostPath: String, totalBytes: UInt64, freeBytes: UInt64)] = []
        for itemURL in items {
            let name = itemURL.lastPathComponent.precomposedStringWithCanonicalMapping
            if isExcludedSystemOrDmgVolumeName(name) {
                continue
            }
            if let symDest = try? fm.destinationOfSymbolicLink(atPath: itemURL.path),
               symDest == "/" {
                continue
            }
            let resolvedURL = itemURL.resolvingSymlinksInPath()
            if resolvedURL.path == "/" {
                continue
            }
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: itemURL.path, isDirectory: &isDir), isDir.boolValue else {
                continue
            }
            // Exevery's own storage holds Windows environments, not files for
            // them to open, so it is not given a drive letter.
            if fm.fileExists(atPath: itemURL.appendingPathComponent(storageVolumeMarker).path) {
                continue
            }
            if volumesRoot.path == "/Volumes", !VolumePolicy.isMounted(itemURL.path, in: volumesRoot.path) {
                continue
            }
            let space = queryVolumeSpaceBytes(at: itemURL.path)
            results.append((
                name: name,
                hostPath: itemURL.path.precomposedStringWithCanonicalMapping,
                totalBytes: space.totalBytes,
                freeBytes: space.freeBytes
            ))
        }
        results.sort { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        return results
    }

    // Atomic file replacement does not serialize read-modify-write transactions.
    // Drive sync and background font/service provisioning share these registry files.
    // Recursive because service provisioning also ensures Windows version metadata.
    static let prefixRegistryMutationLock = NSRecursiveLock()

    static func upsertWineDrivesRegistryInPrefix(
        prefixURL: URL,
        mountedLetters: [String],
        removedLetters: [String]
    ) {
        let fm = FileManager.default
        prefixRegistryMutationLock.lock()
        defer { prefixRegistryMutationLock.unlock() }
        guard let links = DriveLinks(prefixURL) else { return }
        var pairs: [(String, String)] = [("c", "hd"), ("d", "cdrom"), ("z", "hd")]
        let primaryDir = prefixURL.deletingLastPathComponent().appendingPathComponent("shared/primary-asset", isDirectory: true)
        if fm.fileExists(atPath: primaryDir.path) {
            pairs = [("c", "hd"), ("d", "hd"), ("z", "hd")]
        }
        for l in mountedLetters {
            let clean = l.trimmingCharacters(in: CharacterSet(charactersIn: ":")).lowercased()
            if !clean.isEmpty && !pairs.contains(where: { $0.0 == clean }) {
                pairs.append((clean, "hd"))
            }
        }

        links.updateRegistry(pairs, removing: removedLetters)
    }

    private func pinnedDrives() throws -> [ExternalDriveRecord] {
        let detected = Self.discoverMountedExternalVolumes().map { (name: $0.name, hostPath: $0.hostPath) }
        return try withDriveTable { records in
            VolumePolicy.pin(&records, detected: detected, root: Self.externalVolumesRootURL())
            return records
        }
    }

    private func checkedDriveStatuses() throws -> (drives: [[String: Any]], count: Int) {
        Self.externalDriveSyncLock.lock()
        defer { Self.externalDriveSyncLock.unlock() }
        let fm = FileManager.default
        let prefixes = drivePrefixes(instanceID: nil)
        var items: [[String: Any]] = []
        var linked = Set<URL>()
        for p in try pinnedDrives() {
            guard let assigned = VolumePolicy.letter(p.driveLetter) else { continue }
            var isDir: ObjCBool = false
            let existsOnDisk = fm.fileExists(atPath: p.hostPath, isDirectory: &isDir) && isDir.boolValue
            let space = existsOnDisk ? Self.queryVolumeSpaceBytes(at: p.hostPath) : (totalBytes: 0, freeBytes: 0)
            let isConnected = existsOnDisk && p.autoMount
            let isTopVolume = p.hostPath.hasPrefix(Self.externalVolumesRootURL().path + "/")
                && URL(fileURLWithPath: p.hostPath).deletingLastPathComponent().standardizedFileURL == Self.externalVolumesRootURL().standardizedFileURL
            let dl = assigned + ":"
            var mounted = 0
            if isConnected {
                for prefix in prefixes where prefix.maps(assigned.lowercased(), to: p.hostPath) {
                    linked.insert(prefix.url)
                    mounted += 1
                }
            }
            let failed = isConnected ? prefixes.count - mounted : 0
            items.append([
                "id": p.id,
                "name": p.name,
                "hostPath": p.hostPath,
                "host_path": p.hostPath,
                "driveLetter": dl,
                "drive_letter": dl,
                "connected": isConnected,
                "mounted": existsOnDisk,
                "autoMount": p.autoMount,
                "auto_mount": p.autoMount,
                "isCustomFolder": !isTopVolume,
                "is_custom_folder": !isTopVolume,
                "totalBytes": space.totalBytes,
                "total_bytes": space.totalBytes,
                "freeBytes": space.freeBytes,
                "free_bytes": space.freeBytes,
                "mountedContainerCount": mounted,
                "mounted_container_count": mounted,
                "failedContainerCount": failed,
                "failed_container_count": failed
            ])
        }

        return (items, linked.count)
    }

    private struct DrivePrefix {
        let url: URL
        let reserved: Set<String>

        func maps(_ letter: String, to path: String) -> Bool {
            let device = url.appendingPathComponent("dosdevices/\(letter):")
            return (try? FileManager.default.destinationOfSymbolicLink(atPath: device.path)) == path
        }
    }

    private func drivePrefixes(instanceID: String?) -> [DrivePrefix] {
        let fm = FileManager.default
        let instancesDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        let instanceDirectories: [URL]
        if let instanceID {
            guard let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
                return []
            }
            instanceDirectories = [directory]
        } else {
            instanceDirectories = (try? fm.contentsOfDirectory(
                at: instancesDir,
                includingPropertiesForKeys: [.isDirectoryKey],
                options: [.skipsHiddenFiles]
            )) ?? []
        }
        var prefixes: [URL: Set<String>] = [:]
        for directory in instanceDirectories {
            guard let instance = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory,
                                                               instanceID: directory.lastPathComponent) else { continue }
            let record = instance.appendingPathComponent("instance.json")
            let data = try? Data(contentsOf: record)
            let object = data.flatMap { jsonObject(in: $0) }
            // An unreadable record may contain both a prefix override and private mappings.
            if object == nil && fm.fileExists(atPath: record.path) { continue }
            let path = Self.hostMetalPrefixPath(instanceURL: instance, instance: object)
            let prefix = URL(fileURLWithPath: path, isDirectory: true)
            if !fm.fileExists(atPath: path), Self.isManagedPrefixLocation(prefix) || object == nil { continue }
            let config = object?["container_config"] as? [String: Any]
            let mounts = config?["drive_mounts"] as? [[String: Any]] ?? []
            let reserved = mounts.compactMap { ($0["letter"] as? String).flatMap(VolumePolicy.letter)?.lowercased() }
            prefixes[prefix, default: []].formUnion(reserved)
        }
        return prefixes.map { DrivePrefix(url: $0.key, reserved: $0.value) }
    }

    // A table edit and the corresponding symlink changes must stay in order.
    private static let externalDriveSyncLock = NSRecursiveLock()
    nonisolated(unsafe) private static var lastExternalDriveSync: (signature: String, count: Int)?

    @discardableResult
    public func syncExternalDrives(instanceID: String? = nil, removedLetters: [String] = [], removedNames: [String] = [], removedPaths: [String] = []) -> Int {
        Self.externalDriveSyncLock.lock()
        defer { Self.externalDriveSyncLock.unlock() }
        let fm = FileManager.default
        let prefixes = drivePrefixes(instanceID: instanceID)
        guard let records = try? pinnedDrives() else { return 0 }
        let activeDrives = records.filter { drive in
            var isDir: ObjCBool = false
            return drive.autoMount && VolumePolicy.letter(drive.driveLetter) != nil
                && fm.fileExists(atPath: drive.hostPath, isDirectory: &isDir) && isDir.boolValue
        }

        // Relinking every prefix and rewriting its system.reg takes seconds and
        // writes under running apps, so it is done only when the drives or the
        // prefixes have changed.
        let signature = (activeDrives.map { d in
            "\(d.driveLetter)=\(d.hostPath)=\(d.name)"
        }.sorted() + prefixes.map { $0.url.path + "=" + $0.reserved.sorted().joined() }.sorted()).joined(separator: "\n")
        if instanceID == nil, removedLetters.isEmpty, removedNames.isEmpty {
            if let last = Self.lastExternalDriveSync, last.signature == signature { return last.count }
        }

        var mountedContainers = 0
        for prefix in prefixes {
            let prefixURL = prefix.url
            guard let links = DriveLinks(prefixURL), links.base() else { continue }
            var detached: [String] = []
            for ((letter, name), path) in zip(zip(removedLetters, removedNames), removedPaths) {
                let bare = letter.trimmingCharacters(in: CharacterSet(charactersIn: ":")).lowercased()
                guard !prefix.reserved.contains(bare) else { continue }
                if links.disconnect(letter: bare, name: name, path: path) { detached.append(bare) }
            }

            var mountedLettersForPrefix: [String] = []
            for drv in activeDrives {
                guard let letter = VolumePolicy.letter(drv.driveLetter)?.lowercased(),
                      !prefix.reserved.contains(letter) else { continue }
                if links.mount(letter: letter, name: drv.name, path: drv.hostPath, records: records) {
                    mountedLettersForPrefix.append(letter)
                }
            }
            Self.upsertWineDrivesRegistryInPrefix(
                prefixURL: prefixURL,
                mountedLetters: mountedLettersForPrefix,
                removedLetters: detached
            )
            DispatchQueue.global(qos: .utility).async(group: Self.prefixFontWork) {
                Self.ensureCJKFonts(prefixURL: prefixURL)
            }
            mountedContainers += 1
        }
        if instanceID == nil {
            Self.lastExternalDriveSync = (signature, mountedContainers)
        }
        return mountedContainers
    }

    #if canImport(AppKit)
    @MainActor
    static func runVolumesDirectoryOpenPanel() -> ShellFileDialogResult {
        let panel = NSOpenPanel()
        panel.title = [
            "ko": "Windows에 표시할 폴더 선택",
            "ja": "Windows に表示するフォルダを選択",
            "zh-Hans": "选择要在 Windows 中显示的文件夹",
            "zh-Hant": "選擇要在 Windows 中顯示的檔案夾",
            "de": "Ordner für Windows auswählen",
            "fr": "Choisir un dossier à afficher dans Windows",
            "es": "Elige una carpeta para mostrar en Windows",
            "pt-BR": "Escolha uma pasta para mostrar no Windows",
            "ru": "Выберите папку для отображения в Windows",
        ][ShellShortcutLauncher.currentLocale()] ?? "Choose a folder to show in Windows"
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = false
        panel.resolvesAliases = true
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.directoryURL = URL(fileURLWithPath: "/Volumes", isDirectory: true)
        guard panel.runModal() == .OK, let url = panel.url else {
            return ShellFileDialogResult(path: nil, cancelled: true)
        }
        return ShellFileDialogResult(path: url.path, cancelled: false)
    }
    #endif

    func pickExternalDriveFolderInteractively() -> ShellFileDialogResult {
        if let fileDialogProvider {
            return fileDialogProvider.selectExternalDrivePath()
        }
        #if canImport(AppKit)
        if Thread.isMainThread {
            return MainActor.assumeIsolated {
                Self.runVolumesDirectoryOpenPanel()
            }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated {
                Self.runVolumesDirectoryOpenPanel()
            }
        }
        #else
        return ShellFileDialogResult(path: nil, cancelled: true)
        #endif
    }

    func handleRevealStorageImage(path: String) -> ShellHTTPResponse {
        let url = URL(fileURLWithPath: path).standardizedFileURL
        guard path.hasPrefix("/"),
              ["sparseimage", "sparsebundle"].contains(url.pathExtension.lowercased()),
              FileManager.default.fileExists(atPath: url.path) else {
            return errorResponse(statusCode: 404, code: "storage_image_unavailable", message: "The disk image is unavailable. Reconnect the drive and refresh storage.")
        }
        revealFileInFinder(url)
        return jsonResponse(statusCode: 200, object: ["ok": true])
    }

    func handleStorageLocationsGet(refresh: Bool) -> ShellHTTPResponse {
        var args = [
            "metrics", "storage-locations",
            "--data-dir", config.context.dataDirectory,
            "--runtime-cache-dir", config.context.runtimeCacheDirectory
        ]
        if Bundle.main.bundleURL.pathExtension == "app" {
            args += ["--app-bundle", Bundle.main.bundleURL.path]
        }
        if refresh { args.append("--refresh") }
        for (mount, backing) in Self.mountedSparseImages() {
            args += ["--image-mount", mount, backing]
        }
        return proxyExeveryCore(args: args, responseFormat: .json)
    }

    private static func mountedSparseImages() -> [(mount: String, backing: String)] {
        ((try? storageAttachedImages()) ?? []).flatMap { image -> [(String, String)] in
            guard let path = storageImagePath(image),
                  ["sparseimage", "sparsebundle"].contains(URL(fileURLWithPath: path).pathExtension.lowercased()),
                  let entities = image["system-entities"] as? [[String: Any]] else { return [] }
            return entities.compactMap { entry in
                (entry["mount-point"] as? String).map { ($0, path) }
            }
        }
    }

    func handleStorageVolumesGet() -> ShellHTTPResponse {
        let homeURL = URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        let mounted = FileManager.default.mountedVolumeURLs(
            includingResourceValuesForKeys: nil,
            options: [.skipHiddenVolumes]
        ) ?? []
        let external = mounted.filter { url in
            url.deletingLastPathComponent().path == "/Volumes"
                && !Self.isExcludedSystemOrDmgVolumeName(url.lastPathComponent)
        }.sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }

        var seen: Set<String> = []
        var volumes: [[String: Any]] = []
        for (url, isMac) in [(homeURL, true)] + external.map({ ($0, false) }) {
            var stats = statfs()
            guard statfs(url.path, &stats) == 0, stats.f_blocks > 0, stats.f_bsize > 0 else { continue }
            let mount = withUnsafeBytes(of: &stats.f_mntonname) { bytes in
                String(decoding: bytes.prefix(while: { $0 != 0 }), as: UTF8.self)
            }
            // An unplugged drive can leave a directory. Only count actual mount roots.
            guard isMac || mount == url.path, seen.insert(mount).inserted else { continue }
            let blockBytes = UInt64(stats.f_bsize)
            let (totalBytes, overflow) = stats.f_blocks.multipliedReportingOverflow(by: blockBytes)
            guard !overflow else { continue }
            // Count free filesystem blocks without adding an estimate for purgeable space.
            let freeBytes = min(stats.f_bfree, stats.f_blocks) * blockBytes
            volumes.append([
                "id": isMac ? "mac" : mount,
                "mountPath": mount,
                "name": isMac ? "Mac" : url.lastPathComponent,
                "totalBytes": totalBytes,
                "freeBytes": freeBytes
            ])
        }
        return jsonResponse(statusCode: 200, object: ["volumes": volumes])
    }

    func handleExternalDrivesGet(reconnect: UUID? = nil) -> ShellHTTPResponse {
        let prefixLibraries: [[String: Any]]
        do { prefixLibraries = try refreshPrefixLibraries(reconnect: reconnect) }
        catch { return driveError(error) }
        let (drives, mountedContainers): ([[String: Any]], Int)
        do { (drives, mountedContainers) = try checkedDriveStatuses() }
        catch { return driveError(error) }
        let macStorage = Self.queryVolumeSpaceBytes(at: NSHomeDirectory())
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "drives": drives,
            "macStorage": ["totalBytes": macStorage.totalBytes, "freeBytes": macStorage.freeBytes],
            "prefixLibraries": prefixLibraries,
            "storageHosts": Self.storageHosts(),
            "externalDrives": drives,
            "external_drives": drives,
            "mountedContainerCount": mountedContainers,
            "mounted_container_count": mountedContainers
        ])
    }

    func handleExternalDriveConnect(body: Data?) -> ShellHTTPResponse {
        let object = jsonObject(in: body) ?? [:]
        let pickFolder = (object["pickFolder"] as? Bool) ?? (object["pick_folder"] as? Bool) ?? false
        var rawHostPath = trimmedString("hostPath", in: object) ?? trimmedString("host_path", in: object) ?? trimmedString("path", in: object)
        let requestedLetter = trimmedString("driveLetter", in: object) ?? trimmedString("drive_letter", in: object) ?? trimmedString("letter", in: object)
        let customName = trimmedString("name", in: object) ?? trimmedString("label", in: object)

        if pickFolder || (rawHostPath ?? "").isEmpty {
            let picked = pickExternalDriveFolderInteractively()
            if picked.cancelled || (picked.path ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                let (drives, mountedContainers) = (try? checkedDriveStatuses()) ?? ([], 0)
                return jsonResponse(statusCode: 200, object: [
                    "ok": true,
                    "cancelled": true,
                    "drives": drives,
                    "externalDrives": drives,
                    "mountedContainerCount": mountedContainers
                ])
            }
            rawHostPath = picked.path
        }

        guard let targetRaw = rawHostPath?.trimmingCharacters(in: .whitespacesAndNewlines), !targetRaw.isEmpty else {
            return errorResponse(statusCode: 400, code: "missing_host_path", message: "Specify the path of the external drive to connect (hostPath).")
        }

        let targetURL = URL(fileURLWithPath: targetRaw).standardizedFileURL
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: targetURL.path, isDirectory: &isDir), isDir.boolValue else {
            return errorResponse(
                statusCode: 404,
                code: "external_drive_not_found",
                message: "External drive path not found: \(targetRaw)"
            )
        }

        let cleanHostPath = targetURL.path.precomposedStringWithCanonicalMapping
        Self.externalDriveSyncLock.lock()
        defer { Self.externalDriveSyncLock.unlock() }
        let record: ExternalDriveRecord
        do {
            record = try withDriveTable { records in
                try VolumePolicy.connect(&records, path: cleanHostPath, name: customName, requested: requestedLetter)
            }
        } catch { return driveError(error) }
        let assignedLetter = record.driveLetter

        Self.lastExternalDriveSync = nil
        syncExternalDrives()
        let drives: [[String: Any]]
        do { drives = try checkedDriveStatuses().drives }
        catch { return driveError(error) }
        guard let connectedItem = drives.first(where: {
            ($0["hostPath"] as? String) == cleanHostPath && ($0["driveLetter"] as? String) == assignedLetter
        }) else { return driveError(VolumePolicy.Issue.letterUnavailable) }
        let mountedContainers = connectedItem["mountedContainerCount"] as? Int ?? 0

        eventHub.publish(type: "drives.changed", payload: [
            "reason": "external-drive-connect",
            "driveLetter": assignedLetter,
            "hostPath": cleanHostPath
        ])
        eventHub.publish(type: "instances.changed", payload: [
            "reason": "external-drive-connect",
            "target": assignedLetter
        ])

        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "drive": connectedItem,
            "connectedDrive": connectedItem,
            "drives": drives,
            "externalDrives": drives,
            "external_drives": drives,
            "mountedContainerCount": mountedContainers,
            "mounted_container_count": mountedContainers
        ])
    }

    func handleExternalDriveDisconnect(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        let rawID = trimmedString("id", in: object)
        let rawHostPath = trimmedString("hostPath", in: object) ?? trimmedString("host_path", in: object) ?? trimmedString("path", in: object)
        let rawLetter = trimmedString("driveLetter", in: object) ?? trimmedString("drive_letter", in: object) ?? trimmedString("letter", in: object)

        if rawID == nil && rawHostPath == nil && rawLetter == nil {
            return errorResponse(
                statusCode: 400,
                code: "missing_required_field",
                message: "Missing required field: id, hostPath, or driveLetter."
            )
        }

        Self.externalDriveSyncLock.lock()
        defer { Self.externalDriveSyncLock.unlock() }
        let removed: ExternalDriveRecord
        do {
            removed = try withDriveTable { records in
                try VolumePolicy.disconnect(&records, id: rawID, path: rawHostPath, drive: rawLetter,
                                            root: Self.externalVolumesRootURL())
            }
        } catch { return driveError(error) }
        let removedLetters = VolumePolicy.letter(removed.driveLetter).map { [$0.lowercased()] } ?? []
        syncExternalDrives(
            removedLetters: removedLetters,
            removedNames: [removed.name],
            removedPaths: [removed.hostPath]
        )
        let (drives, mountedContainers): ([[String: Any]], Int)
        do { (drives, mountedContainers) = try checkedDriveStatuses() }
        catch { return driveError(error) }

        eventHub.publish(type: "drives.changed", payload: [
            "reason": "external-drive-disconnect",
            "removedLetters": removedLetters
        ])
        eventHub.publish(type: "instances.changed", payload: [
            "reason": "external-drive-disconnect"
        ])

        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "removedLetters": removedLetters,
            "drives": drives,
            "externalDrives": drives,
            "external_drives": drives,
            "mountedContainerCount": mountedContainers,
            "mounted_container_count": mountedContainers
        ])
    }
}
