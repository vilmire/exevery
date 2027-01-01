import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    // MARK: - Layered environments

    /// `exevery-core env list`, with the ids of the instances that use each
    /// environment: the UI shows how many there are and disables Delete while
    /// there is one.
    func handleEnvsList() -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: ["env", "list", "--data-dir", config.context.dataDirectory, "--json"],
            responseFormat: .json
        )
        guard response.statusCode == 200,
              var object = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any],
              let envs = object["envs"] as? [[String: Any]]
        else {
            return response
        }
        let usage = envInstanceUsage()
        let enriched: [[String: Any]] = envs.map { env in
            var copy = env
            let id = env["id"] as? String ?? ""
            copy["instance_ids"] = usage[id] ?? []
            return copy
        }
        object["envs"] = enriched
        guard let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
        else {
            return response
        }
        return ShellHTTPResponse(statusCode: 200, body: data)
    }

    func handleEnvCreate(id: String, label: String?) -> ShellHTTPResponse {
        let trimmed = id.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return errorResponse(
                statusCode: 400,
                code: "missing_required_field",
                message: "Missing required JSON field: id."
            )
        }
        // The id becomes a directory name under data/envs/, so nothing in it may
        // lead out of there.
        if trimmed.contains("/") || trimmed.contains("\\") || trimmed.contains("..") {
            return errorResponse(
                statusCode: 400,
                code: "invalid_env_id",
                message: "env id must be a bare identifier (letters, digits, '-' or '_')."
            )
        }
        eventHub.publish(type: "action.started", payload: [
            "action": "env.create",
            "target": trimmed
        ])
        var args = [
            "env", "create",
            "--data-dir", config.context.dataDirectory,
            "--id", trimmed
        ]
        if let label = label?.trimmingCharacters(in: .whitespacesAndNewlines), !label.isEmpty {
            args += ["--display-name", label]
        }
        // Pin the new env to the host-metal (ARM64 + FEX) runtime manifest,
        // the only runtime the app runs on.
        if let manifestID = hostMetalManifestField("id") {
            args += ["--manifest-id", manifestID]
        }
        if let revision = hostMetalManifestField("revision") {
            args += ["--manifest-revision", revision]
        }
        args.append("--json")
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        eventHub.publish(type: "action.finished", payload: [
            "action": "env.create",
            "target": trimmed,
            "ok": response.statusCode == 200,
            "message": response.statusCode == 200 ? "env created" : "env create failed"
        ])
        if response.statusCode == 200 {
            eventHub.publish(type: "envs.changed", payload: [
                "reason": "create",
                "target": trimmed
            ])
        }
        return response
    }

    func handleEnvDelete(id: String) -> ShellHTTPResponse {
        let trimmed = id.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return errorResponse(
                statusCode: 400,
                code: "missing_required_field",
                message: "Missing required JSON field: id."
            )
        }
        if trimmed.contains("/") || trimmed.contains("\\") || trimmed.contains("..") {
            return errorResponse(
                statusCode: 400,
                code: "invalid_env_id",
                message: "env id must be a bare identifier."
            )
        }
        eventHub.publish(type: "action.started", payload: [
            "action": "env.delete",
            "target": trimmed
        ])
        let response = proxyExeveryCore(
            args: ["env", "delete",
                   "--data-dir", config.context.dataDirectory,
                   "--id", trimmed,
                   "--json"],
            responseFormat: .json
        )
        eventHub.publish(type: "action.finished", payload: [
            "action": "env.delete",
            "target": trimmed,
            "ok": response.statusCode == 200,
            "message": response.statusCode == 200 ? "env deleted" : "env delete failed"
        ])
        if response.statusCode == 200 {
            eventHub.publish(type: "envs.changed", payload: [
                "reason": "delete",
                "target": trimmed
            ])
        }
        return response
    }

    /// Sets the disk quota that `exevery-core` enforces on install.
    func handleDiskQuotaSet(gigabytes: UInt64) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: [
                "metrics", "quota",
                "--data-dir", config.context.dataDirectory,
                "--set-gb", String(gigabytes),
                "--json"
            ],
            responseFormat: .json
        )
        if response.statusCode == 200 {
            eventHub.publish(type: "disk_quota.changed", payload: ["gb": Int(gigabytes)])
        }
        return response
    }


    // MARK: - Common Windows runtimes

    func handleWindowsRuntimesGet() -> ShellHTTPResponse {
        proxyExeveryCore(
            args: ["redist", "status", "--data-dir", config.context.dataDirectory],
            responseFormat: .json
        )
    }

    func handleWindowsRuntimesSet(enabled: Bool) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: ["redist", "set", "--data-dir", config.context.dataDirectory, "--enabled", enabled ? "true" : "false"],
            responseFormat: .json
        )
        guard response.statusCode == 200 else { return response }
        eventHub.publish(type: "windows_runtimes.changed", payload: ["enabled": enabled])
        return response
    }

    /// A Windows DLL the user supplies, one with no download (e.g. VB6's
    /// vb6ko.dll). Core validates and stores it; every app gets it at its next
    /// launch.
    func handleWindowsRuntimeUserFileAdd(path: String) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: ["redist", "add-user-file", "--data-dir", config.context.dataDirectory, "--file", path],
            responseFormat: .json
        )
        if response.statusCode == 200 {
            eventHub.publish(type: "windows_runtimes.changed", payload: ["user_file_added": (path as NSString).lastPathComponent])
        }
        return response
    }

    func handleWindowsRuntimeUserFileRemove(name: String, arch: String, sha256: String) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: ["redist", "remove-user-file", "--data-dir", config.context.dataDirectory, "--name", name, "--arch", arch, "--sha256", sha256],
            responseFormat: .json
        )
        if response.statusCode == 200 {
            eventHub.publish(type: "windows_runtimes.changed", payload: ["user_file_removed": name])
        }
        return response
    }

    /// Downloads what is missing, off the request path. Core does nothing
    /// when the setting is off. Before the user has installed the Windows
    /// runtime nothing is fetched: they have not agreed to a download yet.
    public func prefetchCommonWindowsRuntimes() {
        guard isWindowsRuntimeInstalled else { return }
        windowsRuntimesPrefetchLock.lock()
        if windowsRuntimesPrefetchRunning {
            windowsRuntimesPrefetchLock.unlock()
            return
        }
        windowsRuntimesPrefetchRunning = true
        windowsRuntimesPrefetchLock.unlock()
        DispatchQueue.global(qos: .utility).async { [weak self] in
            guard let self else { return }
            let response = self.proxyExeveryCore(
                args: ["redist", "ensure", "--data-dir", self.config.context.dataDirectory],
                responseFormat: .json
            )
            NSLog("EXEVERY_WINDOWS_RUNTIMES_ENSURE status=\(response.statusCode)")
            self.windowsRuntimesPrefetchLock.lock()
            self.windowsRuntimesPrefetchRunning = false
            self.windowsRuntimesPrefetchLock.unlock()
            self.eventHub.publish(type: "windows_runtimes.changed", payload: ["ensure_status": response.statusCode])
        }
    }

    /// Removes the `._` files macOS left beside games on exFAT and FAT drives.
    /// Core does nothing while an app runs and goes through a folder once per
    /// session, so this can be asked often.
    public func removeCompanionFiles(after delay: TimeInterval) {
        DispatchQueue.global(qos: .background).asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self else { return }
            _ = try? executor.run(args: ["metrics", "remove-companion-files", "--data-dir", config.context.dataDirectory])
        }
    }

    /// Builds the .NET base prefix new apps are cloned from, off the request
    /// path, once per app launch. It downloads nothing: Microsoft's installers
    /// come with the runtime, from the library's card.
    public func prefetchDotnetBase() {
        guard isWindowsRuntimeInstalled else { return }
        DispatchQueue.global(qos: .utility).async { [weak self] in self?.buildDownloadedDotnetBase() }
    }

    /// Downloads Microsoft .NET and builds the base, or waits for a build that
    /// is running. Core does nothing when the setting is off or it is built.
    /// Without it (Microsoft's server not answering) apps are added anyway.
    func prepareDotnetBase(
        downloadedOnly: Bool = false, cancelFile: URL? = nil, progress: @escaping @Sendable (String) -> Void
    ) {
        var args = ["dotnet", "prepare-base", "--data-dir", config.context.dataDirectory]
        if downloadedOnly { args.append("--downloaded-only") }
        if let cancelFile { args += ["--cancel-file", cancelFile.path] }
        do { _ = try executor.run(args: args, stderrLine: progress) } catch {
            NSLog("EXEVERY_DOTNET_PREPARE_BASE_FAILED")
        }
    }

    /// A path for `--cancel-file`; making the file stops the download.
    static func newCancelFile() -> URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("exevery-cancel-\(UUID().uuidString)")
    }

    private func buildDownloadedDotnetBase() {
        let begin = dotnetPrefetchLock.withLock {
            defer { dotnetPrefetchRunning = true }
            return !dotnetPrefetchRunning
        }
        guard begin else { return }
        let response = proxyExeveryCore(
            args: ["dotnet", "prepare-base", "--downloaded-only", "--data-dir", config.context.dataDirectory],
            responseFormat: .json
        )
        NSLog("EXEVERY_DOTNET_PREPARE_BASE status=\(response.statusCode)")
        dotnetPrefetchLock.withLock { dotnetPrefetchRunning = false }
    }

    func handleOpenInFinder(path: String, createIfMissing: Bool = true) -> ShellHTTPResponse {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return errorResponse(
                statusCode: 400,
                code: "missing_required_field",
                message: "Missing required JSON field: path."
            )
        }
        let url = URL(fileURLWithPath: trimmed, isDirectory: true)
        if createIfMissing {
            try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        } else {
            var isDirectory: ObjCBool = false
            guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDirectory),
                  isDirectory.boolValue else {
                return errorResponse(statusCode: 404, code: "folder_unavailable",
                                     message: "The selected folder is unavailable. Reconnect the drive or choose a different folder.")
            }
        }
        #if canImport(AppKit)
        NSWorkspace.shared.open(url)
        #endif
        guard let data = try? JSONSerialization.data(
            withJSONObject: ["ok": true, "path": trimmed],
            options: [.sortedKeys]
        ) else {
            return errorResponse(statusCode: 500, code: "internal_error", message: "failed to encode response")
        }
        return ShellHTTPResponse(statusCode: 200, body: data)
    }

    func handleOpenSourceNotices() -> ShellHTTPResponse {
        let profilesParent = URL(fileURLWithPath: config.context.profilesDirectory, isDirectory: true)
            .standardizedFileURL
            .deletingLastPathComponent()
            .appendingPathComponent("THIRD_PARTY_NOTICES.md", isDirectory: false)
        let bundleCandidate = ShellRuntimePaths.openSourceNoticesURL(
            packageDirectory: ShellRuntimePaths.packageDirectory()
        )
        let candidates = [profilesParent, bundleCandidate]
        for candidate in candidates {
            if let text = try? String(contentsOf: candidate, encoding: .utf8),
               !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return jsonResponse(statusCode: 200, object: [
                    "ok": true,
                    "title": "Third-Party Open Source Software Notices",
                    "path": candidate.path,
                    "markdown": text
                ])
            }
        }
        let fallbackMarkdown = """
        # Third-Party Open Source Software Notices

        - **FEX-Emu** (`MIT`)
        - **Wine** (`LGPL-2.1+` — source available via WineHQ and project source distribution)
        - **DXMT** (`MIT` / `LGPL-2.1+`), **DXVK** (`Zlib`), **MoltenVK** (`Apache-2.0`)
        - **Rust crates (`exevery-core`)** (`MIT` / `Apache-2.0`)
        - **cnc-ddraw** (`MIT`)
        """
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "title": "Third-Party Open Source Software Notices",
            "path": profilesParent.path,
            "markdown": fallbackMarkdown
        ])
    }
}
