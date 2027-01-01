import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    /// Finds .exe and .lnk launch targets in a freshly installed instance's
    /// prefix, for the step that asks what to open. Returns about 50 at most, the
    /// likeliest first, without installers and redistributables.
    func handleLaunchCandidates(instanceID: String, library: Bool = false, captureBaseline: Bool = false) -> ShellHTTPResponse {
        let trimmed = instanceID.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.contains("/"), !trimmed.contains("..") else {
            return errorResponse(statusCode: 400, code: "invalid_instance_id", message: "Invalid instance id.")
        }
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: trimmed) else {
            return invalidInstanceIDResponse()
        }

        var scan = InstallInventory.Snapshot()
        defer {
            if captureBaseline { installInventory.save(scan, for:trimmed) }
        }
        // An app added as a folder is in `<instance>/shared/primary-asset/`,
        // outside the prefix, where the drive_c scan below cannot find it. Its
        // entrypoint is known from onboarding.json.
        var folderCandidates: [(name: String, windows: String, host: String, kind: String, dir: String, depth: Int, sourceRank: Int, looksLikeStub: Bool)] = []
        let primaryAssetRoot = instanceURL
            .appendingPathComponent("shared", isDirectory: true)
            .appendingPathComponent("primary-asset", isDirectory: true)
        var seenGuestPaths = Set<String>()
        if let entrypoint = folderPrimaryAssetEntrypoint(instanceURL: instanceURL) {
            let normalizedEntrypoint = entrypoint.precomposedStringWithCanonicalMapping
            let guestPath = Self.folderAppPath(instanceID: trimmed, relative: normalizedEntrypoint)
            seenGuestPaths.insert(guestPath)
            let hostPath = primaryAssetRoot.appendingPathComponent(normalizedEntrypoint).path
            let entrypointURL = URL(fileURLWithPath: normalizedEntrypoint)
            folderCandidates.append((
                name: entrypointURL.lastPathComponent,
                windows: guestPath,
                host: hostPath,
                kind: "exe",
                dir: entrypointURL.deletingLastPathComponent().lastPathComponent,
                depth: 0,
                sourceRank: -2,
                looksLikeStub: false
            ))
        }
        let resolvedPrimaryRoot = primaryAssetRoot.resolvingSymlinksInPath()
        if FileManager.default.fileExists(atPath: resolvedPrimaryRoot.path),
           let enumerator = FileManager.default.enumerator(
               at: resolvedPrimaryRoot,
               includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey],
               options: [.skipsHiddenFiles]
           ) {
            let rootCount = resolvedPrimaryRoot.pathComponents.count
            while let rawNext = enumerator.nextObject() as? URL {
                let next = rawNext.resolvingSymlinksInPath()
                let depth = next.pathComponents.count - rootCount
                if depth > 4 {
                    enumerator.skipDescendants()
                    continue
                }
                let ext = next.pathExtension.lowercased()
                guard ["exe", "bat", "cmd", "msi"].contains(ext) else { continue }
                let rel = next.pathComponents.dropFirst(rootCount).joined(separator: "/").precomposedStringWithCanonicalMapping
                let guestPath = Self.folderAppPath(instanceID: trimmed, relative: rel)
                guard !seenGuestPaths.contains(guestPath) else { continue }
                seenGuestPaths.insert(guestPath)
                let lower = next.lastPathComponent.lowercased()
                folderCandidates.append((
                    name: next.lastPathComponent.precomposedStringWithCanonicalMapping,
                    windows: guestPath,
                    host: primaryAssetRoot.appendingPathComponent(rel).path,
                    kind: ext == "exe" ? "exe" : ext,
                    dir: next.deletingLastPathComponent().lastPathComponent.precomposedStringWithCanonicalMapping,
                    depth: depth,
                    sourceRank: -1,
                    looksLikeStub: launchCandidateLooksLikeStub(lower)
                ))
            }
        }

        let prefixURL = URL(fileURLWithPath: Self.hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: prefixURL.path, isDirectory: &isDir), isDir.boolValue else {
            return launchCandidatesResponse(launchCandidatePayload(folderCandidates))
        }
        let driveC = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
        guard FileManager.default.fileExists(atPath: driveC.path) else {
            // The prefix has no drive_c yet, as when an install stopped early:
            // an empty list, not a 404.
            return launchCandidatesResponse(launchCandidatePayload(folderCandidates))
        }

        // Why a candidate is there. A Start Menu shortcut is what a Windows user
        // would open, so it is the strongest sign of the app itself; an .exe in
        // Program Files may be a stub, a helper or a redistributable.
        let startMenuRank = 0
        let desktopRank = 1
        let programFilesRank = 2
        let commonRoots: [(url: URL, sourceRank: Int)] = [
            (driveC.appendingPathComponent("ProgramData/Microsoft/Windows/Start Menu/Programs", isDirectory: true), startMenuRank),
            (driveC.appendingPathComponent("Program Files", isDirectory: true), programFilesRank),
            (driveC.appendingPathComponent("Program Files (x86)", isDirectory: true), programFilesRank),
        ]
        let userDirs = ((try? FileManager.default.contentsOfDirectory(
            at: driveC.appendingPathComponent("users", isDirectory: true),
            includingPropertiesForKeys: nil
        )) ?? []).filter { url in
            if let attrs = try? FileManager.default.attributesOfItem(atPath: url.path),
               (attrs[.type] as? FileAttributeType) == .typeSymbolicLink {
                return false
            }
            return true
        }
        let userRoots: [(url: URL, sourceRank: Int)] = userDirs.flatMap { user -> [(url: URL, sourceRank: Int)] in
            [
                (user.appendingPathComponent("Desktop", isDirectory: true), desktopRank),
                (user
                    .appendingPathComponent("AppData", isDirectory: true)
                    .appendingPathComponent("Roaming", isDirectory: true)
                    .appendingPathComponent("Microsoft", isDirectory: true)
                    .appendingPathComponent("Windows", isDirectory: true)
                    .appendingPathComponent("Start Menu", isDirectory: true)
                    .appendingPathComponent("Programs", isDirectory: true), startMenuRank),
                (user.appendingPathComponent("AppData/Local/Programs", isDirectory: true), programFilesRank),
            ]
        }
        // Libraries can live directly under C: or several levels below
        // Program Files. Never walk system directories or mounted drives.
        var extraRoots: [(url: URL, sourceRank: Int)] = []
        if library {
            let reserved = ["windows", "users", "program files", "program files (x86)", "programdata", "system volume information"]
            let children = (try? FileManager.default.contentsOfDirectory(
                at: driveC, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey], options: [.skipsHiddenFiles]
            )) ?? []
            for child in children.sorted(by: { $0.path < $1.path }) where extraRoots.count < 64 {
                guard !reserved.contains(child.lastPathComponent.lowercased()),
                      let attrs = try? child.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                      attrs.isDirectory == true, attrs.isSymbolicLink != true else { continue }
                extraRoots.append((child, programFilesRank))
            }
        }
        // Some shared launchers install under ProgramData without a shortcut.
        // Search vendor folders last so their caches cannot crowd out ordinary installs.
        if library {
            let shared = driveC.appendingPathComponent("ProgramData", isDirectory: true)
            let excluded = ["microsoft", "package cache", "packagecache", "packages", "application data"]
            if (try? shared.resourceValues(forKeys:[.isSymbolicLinkKey]).isSymbolicLink) == false {
                let children = (try? FileManager.default.contentsOfDirectory(at:shared,
                    includingPropertiesForKeys:[.isDirectoryKey, .isSymbolicLinkKey], options:[.skipsHiddenFiles])) ?? []
                for child in children.sorted(by: { $0.path < $1.path }).prefix(64) {
                    guard !excluded.contains(child.lastPathComponent.lowercased()),
                          let attrs = try? child.resourceValues(forKeys:[.isDirectoryKey, .isSymbolicLinkKey]),
                          attrs.isDirectory == true, attrs.isSymbolicLink != true else { continue }
                    extraRoots.append((child, programFilesRank + 1))
                }
            }
        }
        // Per-user installers may live outside Local/Programs. Search these
        // last, without crawling caches or following user directory links.
        if library {
            for user in userDirs {
                let local = user.appendingPathComponent("AppData/Local", isDirectory:true)
                guard local.resolvingSymlinksInPath().pathComponents.starts(with:driveC.resolvingSymlinksInPath().pathComponents),
                      let children = try? FileManager.default.contentsOfDirectory(at:local,
                        includingPropertiesForKeys:[.isDirectoryKey,.isSymbolicLinkKey],options:[.skipsHiddenFiles]) else { continue }
                let excluded = ["programs","microsoft","temp","packages","application data","cache","crashdumps"]
                for child in children.sorted(by:{ $0.path < $1.path }).prefix(64) {
                    guard !excluded.contains(child.lastPathComponent.lowercased()),
                          let attrs = try? child.resourceValues(forKeys:[.isDirectoryKey,.isSymbolicLinkKey]),
                          attrs.isDirectory == true, attrs.isSymbolicLink != true else { continue }
                    extraRoots.append((child,programFilesRank))
                }
            }
        }
        let allRoots = (commonRoots + userRoots + extraRoots).sorted { $0.sourceRank < $1.sourceRank }

        let before = library && !captureBaseline ? installInventory.before(trimmed) : nil
        var linked = [String:String]()
        var collected = folderCandidates
        var remaining = 32000
        let maxDepth = library ? 12 : 4
        let maxEntries = 500
        let driveCComponents = driveC.resolvingSymlinksInPath().pathComponents

        for (root, sourceRank) in allRoots {
            guard FileManager.default.fileExists(atPath: root.path) else { continue }
            let rootComponents = root.resolvingSymlinksInPath().pathComponents
            if library && !rootComponents.starts(with: driveCComponents) { continue }
            let rootDepth = rootComponents.count
            guard let enumerator = FileManager.default.enumerator(
                at: root,
                includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey],
                options: [.skipsHiddenFiles]
            ) else { continue }
            while let next = enumerator.nextObject() as? URL {
                if collected.count >= maxEntries { break }
                if library {
                    guard remaining > 0 else { break }
                    remaining -= 1
                    if enumerator.level > maxDepth { enumerator.skipDescendants(); continue }
                    guard ["exe", "lnk"].contains(next.pathExtension.lowercased()),
                          let attrs = try? next.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]),
                          attrs.isRegularFile == true, attrs.isSymbolicLink != true else { continue }
                }
                // Foundation's enumerator may insert /private for /var and
                // /tmp, so use the same path spelling on both sides.
                let components = next.resolvingSymlinksInPath().pathComponents
                guard components.starts(with: driveCComponents) else { continue }
                let depth = components.count - rootDepth
                if depth > maxDepth {
                    enumerator.skipDescendants()
                    continue
                }
                let ext = next.pathExtension.lowercased()
                let kind: String
                if ext == "exe" {
                    kind = "exe"
                } else if ext == "lnk" {
                    kind = "lnk"
                } else {
                    continue
                }
                let lower = next.lastPathComponent.lowercased()
                if launchCandidateIsNoise(lower, fullPath: next.path) {
                    continue
                }
                // The Windows path: `C:` in place of the host's drive_c, with
                // forward slashes.
                let relComponents = components.dropFirst(driveCComponents.count)
                var windows = "C:/" + relComponents.joined(separator: "/")
                var host = next.path
                let directory = next.deletingLastPathComponent().lastPathComponent
                // A shortcut stands for the program it opens, which may be on
                // another drive (E:\Games\...).
                if kind == "lnk" {
                    guard let target = Self.shortcutTargetPath(of: next),
                          target.lowercased().hasSuffix(".exe") else { continue }
                    let targetName = (target.replacingOccurrences(of: "\\", with: "/") as NSString).lastPathComponent.lowercased()
                    if launchCandidateIsNoise(targetName, fullPath: target.replacingOccurrences(of: "\\", with: "/")) { continue }
                    windows = target.replacingOccurrences(of: "\\", with: "/")
                    if let resolved = Self.hostPath(forWindowsPath: windows, driveC: driveC) { host = resolved }
                    if library && sourceRank <= desktopRank {
                        let key = "link/" + relComponents.joined(separator:"/")
                        if let stamp = InstallInventory.Stamp(next.path) {
                            scan.files[key] = stamp
                            if let before, before.change(key, now:stamp) == "created" || before.change(key, now:stamp) == "replaced" {
                                if sourceRank == startMenuRank || linked[windows] == nil {
                                    linked[windows] = sourceRank == startMenuRank ? "start_menu" : "desktop"
                                }
                            }
                        } else { scan.complete = false }
                    }
                }
                collected.append((
                    name: next.lastPathComponent,
                    windows: windows,
                    host: host,
                    kind: kind,
                    dir: directory,
                    depth: depth,
                    sourceRank: sourceRank,
                    looksLikeStub: launchCandidateLooksLikeStub(lower)
                ))
            }
            if collected.count >= maxEntries { break }
        }
        var changes = [String:String]()
        if library && (captureBaseline || before != nil) {
            scan.complete = scan.complete && remaining > 0 && collected.count < maxEntries
            for entry in collected where entry.kind == "exe" && entry.windows.hasPrefix("C:/") {
                guard let stamp = InstallInventory.Stamp(entry.host) else { scan.complete = false; continue }
                scan.files[entry.windows] = stamp
            }
            if let before {
                for (path, stamp) in scan.files {
                    changes[path] = before.change(path, now:stamp)
                    if linked[path] == nil && before.executed(path,now:stamp) { linked[path] = "process" }
                }
            }
        }
        // Start Menu shortcut, then Desktop shortcut, then other programs.
        // Within each: launcher stubs last, then the shorter path, then the name.
        collected.sort { lhs, rhs in
            if lhs.sourceRank != rhs.sourceRank { return lhs.sourceRank < rhs.sourceRank }
            if lhs.looksLikeStub != rhs.looksLikeStub { return !lhs.looksLikeStub }
            if lhs.depth != rhs.depth { return lhs.depth < rhs.depth }
            if lhs.kind != rhs.kind { return lhs.kind == "exe" }
            return lhs.name.localizedCaseInsensitiveCompare(rhs.name) == .orderedAscending
        }
        let limit = library ? 256 : 50
        var payload = launchCandidatePayload(collected, limit:limit)
        if let before {
            let complete = scan.complete && before.complete && collected.count <= limit
            for i in payload.indices {
                let entry = collected[i]
                if entry.kind == "exe" && entry.windows.hasPrefix("C:/") {
                    let change = complete ? (changes[entry.windows] ?? "unknown") : "unknown"
                    payload[i]["install_change"] = change
                    if ["created","modified","replaced"].contains(change), let source = linked[entry.windows] {
                        payload[i]["install_evidence"] = source
                    }
                }
            }
        }
        return launchCandidatesResponse(payload)
    }

    func launchCandidatePayload(
        _ entries: [(name: String, windows: String, host: String, kind: String, dir: String, depth: Int, sourceRank: Int, looksLikeStub: Bool)],
        limit: Int = 50
    ) -> [[String: Any]] {
        Array(entries.prefix(limit)).map { entry in
            [
                "name": entry.name,
                // For an app added as a folder this is its `folderAppPath`,
                // which register-launch-target takes unchanged.
                "windows_path": entry.windows,
                "host_path": entry.host,
                "kind": entry.kind,
                "directory": entry.dir,
                "shortcut_origin": entry.kind == "lnk" && entry.sourceRank < 2
                    ? (entry.sourceRank == 0 ? "start_menu" : "desktop") : "other"
            ]
        }
    }

    /// The entrypoint, relative to `shared/primary-asset/`, of an app that was
    /// added as a folder, from `<instance>/onboarding.json`. Nil for any other
    /// kind of app, or when that file is missing or malformed.
    func folderPrimaryAssetEntrypoint(instanceURL: URL, allowDirectoryScan: Bool = true) -> String? {
        let primaryDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        let fm = FileManager.default
        func candidateIsValid(_ raw: String) -> String? {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return nil }
            let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")
            let rel: String
            if let r = normalized.range(of: "shared/primary-asset/") {
                rel = String(normalized[r.upperBound...]).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            } else if normalized.lowercased().hasPrefix("d:/") {
                rel = String(normalized.dropFirst(3)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            } else if !normalized.hasPrefix("/") {
                rel = normalized
            } else {
                return nil
            }
            guard !rel.isEmpty else { return nil }
            if !fm.fileExists(atPath: primaryDir.path) {
                return rel
            }
            let candURL = primaryDir.appendingPathComponent(rel)
            if fm.fileExists(atPath: candURL.path) {
                let sz = ((try? fm.attributesOfItem(atPath: candURL.path))?[.size] as? UInt64) ?? 0
                if sz > 0 {
                    return rel
                }
            }
            return nil
        }

        // Preview the user's portable target even when an older recipe names another file.
        if let data = fm.contents(atPath: instanceURL.appendingPathComponent("registrations.json").path),
           let store = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let id = store["primary_registration_id"] as? String,
           let rows = store["registrations"] as? [[String: Any]],
           let entry = rows.first(where: { $0["id"] as? String == id }),
           entry["source"] as? String == "user_selected" || entry["confidence"] as? String == "user_confirmed",
           let raw = entry["path"] as? String {
            let path = raw.replacingOccurrences(of: "\\", with: "/")
            let root = Self.folderAppPath(instanceID: instanceURL.lastPathComponent, relative: "")
            if path.hasPrefix(root) { return String(path.dropFirst(root.count)) }
            if path.lowercased().hasPrefix("d:/") { return String(path.dropFirst(3)) }
        }
        let recipePath = instanceURL.appendingPathComponent("compatibility-recipe.json").path
        if let rData = fm.contents(atPath: recipePath),
           let rObj = try? JSONSerialization.jsonObject(with: rData) as? [String: Any],
           let targetExe = (rObj["targetExe"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !targetExe.isEmpty {
            if let valid = candidateIsValid(targetExe) {
                return valid
            }
            return targetExe
        }
        let onboardingPath = instanceURL.appendingPathComponent("onboarding.json").path
        if let data = fm.contents(atPath: onboardingPath),
           let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            if let paStr = object["primary_asset"] as? String,
               let valid = candidateIsValid(paStr) {
                return valid
            }
            if let primaryAsset = object["primary_asset"] as? [String: Any] {
                if let ep = primaryAsset["entrypoint"] as? String,
                   let valid = candidateIsValid(ep) {
                    return valid
                }
                if let p = primaryAsset["path"] as? String,
                   let valid = candidateIsValid(p) {
                    return valid
                }
            }
            if let ps = object["plan_snapshot"] as? [String: Any],
               let psPa = ps["primary_asset"] as? [String: Any],
               let ep = psPa["entrypoint"] as? String,
               let valid = candidateIsValid(ep) {
                return valid
            }
        }
        if allowDirectoryScan,
           fm.fileExists(atPath: primaryDir.path),
           let best = Self.findBestPrimaryExeInDir(primaryDir) {
            return best
        }
        return nil
    }

    func launchCandidatesResponse(_ candidates: [[String: Any]]) -> ShellHTTPResponse {
        guard let data = try? JSONSerialization.data(
            withJSONObject: ["candidates": candidates],
            options: [.sortedKeys]
        ) else {
            return errorResponse(statusCode: 500, code: "internal_error", message: "failed to encode candidates")
        }
        return ShellHTTPResponse(statusCode: 200, body: data)
    }

    /// The program a Windows shortcut (.lnk, MS-SHLLINK) opens: its LinkInfo
    /// local base path (Unicode when present, else ANSI). Nil when the file
    /// is not a shortcut or names no local path.
    static func shortcutTargetPath(of url: URL) -> String? {
        guard let d = try? Data(contentsOf: url), d.count > 0x4C else { return nil }
        let b = [UInt8](d)
        func u16(_ o: Int) -> Int { o + 2 <= b.count ? Int(b[o]) | Int(b[o + 1]) << 8 : 0 }
        func u32(_ o: Int) -> Int { o + 4 <= b.count ? u16(o) | u16(o + 2) << 16 : 0 }
        guard u32(0) == 0x4C else { return nil }
        let flags = u32(0x14)
        var off = 0x4C
        if flags & 0x1 != 0 { off += 2 + u16(off) }          // HasLinkTargetIDList
        guard flags & 0x2 != 0, off + 0x1C <= b.count else { return nil }  // HasLinkInfo
        let li = off
        let headerSize = u32(li + 4)
        let liFlags = u32(li + 8)
        guard liFlags & 0x1 != 0 else { return nil }          // VolumeIDAndLocalBasePath
        if headerSize >= 0x24, u32(li + 0x1C) != 0 {
            var o = li + u32(li + 0x1C)
            var units: [UInt16] = []
            while o + 1 < b.count, u16(o) != 0 { units.append(UInt16(u16(o))); o += 2 }
            if !units.isEmpty { return String(utf16CodeUnits: units, count: units.count) }
        }
        let start = li + u32(li + 0x10)
        guard start < b.count, let end = b[start...].firstIndex(of: 0) else { return nil }
        let raw = Data(b[start..<end])
        return String(data: raw, encoding: .windowsCP1252)
    }

    /// Where a Windows path of this prefix is on the Mac: C: is drive_c,
    /// another letter what the prefix's dosdevices link for it points at.
    static func hostPath(forWindowsPath windows: String, driveC: URL) -> String? {
        let chars = Array(windows)
        guard chars.count > 3, chars[0].isLetter, chars[1] == ":", chars[2] == "/" else { return nil }
        let rest = String(chars[3...])
        if chars[0].lowercased() == "c" { return driveC.appendingPathComponent(rest).path }
        let link = driveC.deletingLastPathComponent()
            .appendingPathComponent("dosdevices", isDirectory: true)
            .appendingPathComponent("\(chars[0].lowercased()):")
        return link.appendingPathComponent(rest).path
    }

    func launchCandidateIsNoise(_ lower: String, fullPath: String) -> Bool {
        let nameNoise = [
            "setup.exe", "install.exe", "installer.exe",
            "vcredist_x86.exe", "vcredist_x64.exe", "vc_redist.x86.exe", "vc_redist.x64.exe",
            "dotnetfx.exe", "ndp48-x86-x64-allos-enu.exe",
            "uninstall.exe", "uninst.exe", "unins000.exe", "unins001.exe",
            "update.exe", "updater.exe"
        ]
        if nameNoise.contains(lower) { return true }
        if lower.hasPrefix("unins") || lower.hasPrefix("uninst") { return true }
        if lower.hasPrefix("vc_redist") || lower.hasPrefix("vcredist") { return true }
        let lowerPath = fullPath.lowercased()
        // Wine puts its own programs in every prefix (Internet Explorer,
        // Windows Media Player, WordPad...): never what was just installed.
        let dirNoise = ["/redist/", "/vcredist/", "/dotnet/", "/microsoft shared/",
                        "/internet explorer/", "/windows media player/", "/windows nt/accessories/",
                        "/windows photo viewer/", "/windows mail/"]
        for marker in dirNoise where lowerPath.contains(marker) {
            return true
        }
        return false
    }

    /// Names installers commonly use for a stub that starts the real program and
    /// returns (a `*starter.exe`). Still offered, unlike launchCandidateIsNoise,
    /// but below the others of its kind.
    func launchCandidateLooksLikeStub(_ lower: String) -> Bool {
        let stubMarkers = ["starter", "launcher", "bootstrap", "loader", "watchdog", "crashhandler", "crash_handler"]
        return stubMarkers.contains { lower.contains($0) }
    }

    /// Which instances use each environment, for the /envs list. Mirrors
    /// `referencing_instances` in exevery-core's `cli.rs`, once per list rather
    /// than once per environment.
    func envInstanceUsage() -> [String: [String]] {
        let instancesDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        guard let contents = try? FileManager.default.contentsOfDirectory(
            at: instancesDir,
            includingPropertiesForKeys: nil,
            options: [.skipsHiddenFiles]
        ) else {
            return [:]
        }
        var usage: [String: [String]] = [:]
        for url in contents {
            var isDir: ObjCBool = false
            guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), isDir.boolValue else {
                continue
            }
            let instanceJson = url.appendingPathComponent("instance.json")
            guard let data = FileManager.default.contents(atPath: instanceJson.path),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else {
                continue
            }
            let envID = (object["env_id"] as? String) ?? "default"
            let instanceID = (object["instance_id"] as? String) ?? url.lastPathComponent
            if instanceID.hasPrefix("quick-run.") {
                continue
            }
            usage[envID, default: []].append(instanceID)
        }
        for (key, value) in usage {
            usage[key] = value.sorted()
        }
        return usage
    }

    // MARK: - Choosing the program of a portable folder

    /// The programs in a folder on this Mac (`.exe`, `.msi`, `.bat`, `.cmd`), for
    /// the user to choose from when adding a portable app.
    func handleFolderExecutables(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let rawFolderPath = trimmedString("folder_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: folder_path.")
        }
        let folderURL = URL(fileURLWithPath: rawFolderPath).standardizedFileURL.resolvingSymlinksInPath()
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: folderURL.path, isDirectory: &isDir), isDir.boolValue else {
            return errorResponse(statusCode: 400, code: "invalid_folder_path", message: "The specified folder_path does not exist or is not a directory.")
        }

        struct FolderExeEntry {
            let name: String
            let relativePath: String
            let directory: String
            let depth: Int
            let looksLikeInstaller: Bool
            let looksLikeStub: Bool
        }

        var entries: [FolderExeEntry] = []
        let rootComponents = folderURL.pathComponents.count
        if let enumerator = FileManager.default.enumerator(
            at: folderURL,
            includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey],
            options: [.skipsHiddenFiles]
        ) {
            while let next = enumerator.nextObject() as? URL {
                if entries.count >= 200 { break }
                let depth = next.pathComponents.count - rootComponents
                if depth > 4 {
                    enumerator.skipDescendants()
                    continue
                }
                var nextIsDir: ObjCBool = false
                guard FileManager.default.fileExists(atPath: next.path, isDirectory: &nextIsDir), !nextIsDir.boolValue else {
                    continue
                }
                let ext = next.pathExtension.lowercased()
                guard ["exe", "msi", "bat", "cmd"].contains(ext) else { continue }
                let rel = next.pathComponents
                    .dropFirst(rootComponents)
                    .joined(separator: "/")
                    .precomposedStringWithCanonicalMapping
                let name = next.lastPathComponent.precomposedStringWithCanonicalMapping
                let dir = next.deletingLastPathComponent().lastPathComponent.precomposedStringWithCanonicalMapping
                let lower = name.lowercased()
                let isInstaller = launchCandidateIsNoise(lower, fullPath: next.path)
                    || lower.contains("setup")
                    || lower.contains("install")
                    || lower.contains("에디터")
                    || lower.contains("editor")
                    || ext == "msi"
                let isStub = launchCandidateLooksLikeStub(lower)
                    || Self.isGenericAutorunStubOrInvalidExe(atPath: next.path)
                entries.append(FolderExeEntry(
                    name: name,
                    relativePath: rel,
                    directory: dir,
                    depth: depth,
                    looksLikeInstaller: isInstaller,
                    looksLikeStub: isStub
                ))
            }
        }

        entries.sort { lhs, rhs in
            if lhs.looksLikeInstaller != rhs.looksLikeInstaller { return !lhs.looksLikeInstaller }
            if lhs.looksLikeStub != rhs.looksLikeStub { return !lhs.looksLikeStub }
            if lhs.depth != rhs.depth { return lhs.depth < rhs.depth }
            return lhs.name.localizedCaseInsensitiveCompare(rhs.name) == .orderedAscending
        }

        let payload: [[String: Any]] = entries.map { e in
            [
                "name": e.name,
                "relative_path": e.relativePath,
                "directory": e.directory,
                "depth": e.depth,
                "looks_like_installer": e.looksLikeInstaller,
                "looks_like_stub": e.looksLikeStub
            ]
        }
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "folder_path": folderURL.path.precomposedStringWithCanonicalMapping,
            "executables": payload
        ])
    }

    struct MatchedRegisteredInstance {
        let instanceID: String
        let displayName: String
        let sourceFolder: String
        let relativeExePath: String
        let currentEntrypoint: String?
    }

    func findRegisteredInstanceForExe(exeURL: URL) -> MatchedRegisteredInstance? {
        let canonicalExePath = exeURL.path.precomposedStringWithCanonicalMapping
        let parentURL = exeURL.deletingLastPathComponent()
        let parentName = parentURL.lastPathComponent.precomposedStringWithCanonicalMapping
        let exeName = exeURL.lastPathComponent.precomposedStringWithCanonicalMapping
        let exeStem = exeURL.deletingPathExtension().lastPathComponent.precomposedStringWithCanonicalMapping
        let instancesDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        guard let contents = try? FileManager.default.contentsOfDirectory(
            at: instancesDir,
            includingPropertiesForKeys: nil,
            options: [.skipsHiddenFiles]
        ) else {
            return nil
        }

        for instanceURL in contents {
            let id = instanceURL.lastPathComponent
            if id.hasPrefix("quick-run.") { continue }
            let instanceJsonURL = instanceURL.appendingPathComponent("instance.json")
            guard let instData = FileManager.default.contents(atPath: instanceJsonURL.path),
                  let instObj = try? JSONSerialization.jsonObject(with: instData) as? [String: Any]
            else { continue }
            let status = (instObj["status"] as? String) ?? ""
            guard [
                "installed", "ready_to_run", "verified", "running", "launch_failed",
                "onboarding_pending", "install_failed", "waiting_for_registration"
            ].contains(status) else { continue }
            // A source folder is not the installed program selected in a prefix.
            if Self.hasSelectedPrefixApplication(instanceURL: instanceURL)
                || Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL) { continue }
            let displayName = ((instObj["display_name"] as? String) ?? id).precomposedStringWithCanonicalMapping
            let currentEntrypoint = folderPrimaryAssetEntrypoint(instanceURL: instanceURL)?.precomposedStringWithCanonicalMapping

            let srcFolderFile = instanceURL.appendingPathComponent("source-folder.txt")
            if let rawSrc = try? String(contentsOf: srcFolderFile, encoding: .utf8) {
                let trimmedSrc = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmedSrc.isEmpty {
                    let canonicalSrc = URL(fileURLWithPath: trimmedSrc)
                        .standardizedFileURL
                        .resolvingSymlinksInPath()
                        .path
                        .precomposedStringWithCanonicalMapping
                    let prefix = canonicalSrc.hasSuffix("/") ? canonicalSrc : canonicalSrc + "/"
                    if canonicalExePath.hasPrefix(prefix) {
                        let rel = String(canonicalExePath.dropFirst(prefix.count)).precomposedStringWithCanonicalMapping
                        return MatchedRegisteredInstance(
                            instanceID: id,
                            displayName: displayName,
                            sourceFolder: canonicalSrc,
                            relativeExePath: rel,
                            currentEntrypoint: currentEntrypoint ?? rel
                        )
                    }
                }
            } else {
                let stagedExe = instanceURL
                    .appendingPathComponent("shared/primary-asset", isDirectory: true)
                    .appendingPathComponent(exeName)
                let stagedPrimaryInstaller = instanceURL
                    .appendingPathComponent("shared/primary-asset/primary-installer.exe")
                let nameMatches = parentName.caseInsensitiveCompare(displayName) == .orderedSame
                    || exeStem.caseInsensitiveCompare(displayName) == .orderedSame
                    || exeName.caseInsensitiveCompare(displayName) == .orderedSame
                if nameMatches && (FileManager.default.fileExists(atPath: stagedExe.path) || FileManager.default.fileExists(atPath: stagedPrimaryInstaller.path)) {
                    let canonicalSrc = parentURL.standardizedFileURL.resolvingSymlinksInPath().path.precomposedStringWithCanonicalMapping
                    return MatchedRegisteredInstance(
                        instanceID: id,
                        displayName: displayName,
                        sourceFolder: canonicalSrc,
                        relativeExePath: exeName,
                        currentEntrypoint: currentEntrypoint ?? exeName
                    )
                }
            }
        }
        return nil
    }

    func handleExeInspect(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let rawExePath = trimmedString("exe_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: exe_path.")
        }
        if object["installer_checksum"] as? Bool == true {
            guard let digest = try? TemplateInstaller.checksum(path: rawExePath) else {
                return errorResponse(statusCode: 400, code: "invalid_installer", message: "Cannot read this installer.")
            }
            return jsonResponse(statusCode: 200, object: ["ok": true, "sha256": digest])
        }
        let exeURL = URL(fileURLWithPath: rawExePath).standardizedFileURL.resolvingSymlinksInPath()
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: exeURL.path, isDirectory: &isDir) else {
            return errorResponse(statusCode: 404, code: "exe_not_found", message: "The specified file does not exist: \(rawExePath)")
        }
        if isDir.boolValue {
            var dirResponse: [String: Any] = [
                "ok": true,
                "is_directory": true,
                "folder_path": exeURL.path.precomposedStringWithCanonicalMapping,
                "folder_name": exeURL.lastPathComponent.precomposedStringWithCanonicalMapping
            ]
            if let candidates = try? FileManager.default.contentsOfDirectory(at: exeURL, includingPropertiesForKeys: nil),
               let firstExe = candidates.first(where: { $0.pathExtension.lowercased() == "exe" }) {
                let peMeta = Self.inspectPEExecutableMetadata(atPath: firstExe.path)
                for (k, v) in peMeta {
                    dirResponse[k] = v
                }
            }
            return jsonResponse(statusCode: 200, object: dirResponse)
        }

        let exePath = exeURL.path.precomposedStringWithCanonicalMapping
        let exeName = exeURL.lastPathComponent.precomposedStringWithCanonicalMapping
        let parentURL = exeURL.deletingLastPathComponent()
        let folderPath = parentURL.path.precomposedStringWithCanonicalMapping
        let folderName = parentURL.lastPathComponent.precomposedStringWithCanonicalMapping
        let isLoose = isCommonLooseDirectory(parentURL)
        let looksLikeInstaller = exeLooksLikeInstaller(exeName: exeName, isLooseInCommonDir: isLoose, folderURL: parentURL)
        let matched = findRegisteredInstanceForExe(exeURL: exeURL)

        var responseObj: [String: Any] = [
            "ok": true,
            "is_directory": false,
            "exe_path": exePath,
            "exe_name": exeName,
            "folder_path": matched?.sourceFolder ?? folderPath,
            "folder_name": folderName,
            "relative_exe_path": matched?.relativeExePath ?? exeName,
            "already_registered": matched != nil,
            "looks_like_installer": looksLikeInstaller,
            "is_loose_in_common_dir": isLoose
        ]
        for (k, v) in Self.inspectPEExecutableMetadata(atPath: exeURL.path) {
            responseObj[k] = v
        }
        if let matched {
            responseObj["matched_instance_id"] = matched.instanceID
            responseObj["matched_display_name"] = matched.displayName
            if let ep = matched.currentEntrypoint {
                responseObj["matched_entrypoint"] = ep
            }
        }
        if let iconDataURL = Self.extractPEIconDataURL(fromExecutableAt: exeURL.path) {
            responseObj["icon_data_url"] = iconDataURL
        }
        return jsonResponse(statusCode: 200, object: responseObj)
    }
}
