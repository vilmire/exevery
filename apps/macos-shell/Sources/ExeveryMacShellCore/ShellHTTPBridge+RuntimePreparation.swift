import Foundation

/// Installing the Windows runtime when the user asks for it in the library. It
/// is a large download, so nothing here starts it unasked, and until it is
/// there no app can be added or opened. Microsoft .NET, which every new app
/// starts from, comes with it.
extension ShellHTTPBridge {
    struct BackgroundRuntimePreparation {
        var running = false
        var phase: String?
        var bytes: [String: UInt64]?
        var errorCode: String?
        /// Made to stop the download.
        var cancelFile: URL?
        var cancelled = false
    }

    static let installRuntimeAction = "install-runtime"
    /// What an install needs free, checked before the download: the archive, the
    /// runtime and the .NET template it leaves (4 GB), and the core's own safety
    /// margin.
    static let runtimeInstallBytes: UInt64 = 4_500_000_000
    /// The same for Microsoft .NET on its own.
    static let dotnetInstallBytes: UInt64 = 2_500_000_000
    private static let backgroundPreparationLock = NSLock()
    nonisolated(unsafe) private static var backgroundPreparation = BackgroundRuntimePreparation()

    /// `GET /runtime/preparation`, and `POST` to start it when it is needed.
    /// `state` is `ready`, `preparing`, `failed` (with `code`) or `missing`.
    func handleRuntimePreparation(start: Bool) -> ShellHTTPResponse {
        let running = Self.backgroundPreparationLock.withLock { Self.backgroundPreparation.running }
        if !running, isWindowsRuntimeInstalled {
            // Microsoft .NET can be missing on its own: its download was
            // cancelled or failed. Apps can be added without it.
            let missing = downloadSize(component: "dotnet")
            if missing == 0 { return jsonResponse(statusCode: 200, object: ["ok": true, "state": "ready"]) }
            if !start {
                return jsonResponse(statusCode: 200, object: [
                    "ok": true, "state": "ready", "dotnet_missing": true, "download_bytes": missing
                ])
            }
        }
        var begin = false
        let now = Self.backgroundPreparationLock.withLock {
            if start, !Self.backgroundPreparation.running,
               FileManager.default.fileExists(atPath: trustedHostMetalManifestPath()) {
                Self.backgroundPreparation = .init(running: true, cancelFile: Self.newCancelFile())
                begin = true
            }
            return Self.backgroundPreparation
        }
        if begin {
            DispatchQueue.global(qos: .utility).async { self.runBackgroundRuntimePreparation() }
        }
        var object: [String: Any] = [
            "ok": true, "state": now.running ? "preparing" : now.errorCode == nil ? "missing" : "failed",
        ]
        object["phase"] = now.phase
        object["bytes"] = now.bytes
        if now.running, now.cancelled { object["cancelling"] = true }
        object["code"] = now.errorCode
        if now.errorCode == "insufficient_disk_space" { object["needed_bytes"] = installSpaceNeeded }
        object["update"] = hasOlderRuntime()
        if !now.running {
            object["download_bytes"] = downloadSize(component: "runtime")
        }
        return jsonResponse(statusCode: 200, object: object)
    }

    var isWindowsRuntimeInstalled: Bool {
        host.isRuntimeReady(resolveEffectiveMetalRuntimeDirectory())
    }

    /// Why an app cannot be added or opened now, or nil when the runtime is there.
    public func runtimeNotInstalledResponse() -> ShellHTTPResponse? {
        guard executor is ExeveryCoreProcessExecutor, !isWindowsRuntimeInstalled else { return nil }
        return errorResponse(statusCode: 409, code: "runtime_not_installed",
                             message: "Install the Windows runtime in the library first.")
    }

    /// Whether this Mac has an earlier revision, so this one is an update.
    private func hasOlderRuntime() -> Bool {
        let line = URL(fileURLWithPath: config.context.runtimeCacheDirectory, isDirectory: true)
            .appendingPathComponent(ShellRuntimePaths.hostMetalRuntimeID, isDirectory: true)
        let revisions = (try? FileManager.default.contentsOfDirectory(atPath: line.path)) ?? []
        return revisions.contains {
            $0 != "current" && $0 != ShellRuntimePaths.hostMetalDefaultRevision && !$0.hasPrefix(".")
                && FileManager.default.fileExists(atPath: line.appendingPathComponent($0).appendingPathComponent("wine").path)
        }
    }

    private func runtimeFilesArguments() -> [String] {
        ["runtime", "files", "--manifest", trustedHostMetalManifestPath(),
         "--cache-dir", config.context.runtimeCacheDirectory, "--data-dir", config.context.dataDirectory]
    }

