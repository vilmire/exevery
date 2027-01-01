import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    static func makeTreeUserWritable(at rootURL: URL) {
        let fm = FileManager.default
        if let attrs = try? fm.attributesOfItem(atPath: rootURL.path),
           let perms = attrs[.posixPermissions] as? NSNumber {
            let isDir = (attrs[.type] as? FileAttributeType) == .typeDirectory
            let minBits: Int = isDir ? 0o700 : 0o600
            let current = perms.intValue
            if (current & minBits) != minBits {
                try? fm.setAttributes([.posixPermissions: current | minBits], ofItemAtPath: rootURL.path)
            }
        }
        guard let enumerator = fm.enumerator(
            at: rootURL,
            includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
            options: []
        ) else {
            return
        }
        for case let itemURL as URL in enumerator {
            guard let vals = try? itemURL.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                  vals.isSymbolicLink != true
            else { continue }
            if let attrs = try? fm.attributesOfItem(atPath: itemURL.path),
               let perms = attrs[.posixPermissions] as? NSNumber {
                let minBits: Int = (vals.isDirectory == true) ? 0o700 : 0o600
                let current = perms.intValue
                if (current & minBits) != minBits {
                    try? fm.setAttributes([.posixPermissions: current | minBits], ofItemAtPath: itemURL.path)
                }
            }
        }
    }

    private static let peScanLimit = 4 * 1024 * 1024
    private static let embeddedHelpers: Set<String> = {
        let catalog = try? JSONDecoder().decode([String].self, from: Data(PackageResources.launcherHelpers_json))
        return Set(catalog ?? []).union([
            "rundll32.exe", "wineboot.exe", "start.exe", "notepad.exe", "hh.exe", "winhlp32.exe"
        ])
    }()

    private static func peHeader(_ path: String, stubOnly: Bool = false) -> Data? {
        let url = URL(fileURLWithPath: path).resolvingSymlinksInPath()
        guard let attr = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
              attr.isRegularFile == true, let size = attr.fileSize else { return nil }
        let limit = stubOnly && size > peScanLimit ? 2 : peScanLimit
        guard let handle = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: limit), data.starts(with: [0x4D, 0x5A])
        else { return nil }
        return data
    }

    // An embedded name is a hint, never a path. Use the same basename rules
    // as the core, independently of the shell's ranking of files on disk.
    private static func isEmbeddedCandidate(_ name: String) -> Bool {
        guard (5...64).contains(name.utf8.count), name.hasSuffix(".exe"),
              !embeddedHelpers.contains(name), !isExcludedInstallerOrUtilityExePath(name)
        else { return false }
        if isRootProtectedGameLauncherName(name) { return true }
        let stem = name.dropLast(4)
        return stem != "install" && stem != "settings" && !stem.hasSuffix("edit")
            && !["editor", "mapedit", "savedit", "patch", "config", "setup", "unins", "dosbox",
                 "crash", "update", "launcher", "autorun", "vc_redist"].contains { stem.contains($0) }
    }

    public static func extractEmbeddedPEChildExeNames(atPath path: String) -> [String] {
        guard let data = peHeader(path) else { return [] }
        return embeddedNames(in: data, includeVersionInfo: true)
    }

    private static func embeddedNames(in data: Data, includeVersionInfo: Bool) -> [String] {
        var names: [String] = []
        var seen = Set<String>()
        func letter(_ byte: UInt8) -> Bool { (65...90).contains(byte) || (97...122).contains(byte) }
        func readName(at offset: Int, width: Int, version: Bool = false) {
            var bytes: [UInt8] = []
            var pos = offset
            while pos + width <= data.count && bytes.count <= 64 {
                let b = data[pos]
                guard width == 1 || data[pos + 1] == 0 else {
                    if version { return }
                    break
                }
                if b == 0 { break }
                guard letter(b) || (48...57).contains(b) || b == 46 || b == 45 || b == 95 || (version && b == 32)
                else {
                    if version { return }
                    break
                }
                bytes.append(b)
                pos += width
            }
            let name = String(decoding: bytes, as: UTF8.self).trimmingCharacters(in: .whitespaces)
            let lower = name.lowercased()
            if isEmbeddedCandidate(lower), seen.insert(lower).inserted { names.append(name) }
        }
        // Drive paths can occur at either byte alignment, including wide
        // strings embedded in otherwise single-byte data.
        for width in [1, 2] {
            let colon = width == 1 ? Data([58]) : Data([58, 0])
            var pos = width
            while pos < data.count, let match = data.range(of: colon, in: pos..<data.count) {
                pos = match.upperBound
                let start = match.lowerBound - width
                guard pos + width <= data.count, letter(data[start]),
                      data[pos] == 47 || data[pos] == 92,
                      width == 1 || (data[start + 1] == 0 && data[pos + 1] == 0)
                else { continue }
                readName(at: pos + width, width: width)
            }
        }
        if includeVersionInfo, let key = "OriginalFilename\0".data(using: .utf16LittleEndian) {
            var pos = 0
            while pos < data.count, let match = data.range(of: key, in: pos..<data.count) {
                pos = match.upperBound
                for _ in 0..<8 {
                    guard pos + 1 < data.count, data[pos] == 0, data[pos + 1] == 0 else { break }
                    pos += 2
                }
                readName(at: pos, width: 2, version: true)
            }
        }
        return names
    }

    public static func isGenericAutorunStubOrInvalidExe(atPath path: String) -> Bool {
        guard (path as NSString).pathExtension.lowercased() == "exe" else { return false }
        guard let data = peHeader(path, stubOnly: true) else { return true }
        if data.count == 2 { return false }
        let lower = String(decoding: data, as: UTF8.self).lowercased()
        let graphicsDlls = [
            "ddraw.dll", "d3d8.dll", "d3d9.dll", "d3d10.dll", "d3d11.dll",
            "d3d12.dll", "opengl32.dll", "wing32.dll", "sdl2.dll"
        ]
        if graphicsDlls.contains(where: { lower.contains($0) }) { return false }
        if lower.contains("autorun.inf") || lower.contains("a\0u\0t\0o\0r\0u\0n\0.\0i\0n\0f\0") { return true }
        let selfName = (path as NSString).lastPathComponent
        return embeddedNames(in: data, includeVersionInfo: false).contains {
            $0.caseInsensitiveCompare(selfName) != .orderedSame
        }
    }

    /// The root an app added as a folder is recorded under. It is no folder on this Mac:
    /// the records of existing apps hold it, and exevery-core resolves it.
    static let folderAppRoot = "/mnt/exevery/"

    static func folderAppPath(instanceID: String, relative: String) -> String {
        "\(folderAppRoot)instances/\(instanceID)/shared/primary-asset/\(relative)"
    }

    static let excludedInstallerDirs: Set<String> = [
        "__installer", "installer", "redist", "_commonredist",
        "vcredist", "support", "directx", "battleye", "easyanticheat", "eaanticheat"
    ]

    public static func isExcludedInstallerOrUtilityExePath(_ relOrName: String) -> Bool {
        let normalized = relOrName
            .replacingOccurrences(of: "\\", with: "/")
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let lower = normalized.precomposedStringWithCanonicalMapping.lowercased()
        let parts = lower.split(separator: "/").map(String.init)
        let fname = parts.last ?? lower
        let stem = fname.hasSuffix(".exe") ? String(fname.dropLast(4)) : fname

        if parts.count > 1 {
            for dirPart in parts.dropLast() {
                if excludedInstallerDirs.contains(dirPart) {
                    return true
                }
            }
        }

        if [
            "eaanticheat.installer.exe",
            "eaanticheat.installer.tool.exe",
            "cleanup.exe",
            "touchup.exe",
            "activationui.exe",
            "link2ea.exe",
            "primary-installer.exe",
            "beservice.exe",
            "beservice_x64.exe",
            "beservice_x86.exe",
            "beclient_x64.dll",
            "beclient.dll",
            "zksvc.exe",
            "unrealcefsubprocess.exe",
            "unrealcefsubp.exe"
        ].contains(fname) {
            return true
        }

        if stem.contains("installer")
            || stem == "cleanup"
            || stem == "touchup"
            || stem == "activationui"
            || stem == "link2ea"
            || stem.contains("vcredist")
            || stem.hasPrefix("vc_redist")
            || stem == "dxsetup"
            || stem == "beservice"
            || stem == "beservice_x64"
            || stem == "beservice_x86"
            || stem == "zksvc"
            || stem.hasPrefix("ucldr_")
            || stem.contains("crashreporter")
            || stem.contains("cefsubprocess")
            || stem.hasPrefix("unrealcefsubprocess")
            || stem.hasPrefix("unrealcefsubp") {
            return true
        }

        return false
    }

    public static func isRootProtectedGameLauncherName(_ relOrName: String) -> Bool {
        let normalized = relOrName
            .replacingOccurrences(of: "\\", with: "/")
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            .precomposedStringWithCanonicalMapping
            .lowercased()
        guard !normalized.contains("/") else { return false }
        return normalized == "eaanticheat.gameservicelauncher.exe"
            || normalized == "start_protected_game.exe"
    }

    public static func exeCandidatePenaltyTier(_ relOrName: String) -> Int {
        if isExcludedInstallerOrUtilityExePath(relOrName) {
            return 3
        }
        if isRootProtectedGameLauncherName(relOrName) {
            return 0
        }
        let normalized = relOrName.replacingOccurrences(of: "\\", with: "/")
        let lower = normalized.precomposedStringWithCanonicalMapping.lowercased()
        let parts = lower.split(separator: "/").map(String.init)
        let fname = parts.last ?? lower
        let stem = fname.hasSuffix(".exe") ? String(fname.dropLast(4)) : fname

        let utilityDirs: Set<String> = [
            "dosbox", "doogie", "redist", "vcredist", "_commonredist",
            "support", "directx", "tools", "tool", "patch", "patches",
            "crashreport", "crash", " savedata", "savedata", "battleye"
        ]
        if parts.count > 1 {
            for dirPart in parts.dropLast() {
                if utilityDirs.contains(dirPart) {
                    return 2
                }
            }
        }
        let hardPenalties = [
            ".editor", "editor", "에디터", "mapedit", "savedit", "saveedit",
            "config", "cfg", "settings", "option", "setup", "install",
            "unins", "uninst", "patch", "update", "updater", "dosbox",
            "crash", "reporter", "benchmark", "vcredist", "dxsetup",
            "dotnet", "autorun", " manual", "readme"
        ]
        if hardPenalties.contains(where: { stem.contains($0) }) {
            return 2
        }
        let softPenalties = ["launcher", "starter", "loader", "bootstrap"]
        if softPenalties.contains(where: { stem.contains($0) }) {
            return 1
        }
        if parts.count > 1 {
            let dirParts = parts.dropLast()
            if dirParts.contains("binaries") && (dirParts.contains("win64") || dirParts.contains("win32")) {
                return 0
            }
            return 1
        }
        return 0
    }

    public static func scoreGamePECandidate(atPath path: String, relativePath: String, rootDir: URL) -> Int {
        let fm = FileManager.default
        let fileSize = ((try? fm.attributesOfItem(atPath: path))?[.size] as? UInt64) ?? 0
        if fileSize == 0 {
            return Int.min
        }
        let fnameLower = (relativePath as NSString).lastPathComponent.precomposedStringWithCanonicalMapping.lowercased()
        if fnameLower == "primary-installer.exe" || isExcludedInstallerOrUtilityExePath(relativePath) {
            return -10_000
        }
        let tier = exeCandidatePenaltyTier(relativePath)
        var score = 0
        if tier >= 3 {
            score -= 10_000
        } else if tier == 2 {
            score -= 5_000
        } else if tier == 1 {
            score -= 1_500
        }

        let normRel = relativePath.replacingOccurrences(of: "\\", with: "/")
        let normLower = normRel.precomposedStringWithCanonicalMapping.lowercased()
        let isUnrealWin64Bin = normLower.contains("binaries/win64/") || normLower.contains("binaries/win32/")
        let depth = normRel.filter { $0 == "/" }.count
        if depth == 0 {
            score += 400
            if isRootProtectedGameLauncherName(normRel) {
                score += 200
            }
            let stem = fnameLower.hasSuffix(".exe") ? String(fnameLower.dropLast(4)) : fnameLower
            let stemNorm = String(stem.unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }).lowercased()
            let folderNorm = String(rootDir.lastPathComponent.unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }).lowercased()
            if stemNorm.count >= 2 && folderNorm.count >= 2 && folderNorm != "primaryasset" && folderNorm != "common" {
                if stemNorm == folderNorm || folderNorm.contains(stemNorm) || stemNorm.contains(folderNorm) {
                    score += 300
                }
            }
        } else if isUnrealWin64Bin {
            score -= depth * 80
        } else {
            score -= depth * 300
        }

        if isGenericAutorunStubOrInvalidExe(atPath: path) {
            score -= 2_500
        }

        if let handle = FileHandle(forReadingAtPath: path),
           let data = try? handle.read(upToCount: 512 * 1024) {
            try? handle.close()
            if data.count >= 2 && data[0] == 0x4D && data[1] == 0x5A {
                score += 200
                let lowerAscii = String(decoding: data, as: UTF8.self).lowercased()
                if lowerAscii.contains("ddraw.dll") {
                    score += 500
                }
                for dll in ["d3d8.dll", "d3d9.dll", "d3d10.dll", "d3d11.dll", "d3d12.dll", "dxgi.dll", "opengl32.dll", "dsound.dll", "winmm.dll", "dinput.dll", "dinput8.dll"] {
                    if lowerAscii.contains(dll) {
                        score += 250
                    }
                }
            }
        }

        if fileSize >= 5 * 1024 * 1024 && (depth <= 1 || isUnrealWin64Bin) {
            score += 250
        }
        if fileSize >= 64 * 1024 {
            score += 150
        } else if fileSize >= 16 * 1024 {
            score += 50
        }
        return score
    }

    public static func findBestPrimaryExeInDir(_ rootDir: URL) -> String? {
        let fm = FileManager.default
        guard fm.fileExists(atPath: rootDir.path) else { return nil }
        var candidates: [(rel: String, score: Int, size: UInt64, excluded: Bool)] = []
        let rootParts = rootDir.standardizedFileURL.pathComponents.count
        if let enumerator = fm.enumerator(
            at: rootDir,
            includingPropertiesForKeys: [.isRegularFileKey, .fileSizeKey],
            options: [.skipsHiddenFiles]
        ) {
            while let itemURL = enumerator.nextObject() as? URL {
                let parts = itemURL.standardizedFileURL.pathComponents
                let depth = parts.count - rootParts
                if depth > 5 {
                    enumerator.skipDescendants()
                    continue
                }
                guard itemURL.pathExtension.lowercased() == "exe" else { continue }
                let sz = ((try? fm.attributesOfItem(atPath: itemURL.path))?[.size] as? UInt64) ?? 0
                guard sz > 0 else { continue }
                let rel = parts.dropFirst(rootParts).joined(separator: "/").precomposedStringWithCanonicalMapping
                let sc = scoreGamePECandidate(atPath: itemURL.path, relativePath: rel, rootDir: rootDir)
                if sc > Int.min {
                    let excluded = isExcludedInstallerOrUtilityExePath(rel)
                    candidates.append((rel: rel, score: sc, size: sz, excluded: excluded))
                }
            }
        }
        // A suffix alone is ambiguous. Treat a wrapper like the core does
        // only when its matching executable is present in the same folder.
        let programs = Set(candidates.filter { !$0.excluded }.map { $0.rel.lowercased() })
        candidates.removeAll { item in
            let name = item.rel.lowercased()
            return ["_be.exe", "_uc.exe", "_zk.exe"].contains { suffix in
                name.hasSuffix(suffix) && programs.contains(String(name.dropLast(suffix.count)) + ".exe")
            }
        }
        if candidates.contains(where: { !$0.excluded }) {
            candidates.removeAll { $0.excluded }
        }
        candidates.sort { lhs, rhs in
            if lhs.score != rhs.score { return lhs.score > rhs.score }
            if lhs.size != rhs.size { return lhs.size > rhs.size }
            return lhs.rel < rhs.rel
        }
        return candidates.first?.rel
    }

    public static func stripTrailingInstallerUtilityDirs(_ rawPath: String) -> String {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return trimmed }
        let useBackslash = trimmed.contains("\\") && !trimmed.contains("/")
        let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")
        let hasLeadingSlash = normalized.hasPrefix("/")
        var parts = normalized.split(separator: "/").map(String.init)
        while let last = parts.last, parts.count > 1 {
            let low = last.precomposedStringWithCanonicalMapping.lowercased()
            if excludedInstallerDirs.contains(low)
                || ["vc", "redist", "x64", "x86", "cab", "paks"].contains(low) {
                let hasUpperInstaller = parts.dropLast().contains {
                    excludedInstallerDirs.contains($0.precomposedStringWithCanonicalMapping.lowercased())
                }
                if excludedInstallerDirs.contains(low) || hasUpperInstaller {
                    parts.removeLast()
                    continue
                }
            }
            break
        }
        let joined = (hasLeadingSlash ? "/" : "") + parts.joined(separator: "/")
        return useBackslash ? joined.replacingOccurrences(of: "/", with: "\\") : joined
    }

    public static func healExcludedInstallerPathForInstance(
        instanceURL: URL,
        rawPath: String
    ) -> String? {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, isExcludedInstallerOrUtilityExePath(trimmed) else {
            return nil
        }
        let fm = FileManager.default
        let instanceID = instanceURL.lastPathComponent
        let primaryDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        let useBackslash = trimmed.contains("\\") && !trimmed.contains("/")
        let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")

        // An app added as a folder.
        if normalized.hasPrefix(folderAppRoot),
           normalized.contains("/shared/primary-asset/"),
           fm.fileExists(atPath: primaryDir.path) {
            if let bestRel = findBestPrimaryExeInDir(primaryDir),
               !isExcludedInstallerOrUtilityExePath(bestRel) {
                return folderAppPath(instanceID: instanceID, relative: bestRel)
            }
        }

        // A path on this Mac.
        if normalized.hasPrefix("/") && !normalized.hasPrefix(folderAppRoot) {
            let parentDir = (normalized as NSString).deletingLastPathComponent
            let gameRootPath = stripTrailingInstallerUtilityDirs(parentDir)
            let gameRootURL = URL(fileURLWithPath: gameRootPath, isDirectory: true)
            if fm.fileExists(atPath: gameRootURL.path),
               let bestRel = findBestPrimaryExeInDir(gameRootURL),
               !isExcludedInstallerOrUtilityExePath(bestRel) {
                return gameRootURL.appendingPathComponent(bestRel).path
            }
        }

        // A Windows path: C:/... or D:\...
        let chars = Array(normalized)
        if chars.count >= 3 && chars[1] == ":" && chars[2] == "/",
           let driveLetter = chars[0].lowercased().first {
            let prefixURL = URL(fileURLWithPath: hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
            let driveRootURL: URL? = {
                if driveLetter == "c" {
                    let c = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
                    return fm.fileExists(atPath: c.path) ? c : nil
                }
                if driveLetter == "d" && fm.fileExists(atPath: primaryDir.path) {
                    return primaryDir
                }
                let dosLink = prefixURL.appendingPathComponent("dosdevices/\(driveLetter):")
                let resolved = dosLink.resolvingSymlinksInPath()
                return (resolved.path != "/" && fm.fileExists(atPath: resolved.path)) ? resolved : nil
            }()
            if let driveRootURL {
                let afterDrive = String(chars.dropFirst(3)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                let fullHostExe = driveRootURL.appendingPathComponent(afterDrive).path
                let parentHostDir = (fullHostExe as NSString).deletingLastPathComponent
                let gameRootHostPath = stripTrailingInstallerUtilityDirs(parentHostDir)
                let gameRootURL = URL(fileURLWithPath: gameRootHostPath, isDirectory: true)
                if fm.fileExists(atPath: gameRootURL.path),
                   let bestRel = findBestPrimaryExeInDir(gameRootURL),
                   !isExcludedInstallerOrUtilityExePath(bestRel) {
                    let driveRootStd = driveRootURL.standardizedFileURL.path
                    let gameRootStd = gameRootURL.standardizedFileURL.path
                    let relFromDrive = gameRootStd.hasPrefix(driveRootStd)
                        ? String(gameRootStd.dropFirst(driveRootStd.count)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                        : stripTrailingInstallerUtilityDirs((afterDrive as NSString).deletingLastPathComponent).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                    let combinedRel = relFromDrive.isEmpty ? bestRel : "\(relFromDrive)/\(bestRel)"
                    let winOut = "\(chars[0]):/\(combinedRel)"
                    return useBackslash ? winOut.replacingOccurrences(of: "/", with: "\\") : winOut
                }
            }
        }

        // A relative path.
        if !normalized.hasPrefix("/") && !(chars.count >= 2 && chars[1] == ":") {
            let recipeURL = instanceURL.appendingPathComponent("compatibility-recipe.json")
            if let rData = try? Data(contentsOf: recipeURL),
               let rObj = (try? JSONSerialization.jsonObject(with: rData)) as? [String: Any],
               let wd = rObj["workingDir"] as? String, !wd.isEmpty {
                let cleanWd = stripTrailingInstallerUtilityDirs(wd)
                let wdURL = URL(fileURLWithPath: cleanWd, isDirectory: true)
                if fm.fileExists(atPath: wdURL.path),
                   let bestRel = findBestPrimaryExeInDir(wdURL),
                   !isExcludedInstallerOrUtilityExePath(bestRel) {
                    return useBackslash ? bestRel.replacingOccurrences(of: "/", with: "\\") : bestRel
                }
            }
            if fm.fileExists(atPath: primaryDir.path),
               let bestRel = findBestPrimaryExeInDir(primaryDir),
               !isExcludedInstallerOrUtilityExePath(bestRel) {
                return useBackslash ? bestRel.replacingOccurrences(of: "/", with: "\\") : bestRel
            }
            if let srcFolder = resolveInstanceSourceFolder(instanceURL: instanceURL),
               let bestRel = findBestPrimaryExeInDir(srcFolder),
               !isExcludedInstallerOrUtilityExePath(bestRel) {
                return useBackslash ? bestRel.replacingOccurrences(of: "/", with: "\\") : bestRel
            }
        }

        return nil
    }

    @discardableResult
    public static func healExcludedInstallerRegistrationsAndRecipe(instanceURL: URL) -> Bool {
        guard !instanceUsesPrivateKnownFolders(instanceURL: instanceURL),
              canRepairEntrypoint(instanceURL: instanceURL) else { return false }
        let fm = FileManager.default
        let regURL = instanceURL.appendingPathComponent("registrations.json")
        let recipeURL = instanceURL.appendingPathComponent("compatibility-recipe.json")
        var anyUpdated = false

        let storeLauncherIDs = LibraryRules.launcherIDs

        func healEntry(_ entry: inout [String: Any]) -> Bool {
            guard canRepairRegistration(entry) else { return false }
            var changed = false
            let entryID = (entry["id"] as? String) ?? ""
            if let repair = LibraryRules.bundled?.shell.repairs[entryID],
               let p = entry["path"] as? String,
               (p.contains("/shared/primary-asset/") || !p.lowercased().hasSuffix(repair.program)) {
                entry["path"] = repair.path
                if (entry["args"] as? [String])?.isEmpty ?? true {
                    entry["args"] = repair.args
                }
                return true
            }
            if storeLauncherIDs.contains(entryID) {
                return false
            }
            for key in ["path", "exePath", "executablePath", "target"] {
                if let val = entry[key] as? String,
                   isExcludedInstallerOrUtilityExePath(val),
                   let healed = healExcludedInstallerPathForInstance(instanceURL: instanceURL, rawPath: val),
                   healed != val {
                    entry[key] = healed
                    changed = true
                }
            }
            for dirKey in ["workingDir", "cwd"] {
                if let wd = entry[dirKey] as? String, !wd.isEmpty {
                    let stripped = stripTrailingInstallerUtilityDirs(wd)
                    if stripped != wd {
                        entry[dirKey] = stripped
                        changed = true
                    }
                }
            }
            return changed
        }

        if let regData = try? Data(contentsOf: regURL),
           let regJSON = try? JSONSerialization.jsonObject(with: regData) {
            if var regObj = regJSON as? [String: Any] {
                var regChanged = false
                if var regs = regObj["registrations"] as? [[String: Any]] {
                    for i in regs.indices {
                        if healEntry(&regs[i]) {
                            regChanged = true
                        }
                    }
                    if regChanged {
                        regObj["registrations"] = regs
                    }
                } else {
                    if healEntry(&regObj) {
                        regChanged = true
                    }
                }
                if regChanged,
                   let out = try? JSONSerialization.data(withJSONObject: regObj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                    if publishRegistrations(out, at: regURL, replacing: regData) { anyUpdated = true }
                }
            } else if var regArr = regJSON as? [[String: Any]] {
                var regChanged = false
                for i in regArr.indices {
                    if healEntry(&regArr[i]) {
                        regChanged = true
                    }
                }
                if regChanged,
                   let out = try? JSONSerialization.data(withJSONObject: regArr, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                    if publishRegistrations(out, at: regURL, replacing: regData) { anyUpdated = true }
                }
            }
        }

        if let rData = try? Data(contentsOf: recipeURL),
           var rObj = (try? JSONSerialization.jsonObject(with: rData)) as? [String: Any] {
            var recipeChanged = false
            if let wd = rObj["workingDir"] as? String, !wd.isEmpty {
                let stripped = stripTrailingInstallerUtilityDirs(wd)
                if stripped != wd {
                    rObj["workingDir"] = stripped
                    recipeChanged = true
                }
            }
            if let targetExe = rObj["targetExe"] as? String,
               isExcludedInstallerOrUtilityExePath(targetExe) {
                var healedTarget: String? = nil
                if let wd = rObj["workingDir"] as? String, !wd.isEmpty {
                    let wdURL = URL(fileURLWithPath: stripTrailingInstallerUtilityDirs(wd), isDirectory: true)
                    if fm.fileExists(atPath: wdURL.path),
                       let best = findBestPrimaryExeInDir(wdURL),
                       !isExcludedInstallerOrUtilityExePath(best) {
                        healedTarget = best
                    }
                }
                if healedTarget == nil {
                    healedTarget = healExcludedInstallerPathForInstance(instanceURL: instanceURL, rawPath: targetExe)
                }
                if let healedTarget, healedTarget != targetExe {
                    rObj["targetExe"] = healedTarget
                    recipeChanged = true
                }
            }
            if recipeChanged,
               let out = try? JSONSerialization.data(withJSONObject: rObj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                try? out.write(to: recipeURL, options: .atomic)
                anyUpdated = true
            }
        }

        return anyUpdated
    }

    @discardableResult
    public static func cloneOrCopyFile(from srcURL: URL, to dstURL: URL) -> Bool {
        if srcURL.standardizedFileURL == dstURL.standardizedFileURL {
            return FileManager.default.fileExists(atPath: dstURL.path)
        }
        let fm = FileManager.default
        let parentURL = dstURL.deletingLastPathComponent()
        if !fm.fileExists(atPath: parentURL.path) {
            try? fm.createDirectory(at: parentURL, withIntermediateDirectories: true)
        }
        if fm.fileExists(atPath: dstURL.path) || ((try? fm.attributesOfItem(atPath: dstURL.path)) != nil) {
            makeTreeUserWritable(at: dstURL)
            try? fm.removeItem(at: dstURL)
        }
        if Darwin.clonefile(srcURL.path, dstURL.path, 0) == 0 {
            makeTreeUserWritable(at: dstURL)
            return true
        }
        do {
            try fm.copyItem(at: srcURL, to: dstURL)
            makeTreeUserWritable(at: dstURL)
            return true
        } catch {
            return false
        }
    }

    @discardableResult
    static func syncPortableFolderContents(from srcDir: URL, to dstDir: URL) -> Int {
        let fm = FileManager.default
        try? fm.createDirectory(at: dstDir, withIntermediateDirectories: true)
        makeTreeUserWritable(at: dstDir)
        let crossOrExternal = isCrossDeviceOrExternal(srcURL: srcDir, dstURL: dstDir)
        guard let srcItems = try? fm.contentsOfDirectory(
            at: srcDir,
            includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey],
            options: [.skipsHiddenFiles]
        ) else {
            return 0
        }
        var healedCount = 0
        let ignoredDirs: Set<String> = ["errors", "logs", "log", "temp", "tmp", "crash", "crashes"]
        for itemURL in srcItems {
            let name = itemURL.lastPathComponent.precomposedStringWithCanonicalMapping
            let lower = name.lowercased()
            if name == ".DS_Store" || name == ".exevery-ddraw-staged" || ignoredDirs.contains(lower) {
                continue
            }
            let dstURL = dstDir.appendingPathComponent(name)
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: itemURL.path, isDirectory: &isDir) else { continue }
            if isDir.boolValue {
                healedCount += syncPortableFolderContents(from: itemURL, to: dstURL)
            } else {
                let srcSize = ((try? fm.attributesOfItem(atPath: itemURL.path))?[.size] as? UInt64) ?? 0
                if lower.hasSuffix(".exe") && srcSize == 0 {
                    continue
                }
                let isSymlink = (try? fm.destinationOfSymbolicLink(atPath: dstURL.path)) != nil
                let dstExists = fm.fileExists(atPath: dstURL.path)
                let dstSize = resolvedFileOrSymlinkTargetSize(at: dstURL)
                let dstIsStub = lower.hasSuffix(".exe")
                    && dstExists
                    && isGenericAutorunStubOrInvalidExe(atPath: dstURL.path)
                    && !isGenericAutorunStubOrInvalidExe(atPath: itemURL.path)
                if !dstExists || (srcSize > 0 && dstSize == 0) || dstIsStub {
                    if stageOrSymlinkPortableFile(from: itemURL, to: dstURL, crossOrExternal: crossOrExternal) {
                        healedCount += 1
                    }
                    if (try? fm.destinationOfSymbolicLink(atPath: dstURL.path)) == nil {
                        let perms = (lower.hasSuffix(".exe") || lower.hasSuffix(".dll")) ? 0o755 : 0o644
                        try? fm.setAttributes([.posixPermissions: perms], ofItemAtPath: dstURL.path)
                    }
                } else if dstExists && !isSymlink {
                    let perms = (lower.hasSuffix(".exe") || lower.hasSuffix(".dll")) ? 0o755 : 0o644
                    try? fm.setAttributes([.posixPermissions: perms], ofItemAtPath: dstURL.path)
                }
            }
        }
        return healedCount
    }

    public static func instanceUsesPrivateKnownFolders(instanceURL: URL) -> Bool {
        let seal = URL(fileURLWithPath: hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
            .appendingPathComponent(".exevery-private-known-folders.json").path
        if FileManager.default.fileExists(atPath: seal)
            || (try? FileManager.default.destinationOfSymbolicLink(atPath: seal)) != nil { return true }
        guard let data = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let config = object["container_config"] as? [String: Any] else { return false }
        return config["private_known_folders"] as? Bool == true
    }

    public static func resolveInstanceSourceFolder(instanceURL: URL) -> URL? {
        guard !instanceUsesPrivateKnownFolders(instanceURL: instanceURL) else { return nil }
        let fm = FileManager.default
        let primaryDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true).standardizedFileURL
        func checkCandidate(_ raw: String?) -> URL? {
            guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
                return nil
            }
            let url = URL(fileURLWithPath: trimmed).standardizedFileURL
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: url.path, isDirectory: &isDir) else { return nil }
            let dirURL = isDir.boolValue ? url : url.deletingLastPathComponent()
            guard dirURL != primaryDir, !dirURL.path.hasPrefix(instanceURL.standardizedFileURL.path + "/") else {
                return nil
            }
            return dirURL
        }
        if let rawSrc = try? String(contentsOf: instanceURL.appendingPathComponent("source-folder.txt"), encoding: .utf8),
           let found = checkCandidate(rawSrc) {
            return found
        }
        if let onbData = try? Data(contentsOf: instanceURL.appendingPathComponent("onboarding.json")),
           let onbObj = try? JSONSerialization.jsonObject(with: onbData) as? [String: Any] {
            if let pa = onbObj["primary_asset"] as? [String: Any],
               let found = checkCandidate(pa["source_path"] as? String) {
                return found
            }
            if let ps = onbObj["plan_snapshot"] as? [String: Any],
               let psPa = ps["primary_asset"] as? [String: Any],
               let found = checkCandidate(psPa["source_path"] as? String) {
                return found
            }
        }
        if let instData = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
           let instObj = try? JSONSerialization.jsonObject(with: instData) as? [String: Any],
           let found = checkCandidate(instObj["installer_path"] as? String) {
            return found
        }
        return nil
    }

    // A repair can rewrite the recipe and onboarding as well as registrations.
    // Leave the whole set to its owner if it includes a manual or store choice.
    private static func canRepairRegistration(_ row: [String: Any]) -> Bool {
        let source = row["source"] as? String
        return source != "user_selected" && source != "auto_discovered"
            && row["confidence"] as? String != "user_confirmed"
    }

    private static func canRepairEntrypoint(instanceURL: URL) -> Bool {
        let file = instanceURL.appendingPathComponent("registrations.json")
        guard FileManager.default.fileExists(atPath: file.path) else { return true }
        guard let data = try? Data(contentsOf: file),
              let json = try? JSONSerialization.jsonObject(with: data) else { return false }
        let entries: [[String: Any]]
        if let store = json as? [String: Any] {
            if let rows = store["registrations"] {
                guard let list = rows as? [[String: Any]] else { return false }
                if let primary = store["primary_registration_id"] as? String,
                   let target = list.first(where: { $0["id"] as? String == primary }) {
                    return canRepairRegistration(target) && list.allSatisfy {
                        $0["source"] as? String != "user_selected" && $0["confidence"] as? String != "user_confirmed"
                    }
                }
                entries = list
            } else {
                entries = [store]
            }
        } else if let list = json as? [[String: Any]] {
            entries = list
        } else {
            return false
        }
        return entries.allSatisfy(canRepairRegistration)
    }

    static func hasSelectedPrefixApplication(instanceURL: URL) -> Bool {
        guard let data = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")),
              let store = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let primary = store["primary_registration_id"] as? String,
              let entries = store["registrations"] as? [[String: Any]],
              let entry = entries.first(where: { ($0["id"] as? String) == primary }),
              entry["source"] as? String == "user_selected" || entry["confidence"] as? String == "user_confirmed",
              let path = entry["path"] as? String else { return false }
        let normalized = path.replacingOccurrences(of: "\\", with: "/")
        return normalized.lowercased().hasPrefix("c:/")
            || normalized.hasPrefix(hostMetalPrefixPath(instanceURL: instanceURL) + "/")
            || normalized.hasPrefix(instanceURL.appendingPathComponent("prefix-arm64-fex").path + "/")
            || normalized.hasPrefix(instanceURL.appendingPathComponent("prefix").path + "/")
    }

    @discardableResult
    public static func autoHealPortableInstanceFromSourceFolder(instanceURL: URL) -> [String: Any] {
        if instanceUsesPrivateKnownFolders(instanceURL: instanceURL) {
            return ["inSync": false, "healedFilesCount": 0, "missingInContainer": [], "sizeMismatches": []]
        }
        if !canRepairEntrypoint(instanceURL: instanceURL) {
            return ["inSync": true, "healedFilesCount": 0, "missingInContainer": [], "sizeMismatches": []]
        }
        let fm = FileManager.default
        let primaryAssetDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        let srcFolderOpt = resolveInstanceSourceFolder(instanceURL: instanceURL)

        var healedCount = 0
        var missingInContainer: [String] = []
        var sizeMismatches: [[String: Any]] = []

        if let srcFolderURL = srcFolderOpt {
            healedCount = syncPortableFolderContents(from: srcFolderURL, to: primaryAssetDir)
            let preferred = findBestPrimaryExeInDir(srcFolderURL) ?? ""
            _ = pruneFabricatedExesAndEnsureEmbeddedAliases(
                sourceFolderURL: srcFolderURL,
                primaryAssetDir: primaryAssetDir,
                preferredExeName: preferred
            )
            let rootParts = srcFolderURL.standardizedFileURL.pathComponents.count
            if let enumerator = fm.enumerator(
                at: srcFolderURL,
                includingPropertiesForKeys: [.isRegularFileKey, .fileSizeKey],
                options: [.skipsHiddenFiles]
            ) {
                while let srcItem = enumerator.nextObject() as? URL {
                    let parts = srcItem.standardizedFileURL.pathComponents
                    if parts.count - rootParts > 4 {
                        enumerator.skipDescendants()
                        continue
                    }
                    var isDir: ObjCBool = false
                    guard fm.fileExists(atPath: srcItem.path, isDirectory: &isDir), !isDir.boolValue else { continue }
                    let rel = parts.dropFirst(rootParts).joined(separator: "/").precomposedStringWithCanonicalMapping
                    let low = rel.lowercased()
                    if low.hasSuffix(".ds_store") || low == "ddraw.dll" || low == "ddraw.ini" { continue }
                    let srcSize = ((try? fm.attributesOfItem(atPath: srcItem.path))?[.size] as? UInt64) ?? 0
                    if low.hasSuffix(".exe") && srcSize == 0 { continue }
                    let dstItem = primaryAssetDir.appendingPathComponent(rel)
                    if !fm.fileExists(atPath: dstItem.path) {
                        missingInContainer.append(rel)
                    } else {
                        let dstSize = resolvedFileOrSymlinkTargetSize(at: dstItem)
                        let isSaveDir = low.hasPrefix("savedata/") || low.hasPrefix("save/")
                        if (srcSize > 0 && dstSize == 0) || (!isSaveDir && dstSize != srcSize) {
                            sizeMismatches.append([
                                "relativePath": rel,
                                "sourceBytes": srcSize,
                                "containerBytes": dstSize
                            ])
                        }
                    }
                }
            }
        } else if fm.fileExists(atPath: primaryAssetDir.path),
                  let items = try? fm.contentsOfDirectory(at: primaryAssetDir, includingPropertiesForKeys: [.fileSizeKey], options: [.skipsHiddenFiles]) {
            let exes = items.filter { $0.pathExtension.lowercased() == "exe" }
            let hasNonEmptyExe = exes.contains {
                (((try? fm.attributesOfItem(atPath: $0.path))?[.size] as? UInt64) ?? 0) > 0
            }
            if hasNonEmptyExe {
                for exe in exes {
                    let sz = ((try? fm.attributesOfItem(atPath: exe.path))?[.size] as? UInt64) ?? 0
                    if sz == 0 {
                        try? fm.removeItem(at: exe)
                    }
                }
            }
        }

        return [
            "inSync": missingInContainer.isEmpty && sizeMismatches.isEmpty,
            "healedFilesCount": healedCount,
            "missingInContainer": missingInContainer,
            "sizeMismatches": sizeMismatches
        ]
    }

    @discardableResult
    public static func synchronizeInstanceEntrypoints(
        instanceURL: URL,
        explicitTargetExe: String? = nil
    ) -> [String: Any]? {
        if instanceUsesPrivateKnownFolders(instanceURL: instanceURL) { return nil }
        if !canRepairEntrypoint(instanceURL: instanceURL) { return nil }
        let fm = FileManager.default
        let instanceID = instanceURL.lastPathComponent
        let primaryDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        let regURL = instanceURL.appendingPathComponent("registrations.json")

        // Repair a store launcher's registration, and one that names an installer utility
        // (`__Installer/*` and the like), in registrations.json and compatibility-recipe.json.
        _ = Self.healExcludedInstallerRegistrationsAndRecipe(instanceURL: instanceURL)

        func extractRel(_ raw: String?) -> String? {
            guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
                return nil
            }
            let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")
            if let r = normalized.range(of: "shared/primary-asset/") {
                let after = String(normalized[r.upperBound...]).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                if !after.isEmpty { return after.precomposedStringWithCanonicalMapping }
            }
            if normalized.lowercased().hasPrefix("d:/") {
                let after = String(normalized.dropFirst(3)).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
                if !after.isEmpty,
                   fm.fileExists(atPath: primaryDir.appendingPathComponent(after).path) {
                    return after.precomposedStringWithCanonicalMapping
                }
                return nil
            }
            if !normalized.hasPrefix("/") && !normalized.lowercased().hasPrefix("c:") && normalized.lowercased().hasSuffix(".exe") {
                return normalized.precomposedStringWithCanonicalMapping
            }
            return nil
        }

        func candidateValid(_ rel: String) -> Bool {
            if !fm.fileExists(atPath: primaryDir.path) { return false }
            let candURL = primaryDir.appendingPathComponent(rel)
            guard fm.fileExists(atPath: candURL.path) else { return false }
            let sz = ((try? fm.attributesOfItem(atPath: candURL.path))?[.size] as? UInt64) ?? 0
            if sz == 0 { return false }
            if isExcludedInstallerOrUtilityExePath(rel) {
                if let best = findBestPrimaryExeInDir(primaryDir),
                   !isExcludedInstallerOrUtilityExePath(best) {
                    return false
                }
            }
            if exeCandidatePenaltyTier(rel) > 0 {
                if let best = findBestPrimaryExeInDir(primaryDir), exeCandidatePenaltyTier(best) == 0 {
                    return false
                }
            }
            if isGenericAutorunStubOrInvalidExe(atPath: candURL.path) {
                if let best = findBestPrimaryExeInDir(primaryDir),
                   !isGenericAutorunStubOrInvalidExe(atPath: primaryDir.appendingPathComponent(best).path) {
                    return false
                }
            }
            return true
        }

        var resolvedRel: String? = nil
        if let exp = extractRel(explicitTargetExe) {
            if !isExcludedInstallerOrUtilityExePath(exp) || candidateValid(exp) {
                resolvedRel = exp
            }
        }
        let recipeURL = instanceURL.appendingPathComponent("compatibility-recipe.json")
        if resolvedRel == nil,
           let rData = try? Data(contentsOf: recipeURL),
           let rObj = try? JSONSerialization.jsonObject(with: rData) as? [String: Any],
           let t = extractRel(rObj["targetExe"] as? String),
           candidateValid(t) {
            resolvedRel = t
        }

        let onboardingURL = instanceURL.appendingPathComponent("onboarding.json")
        let onbObj: [String: Any]? = (try? Data(contentsOf: onboardingURL)).flatMap {
            try? JSONSerialization.jsonObject(with: $0) as? [String: Any]
        }
        if resolvedRel == nil, let onbObj {
            if let paStr = onbObj["primary_asset"] as? String,
               let rel = extractRel(paStr),
               candidateValid(rel) {
                resolvedRel = rel
            } else if let paObj = onbObj["primary_asset"] as? [String: Any] {
                if let rel = extractRel(paObj["entrypoint"] as? String), candidateValid(rel) {
                    resolvedRel = rel
                } else if let rel = extractRel(paObj["path"] as? String), candidateValid(rel) {
                    resolvedRel = rel
                }
            }
        }

        if resolvedRel == nil,
           let srcFolder = resolveInstanceSourceFolder(instanceURL: instanceURL),
           let srcBest = findBestPrimaryExeInDir(srcFolder),
           candidateValid(srcBest) {
            resolvedRel = srcBest
        }
        if resolvedRel == nil, fm.fileExists(atPath: primaryDir.path) {
            resolvedRel = findBestPrimaryExeInDir(primaryDir)
        }

        guard let relExe = resolvedRel, !relExe.isEmpty else { return nil }
        let fullExePath = primaryDir.appendingPathComponent(relExe).path
        let guestExePath = folderAppPath(instanceID: instanceID, relative: relExe)
        let winRel = relExe.replacingOccurrences(of: "/", with: "\\")
        let launchCmd = "D:\\\(winRel)"
        let srcFolderStr = resolveInstanceSourceFolder(instanceURL: instanceURL)?.path

        if var onb = onbObj {
            if onb["primary_asset"] is String {
                onb["primary_asset"] = fullExePath
            } else {
                var pa = (onb["primary_asset"] as? [String: Any]) ?? [:]
                if fm.fileExists(atPath: primaryDir.path) {
                    pa["kind"] = "folder"
                    pa["stored_path"] = "shared/primary-asset"
                }
                pa["entrypoint"] = relExe
                pa["path"] = fullExePath
                if let srcFolderStr { pa["source_path"] = srcFolderStr }
                onb["primary_asset"] = pa
            }
            if var ps = onb["plan_snapshot"] as? [String: Any] {
                ps["launch_command"] = launchCmd
                var psPa = (ps["primary_asset"] as? [String: Any]) ?? [:]
                psPa["entrypoint"] = relExe
                psPa["path"] = fullExePath
                if let srcFolderStr { psPa["source_path"] = srcFolderStr }
                ps["primary_asset"] = psPa
                onb["plan_snapshot"] = ps
            }
            if let out = try? JSONSerialization.data(withJSONObject: onb, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                try? out.write(to: onboardingURL, options: .atomic)
            }
        }

        let storeLauncherIDs = LibraryRules.launcherIDs
        if fm.fileExists(atPath: fullExePath),
           let regData = try? Data(contentsOf: regURL),
           let regJSON = try? JSONSerialization.jsonObject(with: regData) {
            func updateEntry(_ entry: inout [String: Any]) {
                guard canRepairRegistration(entry) else { return }
                if let entryID = entry["id"] as? String, storeLauncherIDs.contains(entryID) {
                    return
                }
                if entry["path"] != nil { entry["path"] = guestExePath }
                if entry["exePath"] != nil { entry["exePath"] = fullExePath }
                if entry["executablePath"] != nil { entry["executablePath"] = fullExePath }
            }
            if var regObj = regJSON as? [String: Any] {
                if var regs = regObj["registrations"] as? [[String: Any]], !regs.isEmpty {
                    let primaryID = (regObj["primary_registration_id"] as? String) ?? "main"
                    if !storeLauncherIDs.contains(primaryID),
                       let idx = regs.firstIndex(where: { ($0["id"] as? String) == primaryID }) {
                        updateEntry(&regs[idx])
                        regObj["registrations"] = regs
                    }
                } else {
                    updateEntry(&regObj)
                }
                if let out = try? JSONSerialization.data(withJSONObject: regObj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                    guard publishRegistrations(out, at: regURL, replacing: regData) else { return nil }
                }
            } else if var regArr = regJSON as? [[String: Any]], !regArr.isEmpty {
                updateEntry(&regArr[0])
                if let out = try? JSONSerialization.data(withJSONObject: regArr, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                    guard publishRegistrations(out, at: regURL, replacing: regData) else { return nil }
                }
            }
        }

        if fm.fileExists(atPath: recipeURL.path),
           let rData = try? Data(contentsOf: recipeURL),
           var rObj = (try? JSONSerialization.jsonObject(with: rData)) as? [String: Any] {
            if (rObj["targetExe"] as? String) != relExe {
                rObj["targetExe"] = relExe
                if let out = try? JSONSerialization.data(withJSONObject: rObj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) {
                    try? out.write(to: recipeURL, options: .atomic)
                }
            }
        }

        var result: [String: Any] = [
            "entrypoint": relExe,
            "relativeExe": relExe,
            "primaryAssetPath": fullExePath,
            "primaryAssetHostPath": fullExePath,
            "launchCommand": launchCmd,
            "guestExePath": guestExePath
        ]
        if let srcFolderStr {
            result["sourceFolderPath"] = srcFolderStr
        }
        return result
    }

    static func pruneFabricatedExesAndEnsureEmbeddedAliases(
        sourceFolderURL: URL,
        primaryAssetDir: URL,
        preferredExeName: String
    ) -> String {
        let fm = FileManager.default
        var allowedExesLower: Set<String> = []
        if let srcItems = try? fm.contentsOfDirectory(at: sourceFolderURL, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            for item in srcItems where item.pathExtension.lowercased() == "exe" {
                let sz = ((try? fm.attributesOfItem(atPath: item.path))?[.size] as? UInt64) ?? 0
                if sz == 0 { continue }
                let n = item.lastPathComponent.precomposedStringWithCanonicalMapping.lowercased()
                allowedExesLower.insert(n)
                if exeCandidatePenaltyTier(n) == 0 {
                    for child in extractEmbeddedPEChildExeNames(atPath: item.path) {
                        allowedExesLower.insert(child.precomposedStringWithCanonicalMapping.lowercased())
                    }
                }
            }
        }
        if !allowedExesLower.isEmpty,
           let dstItems = try? fm.contentsOfDirectory(at: primaryAssetDir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            for item in dstItems where item.pathExtension.lowercased() == "exe" {
                let n = item.lastPathComponent.precomposedStringWithCanonicalMapping.lowercased()
                let sz = ((try? fm.attributesOfItem(atPath: item.path))?[.size] as? UInt64) ?? 0
                if n != "primary-installer.exe" && (!allowedExesLower.contains(n) || sz == 0) {
                    try? fm.removeItem(at: item)
                }
            }
        }

        var effectiveExeName = preferredExeName.precomposedStringWithCanonicalMapping
        let preferredURL = primaryAssetDir.appendingPathComponent(effectiveExeName)
        let preferredValid = !effectiveExeName.isEmpty
            && fm.fileExists(atPath: preferredURL.path)
            && effectiveExeName.lowercased() != "primary-installer.exe"
            && !isGenericAutorunStubOrInvalidExe(atPath: preferredURL.path)
            && exeCandidatePenaltyTier(effectiveExeName) == 0
        if !preferredValid {
            if let best = findBestPrimaryExeInDir(sourceFolderURL) ?? findBestPrimaryExeInDir(primaryAssetDir) {
                effectiveExeName = best
            }
        }

        ensureEmbeddedAliases(in: primaryAssetDir, executable: effectiveExeName)
        return effectiveExeName
    }

    public static func ensureEmbeddedAliases(in primaryAssetDir: URL, executable effectiveExeName: String) {
        let fm = FileManager.default
        let source = primaryAssetDir.appendingPathComponent(effectiveExeName)
        guard !isGenericAutorunStubOrInvalidExe(atPath: source.path),
              let entries = try? fm.contentsOfDirectory(atPath: primaryAssetDir.path)
        else { return }
        let existing = Set(entries.map { $0.lowercased() })
        for child in extractEmbeddedPEChildExeNames(atPath: source.path) {
            if existing.contains(child.lowercased()) { continue }
            let alias = primaryAssetDir.appendingPathComponent(child)
            // A guessed alias cannot replace an existing program or link.
            let temporary = primaryAssetDir.appendingPathComponent(".alias-" + UUID().uuidString)
            do {
                try fm.copyItem(at: source.resolvingSymlinksInPath(), to: temporary)
                defer { try? fm.removeItem(at: temporary) }
                makeTreeUserWritable(at: temporary)
                _ = renamex_np(temporary.path, alias.path, UInt32(RENAME_EXCL))
            } catch { continue }
        }
    }

    // Only the explicit open command may stage files and switch the program.
    // Inspecting a candidate must leave the existing app untouched.
    func prepareSelectedPortableExecutable(
        instanceURL: URL,
        sourceFolderURL: URL,
        exeName: String,
        displayName: String
    ) -> Bool {
        guard !Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL) else { return false }
        let primaryAssetDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
        _ = Self.syncPortableFolderContents(from: sourceFolderURL, to: primaryAssetDir)
        let effectiveExeName = exeName.precomposedStringWithCanonicalMapping
        guard FileManager.default.fileExists(atPath: primaryAssetDir.appendingPathComponent(effectiveExeName).path),
              updateInstancePrimaryRegistration(
                instanceID: instanceURL.lastPathComponent,
                label: displayName,
                guestTargetPath: Self.folderAppPath(instanceID: instanceURL.lastPathComponent, relative: effectiveExeName)
              ) else { return false }
        Self.ensureEmbeddedAliases(in: primaryAssetDir, executable: effectiveExeName)
        let canonicalSrc = sourceFolderURL.standardizedFileURL.resolvingSymlinksInPath().path.precomposedStringWithCanonicalMapping
        try? (canonicalSrc + "\n").write(
            to: instanceURL.appendingPathComponent("source-folder.txt"),
            atomically: true,
            encoding: .utf8
        )
        let onboardingURL = instanceURL.appendingPathComponent("onboarding.json")
        if let onbData = try? Data(contentsOf: onboardingURL),
           var onbObj = (try? JSONSerialization.jsonObject(with: onbData)) as? [String: Any] {
            var pa = (onbObj["primary_asset"] as? [String: Any]) ?? [:]
            pa["kind"] = "folder"
            pa["stored_path"] = "shared/primary-asset"
            pa["entrypoint"] = effectiveExeName
            pa["display_name"] = displayName
            pa["source_path"] = canonicalSrc
            onbObj["primary_asset"] = pa
            onbObj["state"] = "completed"
            if let updatedOnb = try? JSONSerialization.data(withJSONObject: onbObj, options: [.prettyPrinted, .sortedKeys]) {
                try? updatedOnb.write(to: onboardingURL, options: .atomic)
            }
        }
        _ = instanceUsesHostMetalEngine(instanceID: instanceURL.lastPathComponent)
        return true
    }

    func isCommonLooseDirectory(_ dirURL: URL) -> Bool {
        let path = dirURL.standardizedFileURL.resolvingSymlinksInPath().path.precomposedStringWithCanonicalMapping
        let home = FileManager.default.homeDirectoryForCurrentUser
            .standardizedFileURL
            .resolvingSymlinksInPath()
            .path
            .precomposedStringWithCanonicalMapping
        let commonPaths: Set<String> = [
            home,
            "\(home)/Downloads",
            "\(home)/Desktop",
            "\(home)/Documents",
            "/tmp",
            "/private/tmp",
            "/var/tmp",
            "/Applications"
        ]
        return commonPaths.contains(path)
    }

    func exeLooksLikeInstaller(exeName: String, isLooseInCommonDir: Bool, folderURL: URL) -> Bool {
        let lower = exeName.lowercased()
        if lower.hasSuffix(".msi") { return true }
        let installerTokens = ["setup", "install", "installer", "patch", "update", "redist", "vcredist", "autorun"]
        if installerTokens.contains(where: { lower.contains($0) }) {
            return true
        }
        if isLooseInCommonDir {
            return true
        }
        return false
    }
}
