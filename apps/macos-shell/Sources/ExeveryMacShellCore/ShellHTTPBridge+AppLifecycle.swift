import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

/// Installing, opening, stopping and removing apps. Every app runs on the
/// host-metal engine.
extension ShellHTTPBridge {
    static let hostMetalStoreSlugs: Set<String> = {
        let bytes = Data(PackageResources.storeSlugs_json)
        return (try? JSONDecoder().decode(Set<String>.self, from: bytes)) ?? []
    }()

    /// Whether an id names a game launcher. One from the launcher catalog is
    /// known by its instance's `game_launcher` instead of a name.
    public static func isFreeGameLauncherIdentifier(_ raw: String) -> Bool {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if trimmed.isEmpty { return false }
        for slug in hostMetalStoreSlugs {
            if trimmed == slug || trimmed.hasPrefix("\(slug).") {
                return true
            }
        }
        return false
    }

    func isFreeGameLauncherInstance(_ instanceID: String, profileSlug: String? = nil) -> Bool {
        if Self.isFreeGameLauncherIdentifier(instanceID) {
            return true
        }
        if let slug = profileSlug, Self.isFreeGameLauncherIdentifier(slug) {
            return true
        }
        guard let instanceFile = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID)?.appendingPathComponent("instance.json", isDirectory: false) else {
            return false
        }
        if let data = try? Data(contentsOf: instanceFile),
           let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
            if let slug = obj["profile_slug"] as? String, Self.isFreeGameLauncherIdentifier(slug) {
                return true
            }
            let cfg = obj["container_config"] as? [String: Any]
            if cfg?["game_launcher"] as? Bool == true { return true }
            if let preset = cfg?["store_preset"] as? String, Self.isFreeGameLauncherIdentifier(preset) {
                return true
            }
        }
        return false
    }

    /// A lifecycle request for a launcher store, which needs the host-metal
    /// runtime prepared first even before its instance exists.
    static func isHostMetalLifecycleRequest(instanceID: String, profileSlug: String?) -> Bool {
        for slug in hostMetalStoreSlugs {
            if instanceID == slug || instanceID.hasPrefix("\(slug).") {
                return true
            }
        }
        if let profileSlug, hostMetalStoreSlugs.contains(profileSlug) {
            return true
        }
        return false
    }

    func ensureHostMetalRuntimePreparedIfNeeded(
        action: String, target: String, cancelFile: URL? = nil,
        progress: (@Sendable (String) -> Void)? = nil
    ) -> ShellHTTPResponse? {
        Self.hostMetalRuntimePreparationLock.lock()
        defer { Self.hostMetalRuntimePreparationLock.unlock() }
        if ShellRuntimePaths.isHostMetalRuntimeReady(atPath: resolveEffectiveMetalRuntimeDirectory()) {
            return nil
        }
        if action != Self.installRuntimeAction, let refusal = runtimeNotInstalledResponse() { return refusal }
        let manifestPath = trustedHostMetalManifestPath()
        guard FileManager.default.fileExists(atPath: manifestPath) else {
            return nil
        }
        eventHub.publish(type: "action.progress", payload: [
            "action": action,
            "target": target,
            "stage": "preparing",
            "message": "Downloading and extracting 3D Metal runtime..."
        ])
        var prepareArgs = [
            "runtime", "prepare",
            "--manifest", manifestPath,
            "--cache-dir", config.context.runtimeCacheDirectory
        ]
        let env = ProcessInfo.processInfo.environment
        if let sourceDir = env["EXEVERY_RUNTIME_SOURCE_DIR"]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !sourceDir.isEmpty {
            prepareArgs += ["--source-dir", sourceDir]
        }
        if let sourceURLBase = env["EXEVERY_RUNTIME_SOURCE_URL_BASE"]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !sourceURLBase.isEmpty {
            prepareArgs += ["--source-url-base", sourceURLBase]
        }
        if let cancelFile { prepareArgs += ["--cancel-file", cancelFile.path] }
        prepareArgs.append("--json")
        if let failure = runSetupStep(args: prepareArgs, action: action, target: target, stderrLine: progress) {
            return failure
        }
        if executor is ExeveryCoreProcessExecutor, resolveEffectiveMetalRuntimeDirectory() == nil {
            return errorResponse(statusCode: 503, code: "runtime_unavailable",
                message: "The Windows runtime was downloaded but could not be activated.")
        }
        return nil
    }

    /// install / reinstall / uninstall / verify / repair / cleanup: the
    /// host-side `app <action>` command, after preparing the host-metal
    /// runtime when the target runs on it.
    func handleAppLifecycle(
        action: String,
        instanceID: String,
        profileSlug: String?,
        args: [String]
    ) -> ShellHTTPResponse {
        let isFreeLauncher = isFreeGameLauncherInstance(instanceID, profileSlug: profileSlug)
        // Checking the engine can migrate a record. Leave uninstall targets untouched until the core holds the lock.
        let isHostMetal = action != "uninstall" && (instanceUsesHostMetalEngine(instanceID: instanceID)
            || Self.isHostMetalLifecycleRequest(instanceID: instanceID, profileSlug: profileSlug))
        if !isFreeLauncher, action == "install" {
            if let blockResponse = featureRefusal(action: action, target: instanceID) {
                return blockResponse
            }
        }
        if ["install", "reinstall", "repair", "uninstall"].contains(action) {
            for feature in features {
                if let blocked = feature.beforeProgramChange(instance: instanceID, on: self) { return blocked }
            }
        }
        if isHostMetal, ["install", "reinstall", "verify", "repair"].contains(action) {
            let hub = eventHub
            if let prepError = ensureHostMetalRuntimePreparedIfNeeded(action: action, target: instanceID, progress: { line in
                guard let update = RuntimePreparationProgress(line: line) else { return }
                var payload: [String: Any] = ["action": action, "target": instanceID, "stage": update.phase]
                payload["runtime_bytes"] = update.bytes
                hub.publish(type: "action.progress", payload: payload)
            }) {
                return prepError
            }
            if action == "install" {
                prepareDotnetBase(downloadedOnly: true) { line in
                    guard let update = RuntimePreparationProgress(line: line) else { return }
                    var payload: [String: Any] = ["action": action, "target": instanceID, "stage": update.phase]
                    payload["runtime_bytes"] = update.bytes
                    hub.publish(type: "action.progress", payload: payload)
                }
            }
        }
        if action == "install" || action == "reinstall" {
            eventHub.publish(type: "action.progress", payload: [
                "action": action, "target": instanceID, "stage": "running_installer"
            ])
        }
        if action == "uninstall" { for feature in features { feature.willUninstall(instance:instanceID,on:self) } }
        return proxyExeveryCore(
            args: args,
            responseFormat: .lifecycleAction(action: action, target: instanceID)
        )
    }

    func handleOpenApp(instanceID: String, recordFPS: Bool = false, lifecycleGuard: Any? = nil) -> ShellHTTPResponse {
        if let lifecycleGuard, checkedLifecycleArgument(lifecycleGuard, instanceID: instanceID) == nil {
            return changedLifecycleTarget()
        }
        eventHub.publish(type: "action.started", payload: [
            "action": "open",
            "target": instanceID
        ])

        if !isFreeGameLauncherInstance(instanceID) {
            if let blockResponse = featureRefusal(action: "open", target: instanceID) {
                return blockResponse
            }
        }

        guard let openInstURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        if let unmounted = Self.checkUnmountedExternalDriveForInstance(instanceURL: openInstURL) {
            eventHub.publish(type: "action.finished", payload: [
                "action": "open",
                "target": instanceID,
                "ok": false,
                "message": unmounted.message
            ])
            return errorResponse(
                statusCode: 409,
                code: "external_drive_disconnected",
                message: unmounted.message,
                details: [
                    "volume_name": unmounted.volumeName,
                    "volume_root": unmounted.volumeRoot,
                    "source_path": unmounted.sourcePath
                ]
            )
        }

        // Also moves an instance that an older version stored for another engine
        // onto the host-metal engine.
        _ = instanceUsesHostMetalEngine(instanceID: instanceID)
        return dispatchHostMetalOpen(instanceID: instanceID, registrationID: nil, recordFPS: recordFPS, lifecycleGuard: lifecycleGuard)
    }

    func lifecycleFailureMessage(from response: ShellHTTPResponse) -> String? {
        guard let object = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any] else {
            return nil
        }
        if let error = object["error"] as? [String: Any],
           let message = error["message"] as? String,
           !message.isEmpty {
            return message
        }
        if let message = object["message"] as? String, !message.isEmpty {
            return message
        }
        return nil
    }

    func publishLifecycleFinished(_ metadata: (action: String, target: String), ok: Bool, message: String) {
        eventHub.publish(type: "action.finished", payload: [
            "action": metadata.action,
            "target": metadata.target,
            "ok": ok,
            "message": message
        ])
        eventHub.publish(type: "instances.changed", payload: [
            "reason": metadata.action,
            "target": metadata.target
        ])
    }

    /// Stops a host-metal session (`host-metal:<instance-id>`, or
    /// `host-metal:` for every app).
    func handleStopApp(sessionFile: String, lifecycleGuard: Any? = nil) -> ShellHTTPResponse {
        let trimmed = sessionFile.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return errorResponse(
                statusCode: 400,
                code: "missing_required_field",
                message: "Missing required JSON field: session_file."
            )
        }
        guard trimmed.hasPrefix("host-metal:") else {
            return errorResponse(
                statusCode: 400,
                code: "unsupported_session",
                message: "session_file must name a host-metal session (host-metal:<instance id>)."
            )
        }
        let instanceID = String(trimmed.dropFirst("host-metal:".count)).trimmingCharacters(in: .whitespacesAndNewlines)
        return handleContainerStopMetal(instanceID: instanceID.isEmpty ? "all" : instanceID, lifecycleGuard: lifecycleGuard)
    }

    /// The app's own name from instance.json, for window titles and messages.
    func instanceDisplayName(instanceID: String) -> String? {
        guard let url = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID)?.appendingPathComponent("instance.json") else {
            return nil
        }
        guard let data = try? Data(contentsOf: url),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let name = object["display_name"] as? String
        else {
            return nil
        }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    /// The host-metal (ARM64 + FEX) runtime manifest shipped with the app.
    func trustedHostMetalManifestPath() -> String {
        URL(fileURLWithPath: config.context.runtimesDirectory, isDirectory: true)
            .appendingPathComponent(ShellRuntimePaths.hostMetalRuntimeID, isDirectory: true)
            .appendingPathComponent("runtime-manifest.example.json", isDirectory: false)
            .path
    }

    /// A field of the host-metal runtime manifest, or nil when it is unreadable.
    func hostMetalManifestField(_ key: String) -> String? {
        guard let data = FileManager.default.contents(atPath: trustedHostMetalManifestPath()),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else {
            return nil
        }
        return object[key] as? String
    }

    /// The manifest a cache-status / prepare request names. Only the
    /// host-metal (ARM64 + FEX) manifest is trusted; any other runtime id
    /// or manifest path is refused (nil).
    func resolveRuntimeManifestPath(for request: ShellHTTPRequest, bodyObject: [String: Any]?) -> String? {
        let hostMetalManifest = trustedHostMetalManifestPath()
        if let explicitManifest = queryValue("manifest", in: request.url) ?? (bodyObject.flatMap { trimmedString("manifest", in: $0) }),
           !explicitManifest.isEmpty {
            return explicitManifest == hostMetalManifest ? explicitManifest : nil
        }
        let requestedRuntime = queryValue("runtime_id", in: request.url)
            ?? queryValue("backend", in: request.url)
            ?? (bodyObject.flatMap { trimmedString("runtime_id", in: $0) ?? trimmedString("backend", in: $0) })
        if let requestedRuntime, !requestedRuntime.isEmpty {
            switch requestedRuntime {
            case "host-metal-v1", "host-metal", ShellRuntimePaths.hostMetalRuntimeID:
                return hostMetalManifest
            default:
                return nil
            }
        }
        return hostMetalManifest
    }
}