    // Microsoft .NET is a separate choice after the Windows runtime.
    private func downloadSize(component: String) -> Int {
        neededFiles().reduce(0) { sum, file in
            guard file["component"] as? String == component,
                  file["ready"] as? Bool != true else { return sum }
            return sum + (file["size_bytes"] as? Int ?? 0)
        }
    }

    /// The files an install downloads, and whether each is here already.
    private func neededFiles() -> [[String: Any]] {
        guard FileManager.default.fileExists(atPath: trustedHostMetalManifestPath()),
              let data = try? executor.run(args: runtimeFilesArguments()),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        return object["files"] as? [[String: Any]] ?? []
    }

    /// `GET /runtime/files` lists them with their addresses; `POST` asks the
    /// user for one they fetched themselves and takes it.
    func handleRuntimeFiles(add: Bool, body: Data?) -> ShellHTTPResponse {
        if add {
            if Self.backgroundPreparationLock.withLock({ Self.backgroundPreparation.running }) {
                return errorResponse(statusCode: 409, code: "runtime_install_running", message: "Cancel the download first.")
            }
            guard let fileDialogProvider else {
                return errorResponse(statusCode: 501, code: "native_dialog_unavailable", message: "The file picker is unavailable.")
            }
            let picked = fileDialogProvider.selectPath(kind: .download)
            if !picked.cancelled, let path = picked.path {
                do { _ = try executor.run(args: runtimeFilesArguments() + ["--add", path]) } catch ExeveryCoreExecutorError.processFailed(_, let stderr) {
                    if stderr.contains("not_a_needed_file") {
                        return errorResponse(statusCode: 422, code: "not_a_needed_file", message: "This is not one of the needed files.")
                    }
                    if let message = Self.extractInsufficientDiskSpaceMessage(from: stderr) {
                        return errorResponse(statusCode: 507, code: "insufficient_disk_space", message: message)
                    }
                    return errorResponse(statusCode: 500, code: "runtime_file_not_added", message: "The file could not be copied.")
                } catch {
                    return errorResponse(statusCode: 500, code: "runtime_file_not_added", message: "The file could not be copied.")
                }
            }
        }
        return jsonResponse(statusCode: 200, object: ["ok": true, "files": neededFiles()])
    }

    /// Stops a download; what has arrived stays for the next time. Unpacking
    /// and installing are short and are not stopped.
    func cancelRuntimePreparation() -> ShellHTTPResponse {
        Self.backgroundPreparationLock.withLock {
            guard Self.backgroundPreparation.running, let file = Self.backgroundPreparation.cancelFile else { return }
            Self.backgroundPreparation.cancelled = true
            FileManager.default.createFile(atPath: file.path, contents: nil)
        }
        return handleRuntimePreparation(start: false)
    }

    private var installSpaceNeeded: UInt64 {
        isWindowsRuntimeInstalled ? Self.dotnetInstallBytes : Self.runtimeInstallBytes
    }

    public func hasSpaceToInstall() -> Bool {
        let free = host.freeBytes(config.context.dataDirectory)
        // 0 is a volume that did not answer; the core checks again.
        return free == 0 || free >= installSpaceNeeded
    }

    private func runBackgroundRuntimePreparation() {
        guard hasSpaceToInstall() else {
            return Self.backgroundPreparationLock.withLock {
                Self.backgroundPreparation = .init(errorCode: "insufficient_disk_space")
            }
        }
        let cancelFile = Self.backgroundPreparationLock.withLock { Self.backgroundPreparation.cancelFile }
        let follow: @Sendable (String) -> Void = { line in
            guard let update = RuntimePreparationProgress(line: line) else { return }
            Self.backgroundPreparationLock.withLock {
                Self.backgroundPreparation.phase = update.phase
                Self.backgroundPreparation.bytes = update.bytes
            }
        }
        let isCancelled = { Self.backgroundPreparationLock.withLock { Self.backgroundPreparation.cancelled } }
        let dotnetOnly = isWindowsRuntimeInstalled
        let failure = ensureHostMetalRuntimePreparedIfNeeded(
            action: Self.installRuntimeAction, target: "runtime", cancelFile: cancelFile, progress: follow)
        if failure == nil, !isCancelled() {
            prepareDotnetBase(downloadedOnly: !dotnetOnly, cancelFile: cancelFile, progress: follow)
        }
        if let cancelFile { try? FileManager.default.removeItem(at: cancelFile) }
        let code = isCancelled() ? nil : failure.map { response in
            let body = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any]
            let nested = body?["error"] as? [String: Any]
            return nested?["code"] as? String ?? body?["code"] as? String ?? "runtime_unavailable"
        }
        Self.backgroundPreparationLock.withLock { Self.backgroundPreparation = .init(errorCode: code) }
    }
}
