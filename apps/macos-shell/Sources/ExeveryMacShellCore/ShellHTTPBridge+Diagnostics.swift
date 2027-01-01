import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    /// Everything personal or secret removed, by exevery-core's rules
    /// (`exevery-core/src/redaction.rs`) through `CoreRedactor`. Fails closed to
    /// `CoreRedactor.unavailablePlaceholder` when exevery-core cannot be asked.
    public static func sanitizeDiagnosticText(_ input: String) -> String {
        return CoreRedactor.shared.redact(input)
    }

    public static func isExcludedDiagnosticPath(_ path: String) -> Bool {
        let normalized = path.replacingOccurrences(of: "\\", with: "/").lowercased()
        if normalized.hasSuffix("/entitlement.signed.json") || normalized == "entitlement.signed.json" {
            return true
        }
        if let range = normalized.range(of: "drive_c/users/") {
            let after = normalized[range.upperBound...]
            if let slash = after.firstIndex(of: "/") {
                let tail = after[after.index(after: slash)...]
                if tail == "documents" || tail.hasPrefix("documents/") || tail == "desktop" || tail.hasPrefix("desktop/") {
                    return true
                }
            }
        }
        return false
    }

    static func classifyDiagnosticLineSource(line: String, relativeFile: String) -> String {
        let lowerLine = line.lowercased()
        // The runner writes several sources to one metal-launch log.
        if [":err:", ":warn:", ":fixme:", ":trace:", "[wine]", "webengine renderer terminated",
            "exevery_loopback_alias_required"].contains(where: lowerLine.contains) {
            return "wine"
        }
        if ["dxmt", "d3dmetal", "dxvk", "d9vk", "metalfx"].contains(where: lowerLine.contains) {
            return "dxmt"
        }
        if lowerLine.contains("fex") { return "fex" }
        if lowerLine.contains("wine") || lowerLine.contains("ntdll") { return "wine" }
        let file = (relativeFile as NSString).lastPathComponent.lowercased()
        if file.hasPrefix("metal-launch-") || file.contains("wine") { return "wine" }
        if file.contains("dxmt") || file.contains("metal") { return "dxmt" }
        if file.contains("fex") { return "fex" }
        return "shell"
    }

    func collectDiagnosticLogFiles(instanceFilter: String? = nil) -> [(url: URL, relativePath: String)] {
        let fm = FileManager.default
        let dataRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
        let logsRoot = dataRoot.appendingPathComponent("logs", isDirectory: true)
        var discovered: [(url: URL, relativePath: String, mtime: Date)] = []

        func collect(_ root: URL, namespace: String, filterShared: Bool) {
            let keys: Set<URLResourceKey> = [.isRegularFileKey, .isSymbolicLinkKey, .contentModificationDateKey]
            guard (try? root.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true else { return }
            let canonicalRoot = root.resolvingSymlinksInPath()
            let prefix = canonicalRoot.path + "/"
            guard let enumerator = fm.enumerator(at: canonicalRoot, includingPropertiesForKeys: Array(keys), options: [.skipsHiddenFiles]) else { return }
            for case let fileURL as URL in enumerator {
                let path = fileURL.resolvingSymlinksInPath().path
                guard !Self.isExcludedDiagnosticPath(path), path.hasPrefix(prefix),
                      let values = try? fileURL.resourceValues(forKeys: keys),
                      values.isRegularFile == true, values.isSymbolicLink != true else { continue }
                let rel = namespace + String(path.dropFirst(prefix.count))
                if filterShared, let filter = instanceFilter, !filter.isEmpty {
                    if !rel.localizedCaseInsensitiveContains(filter) {
                        continue
                    }
                }
                let mtime = values.contentModificationDate ?? .distantPast
                discovered.append((url: fileURL, relativePath: rel, mtime: mtime))
            }
        }
        collect(logsRoot, namespace: "", filterShared: true)
        let instanceIDs: [String]
        if let instanceFilter, !instanceFilter.isEmpty {
            instanceIDs = [instanceFilter]
        } else {
            instanceIDs = (try? fm.contentsOfDirectory(atPath: dataRoot.appendingPathComponent("instances").path)) ?? []
        }
        for id in instanceIDs {
            guard let directory = ShellInstanceID.directoryURL(dataDirectory: dataRoot.path, instanceID: id),
                  (try? directory.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true else { continue }
            collect(directory.appendingPathComponent("logs", isDirectory: true), namespace: "instances/\(id)/logs/", filterShared: false)
        }

        discovered.sort { $0.mtime < $1.mtime }
        return discovered.map { (url: $0.url, relativePath: $0.relativePath) }
    }

    func handleDiagnosticsLiveLogs(url: URL) -> ShellHTTPResponse {
        let requestedSource = (queryValue("source", in: url) ?? "all")
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
        let allowedSources: Set<String> = ["all", "wine", "fex", "dxmt", "shell"]
        let normalizedSource = allowedSources.contains(requestedSource) ? requestedSource : "all"
        let rawTail = Int(queryValue("tail", in: url) ?? "200") ?? 200
        let tailLimit = min(max(rawTail, 1), 2000)
        let instanceFilter = queryValue("instance_id", in: url)?.trimmingCharacters(in: .whitespacesAndNewlines)

        let logFiles = collectDiagnosticLogFiles(instanceFilter: instanceFilter)
        var entries: [[String: String]] = []

        readLogs: for fileItem in logFiles.suffix(20).reversed() {
            guard let rawLines = Self.readDiagnosticTail(fileItem.url) else { continue }
            let sanitizedRelFile = Self.sanitizeDiagnosticText(fileItem.relativePath)
            for rawLine in rawLines.reversed() {
                let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                if trimmed.isEmpty { continue }
                let lineSource = Self.classifyDiagnosticLineSource(line: trimmed, relativeFile: fileItem.relativePath)
                if normalizedSource != "all" && lineSource != normalizedSource {
                    continue
                }
                let sanitizedLine = Self.sanitizeDiagnosticText(trimmed)
                entries.append([
                    "source": lineSource,
                    "file": sanitizedRelFile,
                    "line": sanitizedLine
                ])
                if entries.count == tailLimit { break readLogs }
            }
        }

        let tailedEntries = Array(entries.reversed())
        let lines = tailedEntries.compactMap { $0["line"] }

        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "source": normalizedSource,
            "tail": tailLimit,
            "total_lines": tailedEntries.count,
            "sanitized": true,
            "entries": tailedEntries,
            "lines": lines,
            "privacy_notice": "License keys, entitlement signatures, presigned URL tokens, and home directory usernames are automatically redacted."
        ])
    }

    static func readDiagnosticTail(_ url: URL, window: UInt64 = 256 * 1024) -> [String]? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        do {
            let end = try handle.seekToEnd()
            let start = end > window ? end - window : 0
            try handle.seek(toOffset: start)
            let data = try handle.read(upToCount: Int(end - start)) ?? Data()
            let lines = String(decoding: data, as: UTF8.self).components(separatedBy: .newlines)
            return start == 0 ? lines : Array(lines.dropFirst())
        } catch {
            return nil
        }
    }

    func handleDiagnosticsExportBundle(body: Data?) -> ShellHTTPResponse {
        let obj = jsonObject(in: body) ?? [:]
        let instanceFilter = trimmedString("instance_id", in: obj)
        let explicitSessionFile = trimmedString("session_file", in: obj)
        let revealInFinder = (obj["reveal_in_finder"] as? Bool) ?? false

        let fm = FileManager.default
        let dataRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
        let bundlesRoot = dataRoot.appendingPathComponent("diagnostics-bundles", isDirectory: true)
        let timestamp = Int(Date().timeIntervalSince1970)
        let sessionLabel = instanceFilter?.replacingOccurrences(of: "/", with: "-") ?? "exevery-session"
        let bundleName = "exevery-diagnostics-\(sessionLabel)-\(timestamp)"
        let bundleDir = bundlesRoot.appendingPathComponent(bundleName, isDirectory: true)

        do {
            try fm.createDirectory(at: bundleDir, withIntermediateDirectories: true)
        } catch {
            return errorResponse(
                statusCode: 500,
                code: "bundle_directory_creation_failed",
                message: "Failed to create diagnostics bundle directory: \(error.localizedDescription)"
            )
        }

        var includedFiles: [String] = []

        if let sf = explicitSessionFile, !sf.isEmpty, fm.fileExists(atPath: sf), !Self.isExcludedDiagnosticPath(sf) {
            if let rawSession = try? String(contentsOfFile: sf, encoding: .utf8) {
                let sanitizedSession = Self.sanitizeDiagnosticText(rawSession)
                let dest = bundleDir.appendingPathComponent("session.json")
                try? sanitizedSession.write(to: dest, atomically: true, encoding: .utf8)
                includedFiles.append("session.json")
            }
        }

        let statusResp = handleRuntimeStatus(sessionFile: explicitSessionFile)
        if let statusStr = String(data: statusResp.body, encoding: .utf8) {
            let sanitizedStatus = Self.sanitizeDiagnosticText(statusStr)
            let dest = bundleDir.appendingPathComponent("runtime-status.json")
            try? sanitizedStatus.write(to: dest, atomically: true, encoding: .utf8)
            includedFiles.append("runtime-status.json")
        }

        let logsSubdir = bundleDir.appendingPathComponent("logs", isDirectory: true)
        try? fm.createDirectory(at: logsSubdir, withIntermediateDirectories: true)
        let logFiles = collectDiagnosticLogFiles(instanceFilter: instanceFilter)
        for fileItem in logFiles {
            guard !Self.isExcludedDiagnosticPath(fileItem.url.path),
                  let data = try? Data(contentsOf: fileItem.url),
                  let rawText = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1)
            else {
                continue
            }
            let sanitizedText = Self.sanitizeDiagnosticText(rawText)
            let safeFlatName = fileItem.relativePath
                .replacingOccurrences(of: "/", with: "__")
                .replacingOccurrences(of: "..", with: "_")
            let dest = logsSubdir.appendingPathComponent(safeFlatName)
            try? sanitizedText.write(to: dest, atomically: true, encoding: .utf8)
            includedFiles.append("logs/\(safeFlatName)")
        }

        let manifestPath = bundleDir.appendingPathComponent("BUNDLE_MANIFEST.txt")
        let manifestText = Self.diagnosticBundleManifestText(
            sessionID: sessionLabel,
            includedFiles: includedFiles
        )
        try? manifestText.write(to: manifestPath, atomically: true, encoding: .utf8)
        includedFiles.insert("BUNDLE_MANIFEST.txt", at: 0)

        // A .tar.gz of the folder beside it, when tar is available.
        let archiveURL = bundlesRoot.appendingPathComponent("\(bundleName).tar.gz")
        var archiveCreated = false
        if fm.isExecutableFile(atPath: "/usr/bin/tar") {
            let tar = Process()
            tar.executableURL = URL(fileURLWithPath: "/usr/bin/tar")
            tar.arguments = ["-czf", archiveURL.path, "-C", bundlesRoot.path, bundleName]
            tar.standardOutput = FileHandle.nullDevice
            tar.standardError = FileHandle.nullDevice
            do {
                try tar.run()
                tar.waitUntilExit()
                archiveCreated = (tar.terminationStatus == 0 && fm.fileExists(atPath: archiveURL.path))
            } catch {
                archiveCreated = false
            }
        }

        if revealInFinder {
            _ = handleOpenInFinder(path: archiveCreated ? archiveURL.path : bundleDir.path)
        }

        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "status": "created",
            "sanitized": true,
            "bundle_dir": bundleDir.path,
            "archive_path": archiveCreated ? archiveURL.path : bundleDir.path,
            "manifest_path": manifestPath.path,
            "manifest_summary": manifestText,
            "included_files": includedFiles,
            "excluded_items": [
                "entitlement.signed.json (signature_hex, payload_base64)",
                "license_key (EXEVERY-XXXX-..., EXEV-...)",
                "Presigned URL tokens & Authorization: Bearer headers",
                "macOS home directory username (/Users/<username>/ -> /Users/<redacted>/)",
                "Personal user documents (drive_c/users/*/Documents, drive_c/users/*/Desktop)"
            ]
        ])
    }

    /// "Create support report": `exevery-core support-bundle` writes one
    /// redacted zip for the instance, saved to Downloads and shown in Finder.
    /// Redaction happens in exevery-core only; the shell never reads the logs.
    func handleDiagnosticsSupportBundle(body: Data?) -> ShellHTTPResponse {
        if let body, !body.isEmpty, jsonObject(in: body) == nil {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        let obj = jsonObject(in: body) ?? [:]
        guard let instanceID = trimmedString("instance_id", in: obj) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard Self.isSafeSupportBundleInstanceID(instanceID) else {
            return errorResponse(statusCode: 400, code: "invalid_instance_id", message: "instance_id may only contain lowercase letters, numbers, dots, underscores and hyphens.")
        }
        let reveal = (obj["reveal_in_finder"] as? Bool) ?? true
        let fm = FileManager.default
        let directory = supportBundleDirectory()
            ?? URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
                .appendingPathComponent("support-bundles", isDirectory: true)
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "yyyy-MM-dd-HHmmss"
        let zipURL = directory.appendingPathComponent(
            "\(Self.brandSupportBundlePrefix)-support-\(instanceID)-\(formatter.string(from: Date())).zip",
            isDirectory: false
        )
        let response = proxyExeveryCore(
            args: [
                "support-bundle",
                "--instance", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--out", zipURL.path,
                "--app-version", resolveCurrentAppVersion(),
                "--json"
            ],
            responseFormat: .json
        )
        guard response.statusCode == 200 else {
            return response
        }
        guard var object = (try? JSONSerialization.jsonObject(with: response.body)) as? [String: Any] else {
            return errorResponse(statusCode: 502, code: "exevery_core_invalid_response", message: "exevery-core returned a response that did not match the expected format.")
        }
        let savedPath = (object["zip_path"] as? String) ?? zipURL.path
        let saved = fm.fileExists(atPath: savedPath)
        if reveal && saved {
            revealFileInFinder(URL(fileURLWithPath: savedPath))
        }
        object["zip_path"] = savedPath
        object["revealed"] = reveal && saved
        return jsonResponse(statusCode: 200, object: object)
    }

    static let brandSupportBundlePrefix = "Exevery"

    static func isSafeSupportBundleInstanceID(_ id: String) -> Bool {
        !id.isEmpty && id != "." && id != ".." && id.unicodeScalars.allSatisfy { scalar in
            (scalar >= "a" && scalar <= "z") || (scalar >= "0" && scalar <= "9")
                || scalar == "." || scalar == "-" || scalar == "_"
        }
    }

    public static func diagnosticBundleManifestText(sessionID: String, includedFiles: [String]) -> String {
        let filesList = includedFiles.isEmpty ? "none" : includedFiles.joined(separator: ", ")
        return """
        EXEVERY DIAGNOSTICS BUNDLE MANIFEST
        ==================================
        schema_version: 1
        session_id: \(sessionID)
        host_os: macos
        host_arch: arm64
        sanitization: exevery-core redact (active)
        included_items: \(filesList)

        INCLUDED IN THIS BUNDLE:
        - Sanitized runtime / Wine / FEX / DXMT logs
        - Non-secret runtime session & profile status metadata
        - Host OS / architecture summary (macos/arm64)

        STRICTLY EXCLUDED / REDACTED:
        - Raw entitlement.signed.json signatures and tokens (signature_hex, payload_base64)
        - License keys (EXEVERY-XXXX-..., EXEV-..., license_key)
        - Presigned URL signatures and credentials (X-Amz-Signature, Authorization: Bearer, pdl_...)
        - Environment/config secrets (API_KEY, SECRET, TOKEN, PASSWORD)
        - macOS home directory usernames (/Users/<username>/ -> /Users/<redacted>/)
        - Personal user documents from drive_c/users/*/Documents and drive_c/users/*/Desktop
        - This Mac's user, computer and owner names; e-mail addresses, BattleTags,
          launcher account numbers, Windows user IDs, LAN / IPv6 and hardware addresses
        """
    }

    // MARK: - Support report text

    /// `sanitizeDiagnosticText`, then the support report's own spelling of a
    /// redacted home folder: `/Users/<redacted>` reads as `~`. Only that
    /// placeholder is rewritten; what counts as personal is the core's call.
    public static func scrubSupportReportText(_ input: String) -> String {
        return sanitizeDiagnosticText(input).replacingOccurrences(of: "/Users/<redacted>", with: "~")
    }

    /// Applies `scrubSupportReportText` to every string and key in a JSON value.
    public static func scrubSupportReportJSONObject(_ value: Any) -> Any {
        if let str = value as? String {
            return scrubSupportReportText(str)
        }
        if let arr = value as? [Any] {
            return arr.map { scrubSupportReportJSONObject($0) }
        }
        if let dict = value as? [String: Any] {
            var out: [String: Any] = [:]
            for (k, v) in dict {
                // Older records can carry compatibility assessments in nested objects.
                if k.lowercased().contains("anticheat") { continue }
                let scrubbedKey = scrubSupportReportText(k)
                out[scrubbedKey] = scrubSupportReportJSONObject(v)
            }
            return out
        }
        return value
    }
}
