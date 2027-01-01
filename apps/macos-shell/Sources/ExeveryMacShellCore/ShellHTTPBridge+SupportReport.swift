import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    func collectDirectoryBlueprintAndExecutables(
        instanceURL: URL?,
        primaryExeHostPath: String?
    ) -> (stagedFiles: [String], directoryBlueprint: [String: Any], executables: [[String: Any]]) {
        let fm = FileManager.default
        let cp949Encoding = CFStringConvertEncodingToNSStringEncoding(CFStringEncoding(0x0422))
        var stagedRelPaths: [String] = []
        var stagedFileEntries: [[String: Any]] = []
        var sourceFolderFileEntries: [[String: Any]] = []
        var configFiles: [String: String] = [:]
        var peCandidatePaths: [(hostPath: String, relativePath: String)] = []
        var peSeenHostPaths: Set<String> = []
        var subdirsMap: [String: (fileCount: Int, totalBytes: Int, sampleFiles: [String])] = [:]

        func addPECandidate(hostPath: String, relativePath: String, prioritize: Bool = false) {
            let std = URL(fileURLWithPath: hostPath).standardizedFileURL.path
            guard !peSeenHostPaths.contains(std), fm.fileExists(atPath: hostPath) else { return }
            peSeenHostPaths.insert(std)
            if prioritize {
                peCandidatePaths.insert((hostPath: hostPath, relativePath: relativePath), at: 0)
            } else {
                peCandidatePaths.append((hostPath: hostPath, relativePath: relativePath))
            }
        }

        if let primaryExeHostPath, !primaryExeHostPath.isEmpty, fm.fileExists(atPath: primaryExeHostPath) {
            let relName: String = {
                if let instanceURL {
                    let primaryRoot = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true).standardizedFileURL.path
                    let stdExe = URL(fileURLWithPath: primaryExeHostPath).standardizedFileURL.path
                    if stdExe.hasPrefix(primaryRoot + "/") {
                        return String(stdExe.dropFirst(primaryRoot.count + 1))
                    }
                }
                return URL(fileURLWithPath: primaryExeHostPath).lastPathComponent
            }()
            addPECandidate(hostPath: primaryExeHostPath, relativePath: Self.scrubSupportReportText(relName), prioritize: true)
        }

        func isConfigFileCandidate(relativePath: String) -> Bool {
            let lower = relativePath.lowercased()
            let base = (lower as NSString).lastPathComponent
            let ext = (lower as NSString).pathExtension
            if base == "autorun.inf" || base == "ddraw.ini" || base == "source-folder.txt" || base == "locale.txt" {
                return true
            }
            if lower.hasPrefix("errors/") && ext == "txt" {
                return true
            }
            return ["inf", "ini", "cfg", "bat", "cmd", "reg", "opt", "conf"].contains(ext)
                || (ext == "txt" && (base.contains("error") || base.contains("log") || base.contains("readme") || base.contains("config")))
        }

        func readScrubbedSmallText(at url: URL, maxBytes: Int = 8192) -> String? {
            guard !Self.isExcludedDiagnosticPath(url.path),
                  let handle = try? FileHandle(forReadingFrom: url) else { return nil }
            defer { try? handle.close() }
            guard let chunk = try? handle.read(upToCount: maxBytes), !chunk.isEmpty else { return nil }
            let decoded = String(data: chunk, encoding: .utf8)
                ?? (NSString(data: chunk, encoding: cp949Encoding) as String?)
                ?? String(data: chunk, encoding: .isoLatin1)
            guard let decoded else { return nil }
            return Self.scrubSupportReportText(decoded)
        }

        func scanFolder(_ rootURL: URL, sourceLabel: String) -> [[String: Any]] {
            var entries: [[String: Any]] = []
            guard fm.fileExists(atPath: rootURL.path),
                  let enumerator = fm.enumerator(
                      at: rootURL,
                      includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey, .fileSizeKey],
                      options: [.skipsHiddenFiles]
                  ) else {
                return entries
            }
            let stdRootPath = rootURL.standardizedFileURL.path
            for case let fileURL as URL in enumerator {
                if entries.count >= 512 { break }
                if Self.isExcludedDiagnosticPath(fileURL.path) { continue }
                let stdFull = fileURL.standardizedFileURL.path
                let rel = stdFull.hasPrefix(stdRootPath + "/")
                    ? String(stdFull.dropFirst(stdRootPath.count + 1))
                    : fileURL.lastPathComponent
                let scrubbedRel = Self.scrubSupportReportText(rel)

                let resValues = try? fileURL.resourceValues(forKeys: [.isRegularFileKey, .isDirectoryKey])
                if resValues?.isDirectory == true {
                    if sourceLabel == "staged", !scrubbedRel.isEmpty {
                        if subdirsMap[scrubbedRel] == nil {
                            subdirsMap[scrubbedRel] = (fileCount: 0, totalBytes: 0, sampleFiles: [])
                        }
                    }
                    continue
                }
                guard resValues?.isRegularFile == true else {
                    continue
                }
                let fullPath = fileURL.path
                let attrs = (try? fm.attributesOfItem(atPath: fullPath)) ?? [:]
                let size = (attrs[.size] as? NSNumber)?.intValue ?? 0
                let perms = (attrs[.posixPermissions] as? NSNumber)?.intValue ?? 0o644
                let modeStr = String(format: "%04o", perms & 0o7777)
                let isRO = (perms & 0o200) == 0
                let ext = fileURL.pathExtension.lowercased()

                entries.append([
                    "relativePath": scrubbedRel,
                    "byteSize": size,
                    "mode": modeStr,
                    "fileExtension": ext,
                    "isReadOnly": isRO,
                    "unicodeNormalization": Self.classifyUnicodeNormalization(rel),
                    "source": sourceLabel
                ])

                if sourceLabel == "staged" {
                    stagedRelPaths.append(scrubbedRel)
                    let parentDir = (scrubbedRel as NSString).deletingLastPathComponent
                    if !parentDir.isEmpty && parentDir != "." {
                        var current = subdirsMap[parentDir] ?? (fileCount: 0, totalBytes: 0, sampleFiles: [])
                        current.fileCount += 1
                        current.totalBytes += size
                        if current.sampleFiles.count < 16 {
                            current.sampleFiles.append(scrubbedRel)
                        }
                        subdirsMap[parentDir] = current
                    }
                }

                if (ext == "exe" || ext == "dll") && peCandidatePaths.count < 32 {
                    addPECandidate(hostPath: fullPath, relativePath: scrubbedRel)
                }

                if isConfigFileCandidate(relativePath: rel) && configFiles.count < 32 {
                    if configFiles[scrubbedRel] == nil, let text = readScrubbedSmallText(at: fileURL) {
                        configFiles[scrubbedRel] = text
                    }
                }
            }
            return entries
        }

        var sourceFolderScrubbed: String? = nil
        var ddrawIniSummary: [String: Any] = ["exists": false, "hasBackup": false, "sections": [:] as [String: Any], "duplicateKeysDetected": [] as [String]]
        var scannedPathScrubbed = ""
        let scannedAtISO = ISO8601DateFormatter().string(from: Date())

        if let instanceURL {
            let primaryAssetURL = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
            scannedPathScrubbed = Self.scrubSupportReportText(primaryAssetURL.path)
            stagedFileEntries = scanFolder(primaryAssetURL, sourceLabel: "staged")

            let primaryStem = primaryExeHostPath.map {
                ((URL(fileURLWithPath: $0).lastPathComponent as NSString).deletingPathExtension)
            }
            ddrawIniSummary = Self.inspectDdrawIniSummary(
                at: primaryAssetURL.appendingPathComponent("ddraw.ini"),
                targetExeStem: primaryStem
            )

            // The report already includes the structured recipe. A second, raw
            // copy here would restore fields omitted from that object.
            if let srcURL = Self.resolveInstanceSourceFolder(instanceURL: instanceURL) {
                let scrubbed = Self.scrubSupportReportText(srcURL.path)
                sourceFolderScrubbed = scrubbed
                configFiles["source-folder.txt"] = scrubbed
                if srcURL.standardizedFileURL != primaryAssetURL.standardizedFileURL {
                    sourceFolderFileEntries = scanFolder(srcURL, sourceLabel: "sourceFolder")
                }
            } else {
                let sourceFolderFile = instanceURL.appendingPathComponent("source-folder.txt")
                if let rawSrc = try? String(contentsOf: sourceFolderFile, encoding: .utf8) {
                    let trimmed = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !trimmed.isEmpty {
                        let scrubbed = Self.scrubSupportReportText(trimmed)
                        sourceFolderScrubbed = scrubbed
                        configFiles["source-folder.txt"] = scrubbed
                    }
                }
            }
            let errorsDir = instanceURL.appendingPathComponent("Errors", isDirectory: true)
            if fm.fileExists(atPath: errorsDir.path),
               let errFiles = try? fm.contentsOfDirectory(at: errorsDir, includingPropertiesForKeys: nil) {
                for errFile in errFiles.prefix(8) where errFile.pathExtension.lowercased() == "txt" {
                    let key = "Errors/\(errFile.lastPathComponent)"
                    if configFiles[key] == nil, let text = readScrubbedSmallText(at: errFile) {
                        configFiles[key] = text
                    }
                }
            }
        }

        stagedRelPaths.sort()
        let subdirectories: [[String: Any]] = subdirsMap.keys.sorted().map { relDir in
            let info = subdirsMap[relDir]!
            return [
                "relativePath": relDir,
                "fileCount": info.fileCount,
                "totalBytes": info.totalBytes,
                "sampleFiles": info.sampleFiles.sorted()
            ]
        }

        var sourceFolderComparison: [[String: Any]] = []
        if !sourceFolderFileEntries.isEmpty {
            var stagedSizeByRel: [String: Int] = [:]
            for entry in stagedFileEntries {
                if let rel = entry["relativePath"] as? String,
                   let sz = (entry["byteSize"] as? NSNumber)?.intValue {
                    stagedSizeByRel[rel] = sz
                }
            }
            for srcEntry in sourceFolderFileEntries {
                guard let rel = srcEntry["relativePath"] as? String,
                      let srcBytes = (srcEntry["byteSize"] as? NSNumber)?.intValue else { continue }
                let stagedBytes = stagedSizeByRel[rel]
                let status: String
                if let sb = stagedBytes {
                    if sb == 0 && srcBytes > 0 {
                        status = "zero_byte_in_staged"
                    } else if sb != srcBytes {
                        status = "size_mismatch"
                    } else {
                        status = "synced"
                    }
                } else {
                    status = "missing_in_staged"
                }
                if sourceFolderComparison.count < 128 {
                    sourceFolderComparison.append([
                        "relativePath": rel,
                        "stagedBytes": stagedBytes ?? 0,
                        "sourceBytes": srcBytes,
                        "status": status
                    ])
                }
            }
        }

        let executables: [[String: Any]] = peCandidatePaths.prefix(32).map { item in
            Self.inspectPEBlueprint(atPath: item.hostPath, relativePath: item.relativePath)
        }

        var directoryBlueprint: [String: Any] = [
            "scannedAt": scannedAtISO,
            "scannedPath": scannedPathScrubbed,
            "files": stagedFileEntries + sourceFolderFileEntries,
            "stagedFiles": stagedFileEntries,
            "sourceFolderFiles": sourceFolderFileEntries,
            "subdirectories": subdirectories,
            "sourceFolderComparison": sourceFolderComparison,
            "ddrawIniSummary": ddrawIniSummary,
            "configFiles": configFiles
        ]
        if let sourceFolderScrubbed {
            directoryBlueprint["sourceFolder"] = sourceFolderScrubbed
        }

        return (stagedRelPaths, directoryBlueprint, executables)
    }

    func collectPrefixDosdevicesAndHealth(
        candidatePrefixes: [URL]
    ) -> (
        dosdevices: [String: String],
        system32Kernel32Exists: Bool,
        syswow64Kernel32Exists: Bool,
        coreDllStatus: [String: [String: Bool]],
        registryKeys: [String: String]
    ) {
        let fm = FileManager.default
        var dosdevices: [String: String] = [:]
        var system32Kernel32Exists = false
        var syswow64Kernel32Exists = false

        let trackedCoreDlls = ["kernel32.dll", "ntdll.dll", "ddraw.dll", "d3d9.dll", "dxgi.dll"]
        var system32Map: [String: Bool] = [:]
        var syswow64Map: [String: Bool] = [:]
        for dll in trackedCoreDlls {
            system32Map[dll] = false
            syswow64Map[dll] = false
        }
        var registryKeys: [String: String] = [:]

        func fileExistsCaseInsensitive(in dirURL: URL, fileName: String) -> Bool {
            let direct = dirURL.appendingPathComponent(fileName).path
            if fm.fileExists(atPath: direct) {
                return true
            }
            guard let items = try? fm.contentsOfDirectory(atPath: dirURL.path) else {
                return false
            }
            let targetLower = fileName.lowercased()
            return items.contains { $0.lowercased() == targetLower }
        }

        for prefixURL in candidatePrefixes {
            let dosURL = prefixURL.appendingPathComponent("dosdevices", isDirectory: true)
            if let entries = try? fm.contentsOfDirectory(atPath: dosURL.path) {
                for entry in entries.sorted() where !entry.hasPrefix(".") {
                    if dosdevices[entry] != nil { continue }
                    let entryPath = dosURL.appendingPathComponent(entry).path
                    if let dest = try? fm.destinationOfSymbolicLink(atPath: entryPath) {
                        dosdevices[entry] = Self.scrubSupportReportText(dest)
                    } else {
                        let resolved = URL(fileURLWithPath: entryPath).resolvingSymlinksInPath().path
                        dosdevices[entry] = Self.scrubSupportReportText(resolved)
                    }
                }
            }

            let driveCURL = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
            let windowsCandidates = [
                driveCURL.appendingPathComponent("windows", isDirectory: true),
                driveCURL.appendingPathComponent("Windows", isDirectory: true)
            ]
            for winURL in windowsCandidates where fm.fileExists(atPath: winURL.path) {
                let sys32URL = winURL.appendingPathComponent("system32", isDirectory: true)
                let syswow64URL = winURL.appendingPathComponent("syswow64", isDirectory: true)
                if fm.fileExists(atPath: sys32URL.path) {
                    for dll in trackedCoreDlls where system32Map[dll] != true {
                        if fileExistsCaseInsensitive(in: sys32URL, fileName: dll) {
                            system32Map[dll] = true
                        }
                    }
                }
                if fm.fileExists(atPath: syswow64URL.path) {
                    for dll in trackedCoreDlls where syswow64Map[dll] != true {
                        if fileExistsCaseInsensitive(in: syswow64URL, fileName: dll) {
                            syswow64Map[dll] = true
                        }
                    }
                }
            }

            for regFile in ["system.reg", "user.reg"] {
                let regURL = prefixURL.appendingPathComponent(regFile)
                guard fm.fileExists(atPath: regURL.path),
                      let rawReg = (try? String(contentsOf: regURL, encoding: .utf8)) ?? (try? String(contentsOf: regURL, encoding: .isoLatin1))
                else { continue }
                var currentSection = ""
                for rawLine in rawReg.components(separatedBy: .newlines) {
                    let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                    if line.hasPrefix("[") {
                        currentSection = line
                        continue
                    }
                    let lowerSec = currentSection.lowercased()
                    if lowerSec.contains("mounteddevices") || lowerSec.contains("directdraw") || lowerSec.contains("dlloverrides") || (lowerSec.contains("currentversion") && line.lowercased().contains("version")) {
                        if line.contains("="), registryKeys.count < 48 {
                            let scrubbedLine = Self.scrubSupportReportText(line)
                            let key = "\(regFile):\(Self.scrubSupportReportText(currentSection))"
                            if let existing = registryKeys[key] {
                                if existing.count < 1024 {
                                    registryKeys[key] = existing + "\n" + scrubbedLine
                                }
                            } else {
                                registryKeys[key] = scrubbedLine
                            }
                        }
                    }
                }
            }
        }

        system32Kernel32Exists = system32Map["kernel32.dll"] == true
        syswow64Kernel32Exists = syswow64Map["kernel32.dll"] == true

        return (
            dosdevices: dosdevices,
            system32Kernel32Exists: system32Kernel32Exists,
            syswow64Kernel32Exists: syswow64Kernel32Exists,
            coreDllStatus: [
                "system32": system32Map,
                "syswow64": syswow64Map
            ],
            registryKeys: registryKeys
        )
    }

    private static func reportRegistrationPaths(_ registrations: Any) -> [(id: String, path: String)] {
        let object = registrations as? [String: Any]
        let rows = object?["registrations"] as? [[String: Any]] ?? registrations as? [[String: Any]] ?? []
        return rows.compactMap { row in
            guard let id = row["id"] as? String,
                  let path = (row["path"] ?? row["target_path"] ?? row["target"]) as? String else { return nil }
            return (id, path)
        }
    }

    /// Each registration has its own launch log. A shared launcher name
    /// alone cannot identify which registered game a report is about.
    public static func reportRegistration(
        _ target: String, in registrations: Any, prefixPath: String? = nil
    ) -> String? {
        if target.isEmpty { return (registrations as? [String: Any])?["primary_registration_id"] as? String }
        // The executable may already be resolved on the Mac. Map only this instance's drive.
        let driveC = prefixPath.map { $0 + "/drive_c/" }
        func name(_ path: String) -> String {
            let normalized = path.replacingOccurrences(of: "\\", with: "/")
            if let driveC, normalized.hasPrefix(driveC) {
                return "c:/" + normalized.dropFirst(driveC.count).lowercased()
            }
            return normalized.lowercased()
        }
        let program = name(target)
        let paths = reportRegistrationPaths(registrations).map { ($0.id, name($0.path)) }
        let exact = paths.filter { $0.1 == program }
        if exact.count == 1 { return exact[0].0 }
        let file = paths.filter { _, path in
            // Only fall back to a filename if a directory was omitted.
            (!program.contains("/") || !path.contains("/")) &&
                path.split(separator: "/").last == program.split(separator: "/").last
        }
        return file.count == 1 ? file[0].0 : nil
    }

    public static func reportLogFiles(_ files: [URL], registrationID: String?) -> [URL] {
        guard files.contains(where: { $0.lastPathComponent.hasPrefix("metal-launch-") }) else { return files }
        // Legacy logs without a registration cannot be attributed once there are named logs.
        let selected = registrationID.map { "metal-launch-\($0).log" }
        return files.filter { $0.lastPathComponent == selected || $0.lastPathComponent == "install.log" }
    }

    func collectInstanceLogsForSupportReport(
        instanceURL: URL?,
        registrationID: String?
    ) -> (
        metalLaunchLog: String,
        launchLog: String,
        installLog: String,
        stderrTail: String,
        missingDlls: [String],
        wineLoaderErrors: [String],
        crashBacktraces: [String]
    ) {
        let fm = FileManager.default
        let dataRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
        var candidateLogURLs: [URL] = []
        var seenPaths: Set<String> = []

        func appendLogs(in dirURL: URL) {
            guard fm.fileExists(atPath: dirURL.path),
                  let enumerator = fm.enumerator(
                      at: dirURL,
                      includingPropertiesForKeys: [.isRegularFileKey],
                      options: [.skipsHiddenFiles]
                  ) else { return }
            for case let fileURL as URL in enumerator {
                if Self.isExcludedDiagnosticPath(fileURL.path) { continue }
                let ext = fileURL.pathExtension.lowercased()
                let name = fileURL.lastPathComponent.lowercased()
                guard ext == "log" || name.hasSuffix(".log") else { continue }
                let std = fileURL.standardizedFileURL.path
                if !seenPaths.contains(std) {
                    seenPaths.insert(std)
                    candidateLogURLs.append(fileURL)
                }
            }
        }

        if let instanceURL {
            appendLogs(in: instanceURL.appendingPathComponent("logs", isDirectory: true))
            for directName in ["metal-launch.log", "launch.log", "install.log"] {
                let directURL = instanceURL.appendingPathComponent(directName)
                if fm.fileExists(atPath: directURL.path) {
                    let std = directURL.standardizedFileURL.path
                    if !seenPaths.contains(std) {
                        seenPaths.insert(std)
                        candidateLogURLs.append(directURL)
                    }
                }
            }
        }
        if instanceURL == nil {
            appendLogs(in: dataRoot.appendingPathComponent("logs", isDirectory: true))
        } else {
            candidateLogURLs = Self.reportLogFiles(candidateLogURLs, registrationID: registrationID)
        }

        candidateLogURLs.sort { a, b in
            let dateA = (try? a.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
            let dateB = (try? b.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
            if dateA != dateB {
                return dateA < dateB
            }
            return a.path < b.path
        }

        func readTailText(of url: URL) -> String? {
            guard let lines = Self.readDiagnosticTail(url, window: 16 * 1024) else { return nil }
            let cleaned = lines.joined(separator: "\n").replacingOccurrences(of: "\0", with: "")
            return Self.scrubSupportReportText(cleaned.trimmingCharacters(in: .whitespacesAndNewlines))
        }

        var metalLaunchChunks: [String] = []
        var launchChunks: [String] = []
        var installChunks: [String] = []
        var stderrLines: [String] = []
        var missingDlls: [String] = []
        var missingDllSet: Set<String> = []
        var wineLoaderErrors: [String] = []
        var crashBacktraces: [String] = []

        let missingDllRegex = try? NSRegularExpression(
            pattern: #"(?:could not load|import_dll\s+Library)\s+([A-Za-z0-9_.\-]+\.dll)"#,
            options: [.caseInsensitive]
        )

        for fileURL in candidateLogURLs {
            guard let text = readTailText(of: fileURL) else { continue }
            let nameLower = fileURL.lastPathComponent.lowercased()
            if nameLower.contains("metal-launch") || nameLower.contains("metal") {
                metalLaunchChunks.append(text)
            } else if nameLower.contains("install") {
                installChunks.append(text)
            } else if nameLower.contains("launch") || nameLower.contains("open") {
                launchChunks.append(text)
            } else {
                launchChunks.append(text)
            }

            for rawLine in text.components(separatedBy: .newlines) {
                let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                if line.isEmpty { continue }
                let lower = line.lowercased()
                let isPubBlocked = Self.isPublisherBlockedWineProtonText(line)
                if lower.contains("err:") || lower.contains("error") || lower.contains("failed") || lower.contains("c0000135") || lower.contains("exception") || isPubBlocked {
                    stderrLines.append(line)
                }
                if isPubBlocked {
                    let diagLine = "\(Self.publisherBlockedWineProtonCode): \(Self.publisherBlockedWineProtonMessage)"
                    if !wineLoaderErrors.contains(line) && wineLoaderErrors.count < 32 {
                        wineLoaderErrors.append(line)
                    }
                    if !wineLoaderErrors.contains(diagLine) {
                        wineLoaderErrors.insert(diagLine, at: 0)
                    }
                }
                if lower.contains("c0000135") || lower.contains("could not load") || lower.contains("import_dll") || lower.contains("failed to open") {
                    if wineLoaderErrors.count < 32 {
                        wineLoaderErrors.append(line)
                    }
                    if lower.contains("kernel32.dll") && !missingDllSet.contains("kernel32.dll") {
                        missingDllSet.insert("kernel32.dll")
                        missingDlls.append("kernel32.dll")
                    }
                    let nsRange = NSRange(line.startIndex..., in: line)
                    if let matches = missingDllRegex?.matches(in: line, options: [], range: nsRange) {
                        for m in matches where m.numberOfRanges > 1 {
                            if let r = Range(m.range(at: 1), in: line) {
                                let dll = String(line[r]).lowercased()
                                if !missingDllSet.contains(dll) {
                                    missingDllSet.insert(dll)
                                    missingDlls.append(dll)
                                }
                            }
                        }
                    }
                }
                if lower.contains("unhandled exception") || lower.contains("page fault") || lower.contains("backtrace:") || lower.contains("seh:") {
                    if crashBacktraces.count < 32 {
                        crashBacktraces.append(line)
                    }
                }
            }
        }

        let metalLaunchLog = metalLaunchChunks.joined(separator: "\n")
        let launchLog = launchChunks.joined(separator: "\n")
        let installLog = installChunks.joined(separator: "\n")
        let stderrTail = Array(stderrLines.suffix(50)).joined(separator: "\n")

        return (
            metalLaunchLog: metalLaunchLog,
            launchLog: launchLog,
            installLog: installLog,
            stderrTail: stderrTail,
            missingDlls: missingDlls,
            wineLoaderErrors: wineLoaderErrors,
            crashBacktraces: crashBacktraces
        )
    }

    public func collectDiagnosticSnapshotPayload(url: URL, body: Data?) -> [String: Any] {
        let fm = FileManager.default
        let reqObj = jsonObject(in: body) ?? [:]

        let requestedInstanceID = trimmedString("instanceId", in: reqObj)
            ?? trimmedString("instance_id", in: reqObj)
            ?? queryValue("instanceId", in: url)?.trimmingCharacters(in: .whitespacesAndNewlines)
            ?? queryValue("instance_id", in: url)?.trimmingCharacters(in: .whitespacesAndNewlines)

        let instancesRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)

        var resolvedInstanceID = requestedInstanceID?.isEmpty == false ? requestedInstanceID! : ""
        if resolvedInstanceID.isEmpty,
           let items = try? fm.contentsOfDirectory(atPath: instancesRoot.path) {
            let candidates = items.filter { !$0.hasPrefix(".") && !$0.hasPrefix("quick-run.") }.sorted()
            if let first = candidates.first {
                resolvedInstanceID = first
            }
        }

        let instanceURL: URL? = resolvedInstanceID.isEmpty
            ? nil
            : ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: resolvedInstanceID)

        let instanceObj: [String: Any]? = instanceURL.flatMap { url in
            guard let data = try? Data(contentsOf: url.appendingPathComponent("instance.json")) else { return nil }
            return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        }

        let containerCfg = (instanceObj?["container_config"] as? [String: Any]).map {
            Self.normalizeContainerConfigForWebUI($0)
        } ?? [:]

        let compatibilityRecipeObj: [String: Any] = {
            guard let instanceURL,
                  let data = try? Data(contentsOf: instanceURL.appendingPathComponent("compatibility-recipe.json")),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                return [:]
            }
            return (Self.scrubSupportReportJSONObject(obj) as? [String: Any]) ?? obj
        }()

        let appName = trimmedString("appName", in: reqObj)
            ?? trimmedString("app_name", in: reqObj)
            ?? (instanceObj?["display_name"] as? String)
            ?? (instanceObj?["name"] as? String)
            ?? (instanceObj?["profile_slug"] as? String)
            ?? (resolvedInstanceID.isEmpty ? "Exevery" : resolvedInstanceID)

        let engineBackend = trimmedString("engineBackend", in: reqObj)
            ?? (containerCfg["engine_backend"] as? String)
            ?? (instanceObj?["engine_backend"] as? String)
            ?? "host-metal-v1"

        let renderer = trimmedString("renderer", in: reqObj)
            ?? trimmedString("renderer", in: compatibilityRecipeObj)
            ?? (containerCfg["graphics_backend"] as? String)
            ?? "dxmt"

        var locale = trimmedString("locale", in: reqObj)
            ?? trimmedString("locale", in: compatibilityRecipeObj)
            ?? ""
        if locale.isEmpty, let instanceURL,
           let rawLoc = try? String(contentsOf: instanceURL.appendingPathComponent("locale.txt"), encoding: .utf8) {
            locale = rawLoc.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if locale.isEmpty {
            locale = (containerCfg["locale"] as? String) ?? "auto"
        }

        let rawRegistrations: Any = {
            guard let instanceURL,
                  let data = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")),
                  let obj = try? JSONSerialization.jsonObject(with: data) else {
                return [:] as [String: Any]
            }
            return obj
        }()
        let registrationsConfig = Self.scrubSupportReportJSONObject(rawRegistrations)
        let requestedRegistrationID = trimmedString("registrationId", in: reqObj)
            ?? trimmedString("registration_id", in: reqObj)
        let prefixPath = instanceURL.map { Self.hostMetalPrefixPath(instanceURL: $0, instance: instanceObj) }
        let requestedPath = requestedRegistrationID.flatMap { id in
            Self.reportRegistrationPaths(rawRegistrations).first { $0.id == id }?.path
        }
        let primaryExeHostPath = instanceURL.flatMap { url -> String? in
            guard requestedRegistrationID != nil else { return resolveHostExecutablePath(instanceURL: url) }
            // A missing executable must not redirect the report to the primary app.
            guard let requestedPath, let prefixPath else { return nil }
            return resolveWindowsOrGuestPathToHostPath(rawPath: requestedPath, instanceURL: url, prefixPath: prefixPath)
        }
        let rawLaunchTarget: String
        if let target = trimmedString("launchTarget", in: reqObj) {
            rawLaunchTarget = target
        } else if requestedRegistrationID != nil {
            rawLaunchTarget = primaryExeHostPath ?? requestedPath ?? ""
        } else {
            rawLaunchTarget = trimmedString("targetExe", in: compatibilityRecipeObj)
                ?? instanceURL.flatMap { folderPrimaryAssetEntrypoint(instanceURL: $0) }
                ?? primaryExeHostPath
                ?? ""
        }
        let launchTarget = Self.scrubSupportReportText(rawLaunchTarget)

        let onboardingConfig: Any = {
            guard let instanceURL,
                  let data = try? Data(contentsOf: instanceURL.appendingPathComponent("onboarding.json")),
                  let obj = try? JSONSerialization.jsonObject(with: data) else {
                return [:] as [String: Any]
            }
            return Self.scrubSupportReportJSONObject(obj)
        }()

        let registrationID = requestedRegistrationID ?? Self.reportRegistration(
            rawLaunchTarget, in: rawRegistrations,
            prefixPath: prefixPath
        )

        let candidatePrefixes = resolveCandidatePrefixDirectories(instanceURL: instanceURL, instanceObj: instanceObj)
        let prefixHealth = collectPrefixDosdevicesAndHealth(candidatePrefixes: candidatePrefixes)
        let dirAndExes = collectDirectoryBlueprintAndExecutables(
            instanceURL: instanceURL,
            primaryExeHostPath: primaryExeHostPath
        )
        let logsInfo = collectInstanceLogsForSupportReport(
            instanceURL: instanceURL,
            registrationID: registrationID
        )
        let vnEngineInfo = Self.detectVnEngineAndCjkTelemetry(
            instanceURL: instanceURL,
            directoryBlueprint: dirAndExes.directoryBlueprint,
            executables: dirAndExes.executables
        )

        if locale.isEmpty || locale == "auto" {
            if let recLocale = vnEngineInfo["recommendedLocale"] as? String, !recLocale.isEmpty {
                locale = recLocale
            }
        }

        let exitCodeValue: Int = {
            if let num = reqObj["exitCode"] as? NSNumber { return num.intValue }
            if let num = reqObj["exit_code"] as? NSNumber { return num.intValue }
            if logsInfo.metalLaunchLog.lowercased().contains("c0000135") || logsInfo.launchLog.lowercased().contains("c0000135") {
                return 53
            }
            return 0
        }()

        let errorSummary: String = {
            if let explicit = trimmedString("errorSummary", in: reqObj) ?? trimmedString("error_summary", in: reqObj) {
                return Self.scrubSupportReportText(explicit)
            }
            if let firstLoaderErr = logsInfo.wineLoaderErrors.first {
                return Self.scrubSupportReportText(firstLoaderErr)
            }
            if let firstStderr = logsInfo.stderrTail.components(separatedBy: .newlines).first(where: { !$0.isEmpty }) {
                return Self.scrubSupportReportText(firstStderr)
            }
            return ""
        }()

        let userNote = Self.scrubSupportReportText(
            trimmedString("userNote", in: reqObj) ?? trimmedString("user_note", in: reqObj) ?? ""
        )

        let effectiveRtDir = Self.scrubSupportReportText(resolveEffectiveMetalRuntimeDirectory() ?? "")
        let effectiveLCAll: String = {
            let lowerLoc = locale.lowercased()
            if lowerLoc.hasPrefix("ko") { return "ko_KR.UTF-8" }
            if lowerLoc.hasPrefix("ja") { return "ja_JP.UTF-8" }
            if lowerLoc.hasPrefix("zh") { return "zh_CN.UTF-8" }
            return "en_US.UTF-8"
        }()

        let primaryPE = dirAndExes.executables.first ?? [:]
        var peFingerprintDict = primaryPE
        peFingerprintDict["executables"] = dirAndExes.executables

        let rendererRecommendation = Self.computeRecommendedRenderer(
            primaryPE: primaryPE,
            executables: dirAndExes.executables,
            vnEngineInfo: vnEngineInfo,
            configuredRenderer: renderer
        )

        let importedDllsLower = ((primaryPE["importedDlls"] as? [String]) ?? []).map { $0.lowercased() }
        let hasModernD3D = importedDllsLower.contains(where: {
            ["d3d8.dll", "d3d9.dll", "d3d10.dll", "d3d11.dll", "d3d12.dll", "dxgi.dll"].contains($0)
        })
        let isVnDetected = (vnEngineInfo["engine"] as? String) != nil
        let usesCncDdraw = (renderer.lowercased() == "cnc-ddraw")
            || (importedDllsLower.contains("ddraw.dll") && !hasModernD3D && !isVnDetected && renderer.lowercased() != "gdi" && renderer.lowercased() != "wined3d")

        var dllOverrideParts = ["winemenubuilder.exe=d", "mscoree,mshtml=d"]
        if usesCncDdraw {
            dllOverrideParts.append("ddraw=n,b")
        }
        let localProxyDlls = (vnEngineInfo["localProxyDlls"] as? [String]) ?? []
        for stem in localProxyDlls {
            let entry = "\(stem)=n,b"
            if !dllOverrideParts.contains(entry) {
                dllOverrideParts.append(entry)
            }
        }
        let effectiveEnv: [String: String] = [
            "WINEDLLOVERRIDES": dllOverrideParts.joined(separator: ";"),
            "MVK_CONFIG_LOG_LEVEL": "1",
            "WINEDEBUG": "err+all",
            "LC_ALL": effectiveLCAll,
            "LANG": effectiveLCAll,
            "ENGINE_BACKEND": engineBackend,
            "GRAPHICS_BACKEND": renderer,
            "RUNTIME_DIR": effectiveRtDir
        ]

        let filteredMetal = Self.filterMeaningfulRuntimeLogLines(rawLog: logsInfo.metalLaunchLog, maxLines: 60)
        let filteredLaunch = Self.filterMeaningfulRuntimeLogLines(rawLog: logsInfo.launchLog, maxLines: 60)
        var combinedPriority: [String] = []
        for line in filteredMetal.priorityDiagnostics + filteredLaunch.priorityDiagnostics {
            if !combinedPriority.contains(line) && combinedPriority.count < 64 {
                combinedPriority.append(line)
            }
        }
        let combinedFilteredTail = [filteredMetal.filteredTail, filteredLaunch.filteredTail]
            .filter { !$0.isEmpty }
            .joined(separator: "\n")

        // Installation metadata cannot establish why this particular launch failed.
        let publisherBlockedWineProton = combinedPriority.contains {
            Self.isPublisherBlockedWineProtonText($0) || $0.contains(Self.publisherBlockedWineProtonCode)
        }
        if publisherBlockedWineProton {
            let diagLine = "\(Self.publisherBlockedWineProtonCode): \(Self.publisherBlockedWineProtonMessage)"
            if !combinedPriority.contains(diagLine) {
                combinedPriority.insert(diagLine, at: 0)
            }
        }
        let effectiveErrorSummary = (publisherBlockedWineProton && errorSummary.isEmpty)
            ? Self.publisherBlockedWineProtonMessage
            : errorSummary

        let runtimeTelemetry: [String: Any] = [
            "effectiveEnvironment": effectiveEnv,
            "dosdevices": prefixHealth.dosdevices,
            "system32Kernel32Exists": prefixHealth.system32Kernel32Exists,
            "syswow64Kernel32Exists": prefixHealth.syswow64Kernel32Exists,
            "coreDllStatus": prefixHealth.coreDllStatus,
            "registryKeys": prefixHealth.registryKeys,
            "vnEngine": vnEngineInfo,
            "publisherBlockedWineProton": publisherBlockedWineProton,
            "publisherBlockCode": publisherBlockedWineProton ? Self.publisherBlockedWineProtonCode : NSNull(),
            "publisherBlockMessage": publisherBlockedWineProton ? Self.publisherBlockedWineProtonMessage : NSNull(),
            "compatibilityRecipe": compatibilityRecipeObj,
            "configuredRenderer": renderer,
            "recommendedRenderer": rendererRecommendation.recommendedRenderer,
            "rendererRecommendationReason": rendererRecommendation.reason,
            "rendererMismatchWarning": rendererRecommendation.mismatchWarning ?? NSNull(),
            "missingDlls": logsInfo.missingDlls,
            "wineLoaderErrors": logsInfo.wineLoaderErrors,
            "crashBacktraces": logsInfo.crashBacktraces,
            "priorityDiagnostics": combinedPriority,
            "logTail": combinedFilteredTail,
            "metalLaunchLog": filteredMetal.filteredTail,
            "launchLog": filteredLaunch.filteredTail,
            "installLog": logsInfo.installLog,
            "stderrTail": logsInfo.stderrTail
        ]

        let buildCommit = ProcessInfo.processInfo.environment["EXEVERY_BUILD_COMMIT"]?.trimmingCharacters(in: .whitespacesAndNewlines)
            ?? (Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
            ?? "f9be5c4"

        #if arch(arm64)
        let hostArch = "arm64"
        #else
        let hostArch = "x86_64"
        #endif

        let rawPayload: [String: Any] = [
            "ok": true,
            "sanitized": true,
            "appVersion": resolveCurrentAppVersion(),
            "buildCommit": buildCommit.isEmpty ? "f9be5c4" : buildCommit,
            "macosVersion": ProcessInfo.processInfo.operatingSystemVersionString,
            "arch": hostArch,
            "instanceId": resolvedInstanceID.isEmpty ? "none" : resolvedInstanceID,
            "appName": appName,
            "engineBackend": engineBackend,
            "renderer": renderer,
            "configuredRenderer": renderer,
            "recommendedRenderer": rendererRecommendation.recommendedRenderer,
            "rendererRecommendationReason": rendererRecommendation.reason,
            "rendererMismatchWarning": rendererRecommendation.mismatchWarning ?? NSNull(),
            "locale": locale,
            "launchTarget": launchTarget,
            "exitCode": exitCodeValue,
            "errorSummary": effectiveErrorSummary,
            "userNote": userNote,
            "dosdevices": prefixHealth.dosdevices,
            "system32Kernel32Exists": prefixHealth.system32Kernel32Exists,
            "syswow64Kernel32Exists": prefixHealth.syswow64Kernel32Exists,
            "stagedFiles": dirAndExes.stagedFiles,
            "onboardingConfig": onboardingConfig,
            "registrationsConfig": registrationsConfig,
            "compatibilityRecipe": compatibilityRecipeObj,
            "vnEngine": vnEngineInfo,
            "publisherBlockedWineProton": publisherBlockedWineProton,
            "publisherBlockCode": publisherBlockedWineProton ? Self.publisherBlockedWineProtonCode : NSNull(),
            "publisherBlockMessage": publisherBlockedWineProton ? Self.publisherBlockedWineProtonMessage : NSNull(),
            "priorityDiagnostics": combinedPriority,
            "logTail": combinedFilteredTail,
            "metalLaunchLog": filteredMetal.filteredTail,
            "launchLog": filteredLaunch.filteredTail,
            "installLog": logsInfo.installLog,
            "stderrTail": logsInfo.stderrTail,
            "executables": dirAndExes.executables,
            "peFingerprint": peFingerprintDict,
            "directoryBlueprint": dirAndExes.directoryBlueprint,
            "runtimeTelemetry": runtimeTelemetry,
            "compatibilityBlueprint": [
                "executables": dirAndExes.executables,
                "peFingerprint": peFingerprintDict,
                "directoryBlueprint": dirAndExes.directoryBlueprint,
                "runtimeTelemetry": runtimeTelemetry,
                "compatibilityRecipe": compatibilityRecipeObj,
                "vnEngine": vnEngineInfo,
                "publisherBlockedWineProton": publisherBlockedWineProton,
                "publisherBlockCode": publisherBlockedWineProton ? Self.publisherBlockedWineProtonCode : NSNull(),
                "publisherBlockMessage": publisherBlockedWineProton ? Self.publisherBlockedWineProtonMessage : NSNull(),
                "configuredRenderer": renderer,
                "recommendedRenderer": rendererRecommendation.recommendedRenderer,
                "rendererRecommendationReason": rendererRecommendation.reason,
                "rendererMismatchWarning": rendererRecommendation.mismatchWarning ?? NSNull()
            ]
        ]

        return (Self.scrubSupportReportJSONObject(rawPayload) as? [String: Any]) ?? ["sanitized": false]
    }

    func handleDiagnosticsSnapshot(url: URL, body: Data?) -> ShellHTTPResponse {
        if let body, !body.isEmpty, jsonObject(in: body) == nil {
            return errorResponse(
                statusCode: 400,
                code: "malformed_json_body",
                message: "Request body must be a JSON object."
            )
        }
        let payload = collectDiagnosticSnapshotPayload(url: url, body: body)
        let data = (try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys, .withoutEscapingSlashes]))
            ?? Data("{}".utf8)
        return ShellHTTPResponse(statusCode: 200, body: data)
    }

    static let coreWindowsSystemDllStems: Set<String> = [
        "kernel32", "ntdll", "user32", "gdi32", "advapi32", "shell32", "ole32",
        "oleaut32", "rpcrt4", "msvcrt", "ucrtbase", "comctl32", "comdlg32",
        "ws2_32", "shlwapi", "imm32", "wininet", "crypt32", "secur32",
        "setupapi", "winspool"
    ]

    public static func detectVnEngineAndCjkTelemetry(
        instanceURL: URL?,
        directoryBlueprint: [String: Any],
        executables: [[String: Any]]
    ) -> [String: Any] {
        var detectedEngine: String? = nil
        var indicators: [String] = []
        var hasKoreanPatch = false
        var hasJapaneseAssets = false
        var localProxyDlls: [String] = []

        func addIndicator(_ item: String) {
            if !indicators.contains(item) {
                indicators.append(item)
            }
        }

        let files = (directoryBlueprint["files"] as? [[String: Any]]) ?? []
        for fileEntry in files {
            guard let relPath = fileEntry["relativePath"] as? String else { continue }
            let lower = relPath.lowercased()
            let base = (lower as NSString).lastPathComponent
            let ext = (fileEntry["fileExtension"] as? String)?.lowercased() ?? (lower as NSString).pathExtension
            let byteSize = (fileEntry["byteSize"] as? NSNumber)?.intValue ?? 0
            let source = (fileEntry["source"] as? String) ?? "staged"

            if relPath.unicodeScalars.contains(where: { $0.value >= 0xAC00 && $0.value <= 0xD7A3 }) {
                hasKoreanPatch = true
                addIndicator("korean_filename:\(base)")
            }
            if relPath.unicodeScalars.contains(where: { $0.value >= 0x3040 && $0.value <= 0x30FF }) {
                hasJapaneseAssets = true
                addIndicator("japanese_filename:\(base)")
            }
            if ["han.xp3", "kor.xp3", "kr.xp3", "patch_kr.xp3"].contains(base)
                || base.contains("korean")
                || base.contains("한패")
                || base.contains("한글") {
                hasKoreanPatch = true
                addIndicator("korean_patch_archive:\(base)")
            }

            if ext == "xp3" {
                if detectedEngine == nil { detectedEngine = "kirikiri" }
                hasJapaneseAssets = true
                addIndicator("xp3:\(base)")
            } else if base == "gameexe.dat" || base == "scene.pck" {
                detectedEngine = "siglus"
                hasJapaneseAssets = true
                addIndicator("siglus:\(base)")
            } else if ext == "ypf" {
                if detectedEngine == nil { detectedEngine = "yuris" }
                hasJapaneseAssets = true
                addIndicator("yuris:\(base)")
            } else if base == "seen.txt" || base == "gameexe.ini" {
                if detectedEngine == nil { detectedEngine = "reallive" }
                hasJapaneseAssets = true
                addIndicator("reallive:\(base)")
            } else if ext == "pfs" {
                if detectedEngine == nil { detectedEngine = "artemis" }
                hasJapaneseAssets = true
                addIndicator("artemis:\(base)")
            } else if base == "nscript.dat" || base == "arc.nsa" || base == "0.txt" {
                if detectedEngine == nil { detectedEngine = "nscripter" }
                hasJapaneseAssets = true
                addIndicator("nscripter:\(base)")
            } else if ext == "wolf" {
                if detectedEngine == nil { detectedEngine = "wolfrpg" }
                hasJapaneseAssets = true
                addIndicator("wolfrpg:\(base)")
            } else if ext.hasPrefix("rgss") {
                if detectedEngine == nil { detectedEngine = "rpgmaker" }
                addIndicator("rpgmaker:\(base)")
            } else if ext == "int" {
                if detectedEngine == nil { detectedEngine = "catsystem2" }
                hasJapaneseAssets = true
                addIndicator("catsystem2:\(base)")
            } else if ext == "arc" {
                if detectedEngine == nil { detectedEngine = "bgi" }
                hasJapaneseAssets = true
                addIndicator("bgi:\(base)")
            }

            if ext == "dll", byteSize > 0, source == "staged" {
                let stem = (base as NSString).deletingPathExtension.lowercased()
                if !stem.isEmpty,
                   !coreWindowsSystemDllStems.contains(stem),
                   !localProxyDlls.contains(stem) {
                    localProxyDlls.append(stem)
                }
            }
        }

        if let instanceURL {
            let primaryAssetDir = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
            if let rootItems = try? FileManager.default.contentsOfDirectory(atPath: primaryAssetDir.path) {
                for item in rootItems {
                    let lower = item.lowercased()
                    guard lower.hasSuffix(".dll") else { continue }
                    let fullPath = primaryAssetDir.appendingPathComponent(item).path
                    let size = ((try? FileManager.default.attributesOfItem(atPath: fullPath))?[.size] as? NSNumber)?.intValue ?? 0
                    guard size > 0 else { continue }
                    let stem = (lower as NSString).deletingPathExtension
                    if !stem.isEmpty,
                       !coreWindowsSystemDllStems.contains(stem),
                       !localProxyDlls.contains(stem) {
                        localProxyDlls.append(stem)
                    }
                }
            }
        }
        localProxyDlls.sort()

        for exe in executables {
            let lcids = (exe["resourceLcids"] as? [String]) ?? []
            let charsets = (exe["charsetIndicators"] as? [String]) ?? []
            if lcids.contains("0x0412") || charsets.contains("CP949") {
                hasKoreanPatch = true
                addIndicator("pe_lcid:0x0412")
            }
            if lcids.contains("0x0411") || charsets.contains("Shift-JIS") {
                hasJapaneseAssets = true
                addIndicator("pe_lcid:0x0411")
            }
        }

        let recommendedLocale: String
        let recommendedCodepage: String
        if hasKoreanPatch {
            recommendedLocale = "ko_KR.UTF-8"
            recommendedCodepage = "949"
        } else if hasJapaneseAssets {
            recommendedLocale = "ja_JP.UTF-8"
            recommendedCodepage = "932"
        } else {
            recommendedLocale = "en_US.UTF-8"
            recommendedCodepage = "1252"
        }

        var result: [String: Any] = [
            "indicators": indicators,
            "hasKoreanPatch": hasKoreanPatch,
            "hasJapaneseAssets": hasJapaneseAssets,
            "recommendedLocale": recommendedLocale,
            "recommendedCodepage": recommendedCodepage,
            "localProxyDlls": localProxyDlls
        ]
        if let detectedEngine {
            result["engine"] = detectedEngine
        } else {
            result["engine"] = NSNull()
        }
        return result
    }
}
