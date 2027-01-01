import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

public enum ShellHTTPProxyResponseFormat {
    case json
    case catalogList
    case runtimeCacheStatus
    case lifecycleAction(action: String, target: String)
}

enum ShellHTTPRoute {
    case proxy(args: [String], responseFormat: ShellHTTPProxyResponseFormat)
    case openApp(instanceID: String)
    /// An `app <action>` lifecycle command (install, verify, repair, ...).
    case appLifecycle(action: String, instanceID: String, profileSlug: String?, args: [String])
    /// Stops a host-metal session (`host-metal:<instance-id>`).
    case stopApp(sessionFile: String)
    case runtimeStatus(sessionFile: String?)
    case customInstall(body: Data?)
    case customInstallControl(body: Data?)
    case customRegisterLaunchTarget(body: Data?)
    case launchCandidates(instanceID: String, library: Bool)
    case installerDownload(body: Data)
    case fileDialog(kind: ShellFileDialogKind)
    case recipeOpen
    case recipeSave(body: Data?)
    /// Layered environments (Wine prefixes that several apps can use): list,
    /// create, and delete those no app uses.
    case envsList
    case envCreate(id: String, label: String?)
    case envDelete(id: String)
    case diskQuotaSet(gigabytes: UInt64)
    case windowsRuntimesGet
    case windowsRuntimesDownload
    case windowsRuntimesSet(enabled: Bool)
    case windowsRuntimeUserFileAdd(path: String)
    case windowsRuntimeUserFileRemove(name: String, arch: String, sha256: String)
    case launcherLinksGet
    case launcherLinksClaim(scheme: String)
    case launcherLinkOpen(uri: String)
    case webLinksGet
    case webLinksClaim(scheme: String)
    case launcherCertificatesGet
    case launcherCertificateTrust(id: String, instanceID: String?)
    case appLocaleSet(instanceID: String, locale: String)
    case appFontSet(instanceID: String, path: String)
    case appChangeExecutable(body: Data?)
    case appAppearance(body: Data?)
    case openInFinder(path: String, createIfMissing: Bool)
    case listInstances
    case folderExecutables(body: Data?)
    case exeInspect(body: Data?)
    case exeQuickLaunch(body: Data?)
    case pendingOpenFiles
    case containerSurface(instanceID: String)
    case installationRecipe(instanceID: String)
    case containerConfigGet(instanceID: String)
    case containerLastExit(instanceID: String)
    case containerTasks(instanceID: String, operation: String?)
    case containerWindows(instanceID: String)
    case containerUsage(instanceID: String, identify: Bool)
    case systemUsage
    case runtimePreparation(start: Bool)
    case runtimePreparationCancel
    case runtimeFiles(add: Bool)
    case containerWindowAct(instanceID: String, target: String, action: String, windowGuard: String?)
    case dotnetStatus(instanceID: String?)
    case dotnetSet(enabled: Bool)
    case dotnetInstall(instanceID: String)
    case containerCommunityRecommendations(instanceID: String)
    case containerShaderCache(instanceID: String, clear: Bool)
    case containerConfigSet(body: Data?)
    case loopbackAliases(instanceID: String)
    case loopbackAliasSave(body: Data?)
    case loopbackAliasApply(body: Data?)
    case controllers
    case displays(body: Data?)
    case libraryArtwork(instanceID: String, registrationID: String?, kind: LibraryArtworkKind, form: LibraryArtworkForm)
    case libraryPicture(name: String)
    case libraryBackground(instanceID: String, registrationID: String?)
    case libraryBackgroundSet(body: Data?)
    case containerDriveAdd(body: Data?)
    case containerDriveRemove(body: Data?)
    case storageBundles(body: Data?, write: Bool)
    case storageImageMaintenanceStatus
    case storageImageMaintenance(body: Data?)
    case revealStorageImage(path: String)
    case storageVolumesGet
    case storageLocationsGet(refresh: Bool)
    case externalDrivesGet(reconnect: UUID?)
    case prefixLibraryAttach(body: Data?)
    case prefixLibraryDisconnect(body: Data?)
    case externalDriveConnect(body: Data?)
    case externalDriveDisconnect(body: Data?)
    case containerScanGames(body: Data?)
    case containerGameOverride(body: Data?)
    case containerLaunchMetal(body: Data?)
    case containerUtility(body: Data?)
    case openSourceNotices
    case hostVersions
    case diagnosticsLiveLogs(url: URL)
    case diagnosticsExportBundle(body: Data?)
    case diagnosticsSupportBundle(body: Data?)
    case diagnosticsSnapshot(url: URL, body: Data?)
    /// `exevery-core snapshot list|create|restore|delete` for one app.
    case snapshots(instanceID: String, action: String, body: Data?)
    case badRequest(code: String, message: String)
    case notFound
}

enum ShellHTTPStringField: Equatable {
    case value(String)
    case missing
    case malformedJSON
}

extension ShellHTTPBridge {
    public func handle(_ request: ShellHTTPRequest) throws -> ShellHTTPResponse {
        guard requestMatchesBridgeBase(request.url) else {
            throw ShellHTTPBridgeError.requestURLMustMatchBridgeBase
        }
        if request.method == .options {
            // Asked again before every single request otherwise.
            return ShellHTTPResponse(statusCode: 204, headers: ["access-control-max-age": "86400"], body: Data())
        }
        // Every route needs the per-launch token: any local process, or any web
        // page posting to loopback, could otherwise call them.
        guard requestHasValidToken(request) else {
            return errorResponse(
                statusCode: 401,
                code: "invalid_bridge_token",
                message: "Missing or invalid shell bridge token."
            )
        }
        if let invalidID = requestSuppliedInstanceIDs(request).first(where: { !ShellInstanceID.isValid($0) }) {
            return errorResponse(
                statusCode: 400,
                code: "invalid_instance_id",
                message: "Invalid instance id.",
                details: ["instance_id": invalidID]
            )
        }

        if request.method == .get && request.url.path == "/health" {
            return jsonResponse(statusCode: 200, object: ["ok": true, "mode": "shell-http"])
        }

        // Moving a whole Windows environment must exclude installs, launches,
        // ejects and app shutdown until the new location has been verified.
        let moving = request.url.path == "/containers/config" && (request.method == .post || request.method == .put)
            && jsonObject(in: request.body)?["move_prefix_to_library"] is String
        if moving && !Self.storageImageGate.beginMaintenance() {
            return errorResponse(statusCode: 409, code: "storage_image_busy", message: "Wait for the current Exevery operation to finish.")
        }
        defer { if moving { Self.storageImageGate.finishMaintenance() } }
        // An app on another disk must stay stoppable; one on this image keeps it from being closed.
        let protectedMutation = !moving && request.method != .get && !["/api/storage/image-maintenance", "/api/storage/bundles", "/app/stop"].contains(request.url.path)
        if protectedMutation, !Self.storageImageGate.beginMutation() {
            return errorResponse(statusCode: 409, code: "storage_image_busy", message: "Wait for disk image management to finish.")
        }
        defer { if protectedMutation { Self.storageImageGate.finishMutation() } }

        switch exeveryCoreRoute(for: request) {
        case .badRequest(let code, let message):
            return errorResponse(statusCode: 400, code: code, message: message)
        case .notFound:
            for feature in features {
                if let response = feature.response(to: request, on: self) { return response }
            }
            return errorResponse(
                statusCode: 404,
                code: "unknown_shell_http_endpoint",
                message: "Unknown shell-http endpoint or method."
            )
        case .proxy(let args, let responseFormat):
            return proxyExeveryCore(args: args, responseFormat: responseFormat)
        case .openApp(let instanceID):
            return handleOpenApp(instanceID: instanceID, recordFPS: jsonObject(in: request.body)?["record_fps"] as? Bool == true, lifecycleGuard: jsonObject(in: request.body)?["lifecycle_guard"])
        case .appLifecycle(let action, let instanceID, let profileSlug, let args):
            // Fonts still on their way into the prefix would make its folder again.
            var reviewedArgs = args
            if action == "install",
               let refusal = appendInstallLibrary(jsonObject(in: request.body)?["prefix_library"], args: &reviewedArgs) {
                return refusal
            }
            if action == "uninstall" {
                let body = jsonObject(in: request.body)
                if body?["expect_unrecorded"] as? Bool == true {
                    guard body?["lifecycle_guard"] == nil,
                          let dir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID),
                          !FileManager.default.fileExists(atPath: dir.appendingPathComponent("instance.json").path)
                    else { return changedLifecycleTarget() }
                    reviewedArgs.append("--expect-unrecorded")
                }
                if let raw = body?["lifecycle_guard"] {
                    guard let argument = checkedLifecycleArgument(raw, instanceID: instanceID) else {
                        return changedLifecycleTarget()
                    }
                    reviewedArgs.append(argument)
                }
                _ = Self.prefixFontWork.wait(timeout: .now() + 30)
            }
            return handleAppLifecycle(action: action, instanceID: instanceID, profileSlug: profileSlug, args: reviewedArgs)
        case .stopApp(let sessionFile):
            return handleStopApp(sessionFile: sessionFile, lifecycleGuard: jsonObject(in: request.body)?["lifecycle_guard"])
        case .runtimeStatus(let sessionFile):
            return handleRuntimeStatus(sessionFile: sessionFile)
        case .customInstall(let body):
            return runtimeNotInstalledResponse() ?? handleCustomInstall(body: body)
        case .customInstallControl(let body):
            return handleCustomInstallControl(body: body)
        case .launchCandidates(let instanceID, let library):
            return handleLaunchCandidates(instanceID: instanceID, library: library)
        case .customRegisterLaunchTarget(let body):
            return handleCustomRegisterLaunchTarget(body: body)
        case .appAppearance(let body):
            return handleAppAppearance(body: body)
        case .installerDownload(let body):
            guard let source = jsonObject(in:body) else { return errorResponse(statusCode:400, code:"invalid_installer_source", message:"Missing installer URL.") }
            return RecipeDownload.choose(source,on:self)
        case .fileDialog(let kind):
            return handleFileDialog(kind: kind, body: request.body)
        case .recipeOpen:
            return handleRecipeOpen()
        case .recipeSave(let body):
            return handleRecipeSave(body: body)
        case .envsList:
            return handleEnvsList()
        case .envCreate(let id, let label):
            return handleEnvCreate(id: id, label: label)
        case .envDelete(let id):
            return handleEnvDelete(id: id)
        case .diskQuotaSet(let gigabytes):
            return handleDiskQuotaSet(gigabytes: gigabytes)
        case .windowsRuntimesDownload:
            guard isWindowsRuntimeInstalled else { return errorResponse(statusCode:409, code:"runtime_not_installed", message:"Install the Windows runtime first.") }
            prefetchCommonWindowsRuntimes()
            return jsonResponse(statusCode:202,object:["accepted":true])
        case .windowsRuntimesGet:
            return handleWindowsRuntimesGet()
        case .windowsRuntimesSet(let enabled):
            return handleWindowsRuntimesSet(enabled: enabled)
        case .windowsRuntimeUserFileAdd(let path):
            return handleWindowsRuntimeUserFileAdd(path: path)
        case .windowsRuntimeUserFileRemove(let name, let arch, let sha256):
            return handleWindowsRuntimeUserFileRemove(name: name, arch: arch, sha256: sha256)
        case .launcherLinksGet:
            return handleLauncherLinksGet()
        case .launcherLinksClaim(let scheme):
            return handleLauncherLinksClaim(scheme: scheme)
        case .webLinksGet:
            return handleWebLinksGet()
        case .webLinksClaim(let scheme):
            return handleWebLinksClaim(scheme: scheme)
        case .launcherLinkOpen(let uri):
            guard acceptsLauncherLink(uri) else {
                return errorResponse(statusCode: 400, code: "invalid_launcher_link",
                                     message: "Exevery opens launcher links and the Windows app links connected in Settings.")
            }
            openLauncherLink(uri)
            return jsonResponse(statusCode: 202, object: ["ok": true, "accepted": true])
        case .launcherCertificatesGet:
            return jsonResponse(statusCode: 200, object: launcherCertificatesPayload())
        case .launcherCertificateTrust(let id, let instanceID):
            return handleLauncherCertificateTrust(id: id, instanceID: instanceID)
        case .appLocaleSet(let instanceID, let locale):
            return handleAppLocaleSet(instanceID: instanceID, locale: locale)
        case .appFontSet(let instanceID, let path):
            return handleAppFontSet(instanceID: instanceID, path: path)
        case .appChangeExecutable(let body):
            return handleAppChangeExecutable(body: body)
        case .openInFinder(let path, let createIfMissing):
            return handleOpenInFinder(path: path, createIfMissing: createIfMissing)
        case .listInstances:
            return handleListInstances(namingIcons: queryValue("pictures", in: request.url) == "1",
                                       currentSettings: queryValue("settings", in: request.url) == "1")
        case .folderExecutables(let body):
            return handleFolderExecutables(body: body)
        case .exeInspect(let body):
            return handleExeInspect(body: body)
        case .exeQuickLaunch(let body):
            return runtimeNotInstalledResponse() ?? handleExeQuickLaunch(body: body)
        case .pendingOpenFiles:
            return handlePendingOpenFiles()
        case .containerSurface(let instanceID):
            return handleContainerSurface(instanceID: instanceID)
        case .installationRecipe(let instanceID):
            return handleInstallationRecipe(instanceID: instanceID)
        case .containerConfigGet(let instanceID):
            return handleContainerConfigGet(instanceID: instanceID)
        case .containerShaderCache(let instanceID, let clear):
            var args = ["container", "shader-cache", instanceID, "--data-dir", config.context.dataDirectory, "--json"]
            if clear { args.append("--clear") }
            return proxyExeveryCore(args: args, responseFormat: .json)
        case .containerCommunityRecommendations(let instanceID):
            // Read-only: the pinned highball-db snapshot's notes for this
            // container's Steam games. Applying one goes through
            // /containers/game-override.
            return proxyExeveryCore(
                args: ["container", "community-recommendations", instanceID, "--data-dir", config.context.dataDirectory, "--json"],
                responseFormat: .json
            )
        case .containerLastExit(let instanceID):
            // Asked when a session has ended. The delay lets its last files settle.
            removeCompanionFiles(after: 10)
            return proxyExeveryCore(
                args: ["container", "last-exit", instanceID, "--data-dir", config.context.dataDirectory, "--json"],
                responseFormat: .json
            )
        case .containerTasks(let instanceID, let operation):
            var args = ["container", "tasks", instanceID]
            if let operation { args.append("--operation=" + operation) }
            return proxyExeveryCore(args: windowHelperArgs(args), responseFormat: .json)
        case .containerWindows(let instanceID):
            // The running session's windows and tray icons (the runtime's
            // window helper, run inside it). Starts nothing.
            return proxyExeveryCore(
                args: windowHelperArgs(["container", "windows", instanceID]),
                responseFormat: .json
            )
        case .containerUsage(let instanceID, let identify):
            return handleContainerUsage(instanceID: instanceID, identify: identify)
        case .runtimeFiles(let add):
            return handleRuntimeFiles(add: add, body: request.body)
        case .runtimePreparationCancel:
            return cancelRuntimePreparation()
        case .runtimePreparation(let start):
            return handleRuntimePreparation(start: start)
        case .systemUsage:
            return handleSystemUsage()
        case .containerWindowAct(let instanceID, let target, let action, let windowGuard):
            var args = ["container", "window-act", instanceID, "--target", target, "--action", action]
            if let windowGuard { args.append("--window-guard=" + windowGuard) }
            let response = proxyExeveryCore(args: windowHelperArgs(args), responseFormat: .json)
            #if canImport(AppKit)
            if action != "close", response.statusCode == 200,
               jsonObject(in: response.body)?["ok"] as? Bool == true {
                let prefix = URL(fileURLWithPath: resolveHostMetalPrefixPath(instanceID: instanceID)).standardizedFileURL.path
                Task { @MainActor in ShellGameHandoff.shared.bringForward(prefix: prefix) }
            }
            #endif
            return response
        case .dotnetStatus(let instanceID):
            var args = ["dotnet", "status", "--data-dir", config.context.dataDirectory]
            if let instanceID { args += ["--instance-id", instanceID] }
            return proxyExeveryCore(args: args, responseFormat: .json)
        case .dotnetSet(let enabled):
            let response = proxyExeveryCore(
                args: ["dotnet", "set", "--data-dir", config.context.dataDirectory, "--enabled", enabled ? "true" : "false"],
                responseFormat: .json
            )
            if response.statusCode == 200, enabled { prefetchDotnetBase() }
            return response
        case .dotnetInstall(let instanceID):
            guard let object = jsonObject(in: request.body), let raw = object["lifecycle_guard"],
                  let review = checkedLifecycleArgument(raw, instanceID: instanceID),
                  let prefix = object["expected_prefix"] as? String, !prefix.contains("\0")
            else { return changedLifecycleTarget() }
            // Minutes: Microsoft's installer runs in the app's prefix.
            let response = proxyExeveryCore(
                args: ["dotnet", "install", instanceID, "--data-dir", config.context.dataDirectory, review, "--expected-prefix=" + prefix],
                responseFormat: .json
            )
            eventHub.publish(type: "instances.changed", payload: ["reason": "dotnet-install", "target": instanceID])
            return response
        case .controllers:
            return handleControllers()
        case .displays(let body):
            return handleDisplays(body: body)
        case .libraryArtwork(let instanceID, let registrationID, let kind, let form):
            return handleLibraryArtwork(instanceID: instanceID, registrationID: registrationID, kind: kind, form: form)
        case .libraryPicture(let name):
            return handleLibraryPicture(name: name, known: Self.headerValues("if-none-match", in: request).first)
        case .libraryBackground(let instanceID, let registrationID):
            return handleLibraryBackground(instanceID: instanceID, registrationID: registrationID)
        case .libraryBackgroundSet(let body):
            return handleLibraryBackgroundSet(body: body)
        case .containerConfigSet(let body):
            return handleContainerConfigSet(body: body)
        case .loopbackAliases(let instanceID):
            return handleLoopbackAliases(instanceID: instanceID)
        case .loopbackAliasSave(let body):
            return handleLoopbackAliasSave(body: body)
        case .loopbackAliasApply(let body):
            return handleLoopbackAliasApply(body: body)
        case .containerDriveAdd(let body):
            return handleContainerDriveAdd(body: body)
        case .containerDriveRemove(let body):
            return handleContainerDriveRemove(body: body)
        case .storageBundles(let body, let write):
            return handleStorageBundles(body: body, write: write)
        case .storageImageMaintenanceStatus:
            return handleStorageImageMaintenanceStatus()
        case .storageImageMaintenance(let body):
            return handleStorageImageMaintenance(body: body)
        case .revealStorageImage(let path):
            return handleRevealStorageImage(path: path)
        case .storageVolumesGet:
            return handleStorageVolumesGet()
        case .storageLocationsGet(let refresh):
            return handleStorageLocationsGet(refresh: refresh)
        case .externalDrivesGet(let reconnect):
            return handleExternalDrivesGet(reconnect: reconnect)
        case .prefixLibraryDisconnect(let body):
            return handlePrefixLibraryDisconnect(body: body)
        case .prefixLibraryAttach(let body):
            return handlePrefixLibraryAttach(body: body)
        case .externalDriveConnect(let body):
            return handleExternalDriveConnect(body: body)
        case .externalDriveDisconnect(let body):
            return handleExternalDriveDisconnect(body: body)
        case .containerScanGames(let body):
            return handleContainerScanGames(body: body)
        case .containerGameOverride(let body):
            return handleContainerGameOverride(body: body)
        case .containerLaunchMetal(let body):
            return handleContainerLaunchMetal(body: body)
        case .containerUtility(let body):
            return handleContainerUtility(body: body)
        case .openSourceNotices:
            return handleOpenSourceNotices()
        case .hostVersions:
            return jsonResponse(statusCode: 200, object: ["host": hostVersions])
        case .diagnosticsLiveLogs(let url):
            return handleDiagnosticsLiveLogs(url: url)
        case .diagnosticsExportBundle(let body):
            return handleDiagnosticsExportBundle(body: body)
        case .diagnosticsSupportBundle(let body):
            return handleDiagnosticsSupportBundle(body: body)
        case .diagnosticsSnapshot(let url, let body):
            return handleDiagnosticsSnapshot(url: url, body: body)
        case .snapshots(let instanceID, let action, let body):
            return handleSnapshots(instanceID: instanceID, action: action, body: body)
        }
    }

    /// What a recipe is checked against: this app's version and its runtime's.
    public var hostVersions: [String: String] {
        var host = ["runtime": ShellRuntimePaths.hostMetalDefaultRevision]
        host["app"] = ExeveryCoreProcessExecutor.appVersionForCore(
            environment: ProcessInfo.processInfo.environment,
            bundleVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
        )
        return host
    }

    public func acceptsEventStream(_ request: ShellHTTPRequest) -> Bool {
        guard request.method == .get, request.url.path == "/events", requestMatchesBridgeBase(request.url) else {
            return false
        }
        if requestHasValidToken(request) {
            return true
        }
        return queryValue("token", in: request.url) == config.token.rawValue
    }

    public func currentRuntimeStatusEventObject() -> [String: Any]? {
        let response = handleRuntimeStatus(sessionFile: nil)
        guard response.statusCode == 200,
              let object = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any]
        else {
            return nil
        }
        return object
    }

    func requestMatchesBridgeBase(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == config.baseURL.scheme?.lowercased(),
              url.host?.lowercased() == config.baseURL.host?.lowercased()
        else {
            return false
        }
        return url.port == config.baseURL.port
    }

    func requestHasValidToken(_ request: ShellHTTPRequest) -> Bool {
        let token = config.token.rawValue
        let authorization = Self.headerValues("authorization", in: request)
        let bridgeToken = Self.headerValues("x-exevery-bridge-token", in: request)
        // Exactly one of each: the listener keeps header case, so `Origin` and
        // `origin` can both arrive, and a pair that disagrees is not a token.
        return authorization == ["Bearer \(token)"] && bridgeToken == [token]
    }

    /// Every value sent for `name`, matched case-insensitively. The listener
    /// keeps header case, so one name can arrive under several keys.
    static func headerValues(_ name: String, in request: ShellHTTPRequest) -> [String] {
        request.headers.filter { $0.key.lowercased() == name }.map(\.value)
    }

    /// Every instance id a request names, from every place a route reads one:
    /// the `/instances/<id>/...` path segment, the `instanceId`/`instance_id`
    /// query items, and the same top-level JSON body fields. Checked once in
    /// `handle(_:)`, so no route sees a malformed id. File access still goes
    /// through `ShellInstanceID.directoryURL`, which checks again.
    func requestSuppliedInstanceIDs(_ request: ShellHTTPRequest) -> [String] {
        var ids: [String] = []
        var path = request.url.path
        for prefix in ["/api", "/v1"] where path.hasPrefix(prefix + "/instances/") {
            path = String(path.dropFirst(prefix.count))
        }
        if path.hasPrefix("/instances/") {
            let segment = String(path.dropFirst("/instances/".count).prefix { $0 != "/" })
            if !segment.isEmpty {
                ids.append(segment)
                // Routes percent-decode the segment again; validate what they will use.
                if let decoded = segment.removingPercentEncoding, decoded != segment {
                    ids.append(decoded)
                }
            }
        }
        for key in ["instanceId", "instance_id"] {
            if let value = queryValue(key, in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines), !value.isEmpty {
                ids.append(value)
            }
        }
        if let body = request.body, !body.isEmpty, let object = jsonObject(in: body) {
            for key in ["instanceId", "instance_id"] {
                if let value = trimmedString(key, in: object) {
                    ids.append(value)
                }
            }
        }
        return ids
    }

    func invalidInstanceIDResponse() -> ShellHTTPResponse {
        errorResponse(statusCode: 400, code: "invalid_instance_id", message: "Invalid instance id.")
    }

    /// Where a prefix lookup for an invalid id points: inside the instances
    /// root, under a dot-name no listing shows and no valid id can equal, so
    /// nothing that reads or writes it can leave the root.
    static func invalidInstancePrefixPath(dataDirectory: String) -> String {
        URL(fileURLWithPath: dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
            .appendingPathComponent(".invalid-instance-id", isDirectory: true)
            .appendingPathComponent("prefix", isDirectory: true)
            .path
    }

    /// Core arguments for a window-helper command: the runner and runtime the
    /// app's sessions use, as for `container open-uri`.
    func windowHelperArgs(_ base: [String]) -> [String] {
        var args = base + ["--data-dir", config.context.dataDirectory]
        if let runner = config.context.metalRunnerPath, !runner.isEmpty {
            args += ["--runner", ShellRuntimePaths.resolveExistingExecutablePath(runner)]
        }
        if let rtDir = resolveEffectiveMetalRuntimeDirectory(), !rtDir.isEmpty {
            args += ["--runtime-dir", rtDir]
        }
        return args + ["--json"]
    }

    public func proxyExeveryCore(args: [String], responseFormat: ShellHTTPProxyResponseFormat, stdin: Data? = nil, presentStats: String? = nil) -> ShellHTTPResponse {
        let lifecycleMetadata: (action: String, target: String)?
        if case .lifecycleAction(let action, let target) = responseFormat {
            lifecycleMetadata = (action, target)
            eventHub.publish(type: "action.started", payload: [
                "action": action,
                "target": target
            ])
            // exevery-core's install markers (EXEVERY_PROFILE_INSTALL_*) are not
            // passed on as `action.progress` events, so the page shows a spinner.
        } else {
            lifecycleMetadata = nil
        }

        do {
            let body: Data
            if let presentStats { body = try executor.run(args: args, presentStats: presentStats) }
            else if let stdin { body = try executor.run(args: args, stdin: stdin) }
            else { body = try executor.run(args: args) }
            guard let responseBody = normalizedResponseBody(body, responseFormat: responseFormat) else {
                if let lifecycleMetadata {
                    publishLifecycleFinished(lifecycleMetadata, ok: false, message: "exevery-core returned an invalid response.")
                }
                return errorResponse(
                    statusCode: 502,
                    code: "exevery_core_invalid_response",
                    message: "exevery-core returned a response that did not match the expected format."
                )
            }
            if let lifecycleMetadata {
                publishLifecycleFinished(lifecycleMetadata, ok: true, message: "\(lifecycleMetadata.action) completed")
            }
            return ShellHTTPResponse(statusCode: 200, body: responseBody)
        } catch ExeveryCoreExecutorError.processFailed(let exitCode, let stderr) {
            if args.prefix(2) == ["container", "stop-metal"],
               let diagnostics = Self.ownedStopDiagnostics(stderr) {
                return errorResponse(statusCode: 409, code: "cleanup_unresolved",
                    message: "Owned runner cleanup is unresolved; no unowned processes were signaled.",
                    details: diagnostics)
            }
            if let diskMessage = Self.extractInsufficientDiskSpaceMessage(from: stderr) {
                if let lifecycleMetadata {
                    publishLifecycleFinished(lifecycleMetadata, ok: false, message: diskMessage)
                }
                return errorResponse(
                    statusCode: 507,
                    code: "insufficient_disk_space",
                    message: diskMessage,
                    details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": compactExcerpt(stderr)])
                )
            }
            if args.prefix(2) == ["container", "move-prefix"] {
                return errorResponse(
                    statusCode: 409,
                    code: "prefix_move_failed",
                    message: stderr.split(separator: "\n").first.map {
                        $0.hasPrefix("Error: ") ? String($0.dropFirst(7)) : String($0)
                    } ?? "The Windows environment could not be moved."
                )
            }
            if let failure = featureFailure(stderr: stderr, step: .command) {
                if let lifecycleMetadata {
                    publishLifecycleFinished(lifecycleMetadata, ok: false, message: failure.message)
                }
                return errorResponse(
                    statusCode: failure.statusCode,
                    code: failure.code,
                    message: failure.message,
                    details: compactDetails(failure.details.merging(
                        ["exit_code": Int(exitCode), "stderr_excerpt": compactExcerpt(stderr)]) { $1 })
                )
            }
            // The app's own installer failed, not the bridge, so this is not a
            // 502.
            if stderr.contains("install script failed with exit code") {
                let message = "The app's own installer did not finish."
                if let lifecycleMetadata {
                    publishLifecycleFinished(lifecycleMetadata, ok: false, message: message)
                }
                return errorResponse(
                    statusCode: 422,
                    code: "installer_failed",
                    message: message,
                    details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": compactExcerpt(stderr)])
                )
            }
            if let lifecycleMetadata {
                publishLifecycleFinished(lifecycleMetadata, ok: false, message: "exevery-core exited with status \(exitCode).")
            }
            return errorResponse(
                statusCode: 502,
                code: "exevery_core_failed",
                message: "exevery-core exited with a nonzero status.",
                details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": compactExcerpt(stderr)])
            )
        } catch {
            if let lifecycleMetadata {
                publishLifecycleFinished(lifecycleMetadata, ok: false, message: "Failed to launch exevery-core.")
            }
            return errorResponse(
                statusCode: 502,
                code: "exevery_core_launch_failed",
                message: "Failed to launch exevery-core.",
                details: compactDetails(["error": String(describing: error)])
            )
        }
    }

    func exeveryCoreRoute(for request: ShellHTTPRequest) -> ShellHTTPRoute {
        let path = request.url.path
        switch (request.method, path) {
        case (.get, "/catalog"):
            return .proxy(args: ["catalog", "list", "--profiles-dir", config.context.profilesDirectory, "--json"], responseFormat: .catalogList)
        case (.get, "/instances"), (.get, "/api/instances"):
            return .listInstances
        case (.get, "/runtime/cache-status"):
            guard let manifestPath = resolveRuntimeManifestPath(for: request, bodyObject: nil) else {
                return .badRequest(code: "invalid_runtime_id", message: "Unsupported or untrusted runtime_id or manifest.")
            }
            return .proxy(args: [
                "runtime", "cache-status",
                "--manifest", manifestPath,
                "--cache-dir", config.context.runtimeCacheDirectory,
                "--json"
            ], responseFormat: .runtimeCacheStatus)
        case (.post, "/runtime/prepare"):
            let bodyObject = request.body.flatMap { $0.isEmpty ? nil : jsonObject(in: $0) }
            let clientSourceDir = queryValue("source_dir", in: request.url)
                ?? (bodyObject.flatMap { trimmedString("source_dir", in: $0) })
            let clientSourceURLBase = queryValue("source_url_base", in: request.url)
                ?? (bodyObject.flatMap { trimmedString("source_url_base", in: $0) })
            if (clientSourceDir != nil && !clientSourceDir!.isEmpty)
                || (clientSourceURLBase != nil && !clientSourceURLBase!.isEmpty) {
                return .badRequest(
                    code: "forbidden_runtime_source_override",
                    message: "Client-supplied source_dir and source_url_base overrides are not permitted."
                )
            }
            guard let manifestPath = resolveRuntimeManifestPath(for: request, bodyObject: bodyObject) else {
                return .badRequest(code: "invalid_runtime_id", message: "Unsupported or untrusted runtime_id or manifest.")
            }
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
            prepareArgs.append("--json")
            return .proxy(args: prepareArgs, responseFormat: .runtimeCacheStatus)
        case (.get, "/runtime-v2/status"):
            // The web UI polls this route for host-metal session state.
            return .runtimeStatus(sessionFile: queryValue("session_file", in: request.url))
        case (.get, "/metrics"):
            return .proxy(
                args: ["metrics", "report", "--data-dir", config.context.dataDirectory, "--json"],
                responseFormat: .json
            )
        case (.post, "/app/open"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                return .openApp(instanceID: instanceID)
            case .missing:
                if case .value(let appID) = stringField("app_id", in: request.body) {
                    let resolvedID = appID.contains(".") ? appID : "\(appID).default"
                    return .openApp(instanceID: resolvedID)
                }
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/install"):
            let rawProfileSlug = stringField("profile_slug", in: request.body)
            let rawAppID = stringField("app_id", in: request.body)
            let rawInstanceID = stringField("instance_id", in: request.body)
            let installerPath = stringField("installer_path", in: request.body)
            let envID = stringField("env_id", in: request.body)
            if rawProfileSlug == .malformedJSON || rawAppID == .malformedJSON || rawInstanceID == .malformedJSON
                || installerPath == .malformedJSON || envID == .malformedJSON {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            let profileSlug: String
            switch (rawProfileSlug, rawAppID) {
            case (.value(let slug), _):
                profileSlug = slug
            case (.missing, .value(let appID)):
                profileSlug = appID
            default:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: profile_slug.")
            }
            let instanceID: String
            switch (rawInstanceID, rawAppID) {
            case (.value(let id), _):
                instanceID = id
            case (.missing, .value(let appID)):
                if case .value(let env) = envID, env != "default" {
                    instanceID = "\(appID).\(env)"
                } else {
                    instanceID = appID.contains(".") ? appID : "\(appID).default"
                }
            default:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            }
            var args = [
                "app", "install", profileSlug,
                "--profiles-dir", config.context.profilesDirectory,
                "--data-dir", config.context.dataDirectory,
                "--instance-id", instanceID
            ]
            if case .value(let installerPath) = installerPath {
                args += ["--installer", installerPath]
            }
            if case .value(let envID) = envID {
                args += ["--env-id", envID]
            }
            args += ["--ndjson"]
            return .appLifecycle(action: "install", instanceID: instanceID, profileSlug: profileSlug, args: args)
        case (.post, "/app/verify"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                let args = ["app", "verify", instanceID, "--data-dir", config.context.dataDirectory, "--ndjson"]
                return .appLifecycle(action: "verify", instanceID: instanceID, profileSlug: nil, args: args)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/repair"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                let args = ["app", "repair", instanceID, "--data-dir", config.context.dataDirectory, "--ndjson"]
                return .appLifecycle(action: "repair", instanceID: instanceID, profileSlug: nil, args: args)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/cleanup"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                let args = ["app", "cleanup", instanceID, "--data-dir", config.context.dataDirectory, "--ndjson"]
                return .appLifecycle(action: "cleanup", instanceID: instanceID, profileSlug: nil, args: args)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/reinstall"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                let args = [
                    "app", "reinstall", instanceID,
                    "--data-dir", config.context.dataDirectory,
                    "--profiles-dir", config.context.profilesDirectory,
                    "--mode", "keep-data",
                    "--explicit-user-confirmed",
                    "--ndjson"
                ]
                return .appLifecycle(action: "reinstall", instanceID: instanceID, profileSlug: nil, args: args)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/uninstall"):
            switch stringField("instance_id", in: request.body) {
            case .value(let instanceID):
                let args = [
                    "app", "uninstall", instanceID,
                    "--data-dir", config.context.dataDirectory,
                    "--mode", "remove-everything",
                    "--explicit-user-confirmed",
                    "--ndjson"
                ]
                return .appLifecycle(action: "uninstall", instanceID: instanceID, profileSlug: nil, args: args)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/app/stop"):
            switch stringField("session_file", in: request.body) {
            case .value(let sessionFile):
                return .stopApp(sessionFile: sessionFile)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: session_file.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/custom/install-template"):
            guard let object = jsonObject(in: request.body), object["template_installer"] is [String: Any],
                  object["launcher_catalog_id"] == nil else {
                return .badRequest(code: "invalid_template", message: "Expected a local installer slot.")
            }
            return .customInstall(body: request.body)
        case (.post, "/custom/install"):
            return .customInstall(body: request.body)
        case (.post, "/custom/install-control"):
            return .customInstallControl(body: request.body)
        case (.post, "/app/appearance"):
            return .appAppearance(body: request.body)
        case (.get, "/container/loopback-aliases"):
            guard let instanceID = queryValue("instance_id", in: request.url) else {
                return .badRequest(code: "missing_required_field", message: "A Windows environment is required.")
            }
            return .loopbackAliases(instanceID: instanceID)
        case (.post, "/container/loopback-aliases"):
            return .loopbackAliasApply(body: request.body)
        case (.put, "/container/loopback-aliases"):
            return .loopbackAliasSave(body: request.body)
        case (.post, "/custom/register-launch-target"):
            return .customRegisterLaunchTarget(body: request.body)
        case (.post, "/dialog/download-installer"):
            return .installerDownload(body:request.body ?? Data())
        case (.post, "/dialog/select-file"):
            return .fileDialog(kind: .file)
        case (.post, "/dialog/select-folder"):
            return .fileDialog(kind: .folder)
        case (.post, "/recipes/open-file"):
            return .recipeOpen
        case (.post, "/recipes/save-file"):
            return .recipeSave(body: request.body)
        case (.post, "/containers/create"):
            guard let object = jsonObject(in: request.body),
                  let name = trimmedString("name", in: object), name.utf8.count <= 320,
                  name.unicodeScalars.count <= 80, name.rangeOfCharacter(from: .controlCharacters) == nil else {
                return .badRequest(code: "invalid_environment_name", message: "Enter a Windows environment name.")
            }
            let id = "windows-environment." + UUID().uuidString.lowercased()
            return .proxy(args: ["container", "create-environment", id, "--data-dir", config.context.dataDirectory,
                                 "--name", name, "--json"], responseFormat: .json)
        case (.get, "/envs"):
            return .envsList
        case (.post, "/envs"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let id = trimmedString("id", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: id.")
            }
            return .envCreate(id: id, label: trimmedString("label", in: object))
        case (.post, "/envs/delete"):
            switch stringField("id", in: request.body) {
            case .value(let id):
                return .envDelete(id: id)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: id.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.put, "/settings/disk-quota"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let raw = object["gb"] as? NSNumber else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: gb.")
            }
            let gb = raw.doubleValue
            // Truncating a negative or fractional quota would silently set
            // another limit than the user asked for.
            guard gb >= 0, gb == gb.rounded(), gb <= 1_048_576 else {
                return .badRequest(
                    code: "invalid_field_value",
                    message: "gb must be a whole number of gigabytes between 0 and 1048576 (0 clears the limit)."
                )
            }
            return .diskQuotaSet(gigabytes: UInt64(gb))
        case (.get, "/settings/launcher-links"):
            return .launcherLinksGet
        case (.put, "/settings/launcher-links"):
            guard let object = jsonObject(in: request.body), let scheme = trimmedString("scheme", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: scheme.")
            }
            return .launcherLinksClaim(scheme: scheme)
        case (.get, "/settings/web-links"):
            return .webLinksGet
        case (.put, "/settings/web-links"):
            guard let object = jsonObject(in: request.body), let scheme = trimmedString("scheme", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: scheme.")
            }
            return .webLinksClaim(scheme: scheme)
        case (.get, "/share-dir"):
            return .proxy(args: ["metrics", "settings-get", "--data-dir", config.context.dataDirectory], responseFormat: .json)
        case (.put, "/share-dir"):
            guard let value = jsonObject(in: request.body)?["value"] as? String else {
                return .badRequest(code: "invalid_share_dir", message: "Choose a Mac folder or reset to the default.")
            }
            return .proxy(args: ["metrics", "settings-set-share-dir", "--data-dir", config.context.dataDirectory, "--value", value], responseFormat: .json)
        case (.put, "/app/share-dir-override"):
            guard let object = jsonObject(in: request.body),
                  let instanceID = trimmedString("instance_id", in: object), ShellInstanceID.isValid(instanceID),
                  let value = object["value"] as? String else {
                return .badRequest(code: "invalid_share_dir", message: "Choose an app and a Mac folder.")
            }
            guard let stamp = trimmedString("expected_created_at", in: object),
                  let previous = object["expected_override"] as? String else {
                return .badRequest(code: "stale_share_dir", message: "The app or its settings changed. Refresh before trying again.")
            }
            return .proxy(args: ["app", "set-share-dir", instanceID, "--data-dir", config.context.dataDirectory,
                                 "--value", value, "--expected-created-at", stamp, "--expected-override", previous], responseFormat: .json)
        case (.get, "/settings/launcher-certificates"):
            return .launcherCertificatesGet
        case (.put, "/settings/launcher-certificates"):
            guard let object = jsonObject(in: request.body), let id = trimmedString("id", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: id.")
            }
            let instanceID = object["instance_id"] as? String
            if object["instance_id"] != nil && instanceID.map(ShellInstanceID.isValid) != true {
                return .badRequest(code: "invalid_instance_id", message: "Invalid instance id.")
            }
            return .launcherCertificateTrust(id: id, instanceID: instanceID)
        case (.post, "/launcher-links/open"):
            guard let object = jsonObject(in: request.body), let uri = trimmedString("uri", in: object),
                  ShellWebLinks.scheme(of: uri) != nil else {
                return .badRequest(code: "invalid_launcher_link", message: "uri must be a link (scheme:…).")
            }
            return .launcherLinkOpen(uri: uri)
        case (.post, "/settings/windows-runtimes/download"):
            return .windowsRuntimesDownload
        case (.get, "/settings/windows-runtimes"):
            return .windowsRuntimesGet
        case (.put, "/settings/windows-runtimes"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let enabled = object["enabled"] as? Bool else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON boolean field: enabled.")
            }
            return .windowsRuntimesSet(enabled: enabled)
        case (.post, "/settings/windows-runtimes/user-files"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let path = object["path"] as? String, path.hasPrefix("/") else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON string field: path (absolute).")
            }
            return .windowsRuntimeUserFileAdd(path: path)
        case (.post, "/settings/windows-runtimes/user-files/remove"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let name = object["name"] as? String, !name.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON string field: name.")
            }
            guard let arch = object["arch"] as? String, arch == "x86" || arch == "x64" else {
                return .badRequest(code: "invalid_field", message: "arch must be x86 or x64.")
            }
            guard let sha256 = object["sha256"] as? String, sha256.count == 64,
                  sha256.allSatisfy({ $0.isHexDigit }) else {
                return .badRequest(code: "invalid_field", message: "Could not verify this file. Refresh the list and try again.")
            }
            return .windowsRuntimeUserFileRemove(name: name, arch: arch, sha256: sha256)
        case (.post, "/open-in-finder"):
            switch stringField("path", in: request.body) {
            case .value(let p):
                let createIfMissing = jsonObject(in: request.body)?["create_if_missing"] as? Bool ?? true
                return .openInFinder(path: p, createIfMissing: createIfMissing)
            case .missing:
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: path.")
            case .malformedJSON:
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
        case (.post, "/onboarding/folder-executables"):
            return .folderExecutables(body: request.body)
        case (.post, "/exe/inspect"):
            return .exeInspect(body: request.body)
        case (.post, "/exe/quick-launch"):
            return .exeQuickLaunch(body: request.body)
        case (.get, "/pending-open-files"):
            return .pendingOpenFiles
        case (.put, "/app/locale"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let instanceID = trimmedString("instance_id", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id.")
            }
            let locale = trimmedString("locale", in: object) ?? "auto"
            return .appLocaleSet(instanceID: instanceID, locale: locale)
        case (.put, "/app/font"):
            guard let object = jsonObject(in: request.body) else {
                return .badRequest(code: "malformed_json_body", message: "Request body must be a JSON object.")
            }
            guard let instanceID = trimmedString("instance_id", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: instance_id")
            }
            return .appFontSet(instanceID: instanceID, path: trimmedString("path", in: object) ?? "")
        case (.post, "/app/change-executable"):
            return .appChangeExecutable(body: request.body)
        case (.get, "/containers/installation-recipe"):
            return .installationRecipe(instanceID: queryValue("instance_id", in: request.url) ?? "")
        case (.get, "/containers/config"):
            guard let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            if queryValue("surface", in: request.url) == "1" {
                return .containerSurface(instanceID: instanceID)
            }
            return .containerConfigGet(instanceID: instanceID)
        case (.get, "/containers/shader-cache"), (.post, "/containers/shader-cache/clear"):
            let fromBody = request.body.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }.flatMap { trimmedString("instance_id", in: $0) }
            guard let instanceID = (queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines)).flatMap({ $0.isEmpty ? nil : $0 }) ?? fromBody else {
                return .badRequest(code: "missing_required_field", message: "Missing required field: instance_id.")
            }
            return .containerShaderCache(instanceID: instanceID, clear: request.method == .post)
        case (.get, "/containers/community-recommendations"):
            guard let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            return .containerCommunityRecommendations(instanceID: instanceID)
        case (.get, "/containers/tasks"):
            guard let id = queryValue("instance_id", in: request.url), !id.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing instance_id.")
            }
            return .containerTasks(instanceID: id, operation: nil)
        case (.post, "/containers/tasks/act"):
            guard let object = jsonObject(in: request.body), let id = trimmedString("instance_id", in: object),
                  let op = object["operation"] as? [String: Any],
                  let action = op["action"] as? String, ["end-task", "stop-service"].contains(action),
                  let bytes = try? JSONSerialization.data(withJSONObject: op), bytes.count <= 4096,
                  let text = String(data: bytes, encoding: .utf8) else {
                return .badRequest(code: "invalid_task", message: "Missing task or session.")
            }
            return .containerTasks(instanceID: id, operation: text)
        case (.get, "/containers/windows"):
            guard let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            return .containerWindows(instanceID: instanceID)
        case (.get, "/runtime/preparation"):
            return .runtimePreparation(start: false)
        case (.post, "/runtime/preparation"):
            return .runtimePreparation(start: true)
        case (.get, "/runtime/files"):
            return .runtimeFiles(add: false)
        case (.post, "/runtime/files"):
            return .runtimeFiles(add: true)
        case (.post, "/runtime/preparation/cancel"):
            return .runtimePreparationCancel
        case (.get, "/system/usage"):
            return .systemUsage
        case (.get, "/containers/usage"):
            guard let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            return .containerUsage(instanceID: instanceID, identify: queryValue("identify_games", in: request.url) == "1")
        case (.get, "/settings/dotnet"):
            let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines)
            return .dotnetStatus(instanceID: (instanceID?.isEmpty ?? true) ? nil : instanceID)
        case (.put, "/settings/dotnet"):
            guard let object = jsonObject(in: request.body), let enabled = object["enabled"] as? Bool else {
                return .badRequest(code: "missing_required_field", message: "Missing required field: enabled.")
            }
            return .dotnetSet(enabled: enabled)
        case (.post, "/containers/dotnet-install"):
            guard let object = jsonObject(in: request.body), let instanceID = trimmedString("instance_id", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required field: instance_id.")
            }
            return .dotnetInstall(instanceID: instanceID)
        case (.post, "/containers/windows/act"):
            guard let object = request.body.flatMap({ try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }),
                  let instanceID = trimmedString("instance_id", in: object),
                  let target = trimmedString("target", in: object),
                  let action = trimmedString("action", in: object) else {
                return .badRequest(code: "missing_required_field", message: "Missing required fields: instance_id, target, action.")
            }
            var windowGuard: String?
            if target.hasPrefix("window:") {
                guard let fields = object["window_guard"] as? [String: Any],
                      let pid = fields["pid"] as? UInt32, pid > 0,
                      fields["exe"] is String, fields["class"] is String,
                      let revision = fields["session_revision"] as? String, !revision.isEmpty,
                      let bytes = try? JSONSerialization.data(withJSONObject: fields), bytes.count <= 8192,
                      let text = String(data: bytes, encoding: .utf8) else {
                    return .badRequest(code: "missing_required_field", message: "Missing required field: window_guard.")
                }
                windowGuard = text
            }
            return .containerWindowAct(instanceID: instanceID, target: target, action: action, windowGuard: windowGuard)
        case (.get, "/containers/last-exit"):
            guard let instanceID = queryValue("instance_id", in: request.url)?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            return .containerLastExit(instanceID: instanceID)
        case (.get, "/controllers"):
            return .controllers
        case (.get, "/displays"):
            return .displays(body: nil)
        case (.post, "/displays"):
            return .displays(body: request.body ?? Data())
        case (.get, "/library/artwork"):
            guard let instanceID = queryValue("instance_id", in: request.url), !instanceID.isEmpty,
                  let kind = queryValue("kind", in: request.url).flatMap(LibraryArtworkKind.init(rawValue:)) else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameters: instance_id, kind.")
            }
            return .libraryArtwork(
                instanceID: instanceID, registrationID: queryValue("registration_id", in: request.url), kind: kind,
                form: queryValue("pictures", in: request.url) != "1" ? .dataURL : queryValue("size", in: request.url) == "card" ? .card : .full)
        case (.get, "/library/picture"):
            return .libraryPicture(name: queryValue("name", in: request.url) ?? "")
        case (.get, "/library/background"):
            guard let instanceID = queryValue("instance_id", in: request.url), !instanceID.isEmpty else {
                return .badRequest(code: "missing_required_field", message: "Missing required query parameter: instance_id.")
            }
            return .libraryBackground(instanceID: instanceID, registrationID: queryValue("registration_id", in: request.url))
        case (.post, "/library/background"):
            return .libraryBackgroundSet(body: request.body)
        case (.post, "/containers/config"), (.put, "/containers/config"):
            return .containerConfigSet(body: request.body)
        case (.post, "/containers/drives/add"):
            return .containerDriveAdd(body: request.body)
        case (.post, "/containers/drives/remove"):
            return .containerDriveRemove(body: request.body)
        case (.get, "/api/storage/bundles"):
            return .storageBundles(body: nil, write: false)
        case (.post, "/api/storage/bundles"):
            return .storageBundles(body: request.body, write: true)
        case (.get, "/api/storage/image-maintenance"):
            return .storageImageMaintenanceStatus
        case (.post, "/api/storage/image-maintenance"):
            return .storageImageMaintenance(body: request.body)
        case (.post, "/api/storage/reveal-image"):
            guard case .value(let path) = stringField("path", in: request.body) else {
                return .badRequest(code: "missing_required_field", message: "Missing required JSON field: path.")
            }
            return .revealStorageImage(path: path)
        case (.get, "/api/storage/locations"):
            return .storageLocationsGet(refresh: queryValue("refresh", in: request.url) == "1")
        case (.get, "/api/storage/volumes"):
            return .storageVolumesGet
        case (.get, "/api/drives/external"), (.get, "/drives/external"):
            let id = queryValue("reconnect", in: request.url).flatMap(UUID.init(uuidString:))
            return .externalDrivesGet(reconnect: id)
        case (.post, "/api/drives/prefix-libraries/attach"):
            return .prefixLibraryAttach(body: request.body)
        case (.post, "/api/drives/prefix-libraries/disconnect"):
            return .prefixLibraryDisconnect(body: request.body)
        case (.post, "/api/drives/connect"), (.post, "/api/drives/mount"),
             (.post, "/drives/connect"), (.post, "/drives/mount"):
            return .externalDriveConnect(body: request.body)
        case (.post, "/api/drives/disconnect"), (.post, "/api/drives/unmount"),
             (.post, "/drives/disconnect"), (.post, "/drives/unmount"):
            return .externalDriveDisconnect(body: request.body)
        case (.post, "/containers/scan-games"):
            return .containerScanGames(body: request.body)
        case (.post, "/containers/game-override"):
            return .containerGameOverride(body: request.body)
        case (.post, "/containers/launch-metal"):
            return .containerLaunchMetal(body: request.body)
        case (.post, "/containers/utility"):
            return .containerUtility(body: request.body)
        case (.get, "/open-source-notices"), (.get, "/notices"):
            return .openSourceNotices
        case (.get, "/host-versions"):
            return .hostVersions
        case (.get, "/api/diagnostics/live-logs"), (.get, "/diagnostics/live-logs"):
            return .diagnosticsLiveLogs(url: request.url)
        case (.post, "/api/diagnostics/export-bundle"), (.post, "/diagnostics/export-bundle"):
            return .diagnosticsExportBundle(body: request.body)
        case (.post, "/api/diagnostics/support-bundle"), (.post, "/diagnostics/support-bundle"):
            return .diagnosticsSupportBundle(body: request.body)
        case (.get, "/api/diagnostics/snapshot"), (.get, "/diagnostics/snapshot"),
             (.post, "/api/diagnostics/snapshot"), (.post, "/diagnostics/snapshot"):
            return .diagnosticsSnapshot(url: request.url, body: request.body)
        default:
            let normalizedInstancePath: String
            if path.hasPrefix("/api/instances/") {
                normalizedInstancePath = String(path.dropFirst("/api".count))
            } else if path.hasPrefix("/v1/instances/") {
                normalizedInstancePath = String(path.dropFirst("/v1".count))
            } else {
                normalizedInstancePath = path
            }
            if normalizedInstancePath.hasPrefix("/instances/") {
                if request.method == .get && normalizedInstancePath.hasSuffix("/launch-candidates") {
                    let raw = normalizedInstancePath.dropFirst("/instances/".count).dropLast("/launch-candidates".count)
                    let id = String(raw).removingPercentEncoding ?? String(raw)
                    if !id.isEmpty && !id.contains("/") {
                        return .launchCandidates(instanceID: id, library: queryValue("scope", in: request.url) == "library")
                    }
                }
                for (suffix, method, action) in Self.snapshotRoutes
                where request.method == method && normalizedInstancePath.hasSuffix(suffix) {
                    let raw = normalizedInstancePath.dropFirst("/instances/".count).dropLast(suffix.count)
                    let id = String(raw).removingPercentEncoding ?? String(raw)
                    if !id.isEmpty && !id.contains("/") {
                        return .snapshots(instanceID: id, action: action, body: request.body)
                    }
                }
            }
            return .notFound
        }
    }

    public func jsonObject(in body: Data?) -> [String: Any]? {
        guard let body else {
            return nil
        }
        return try? JSONSerialization.jsonObject(with: body) as? [String: Any]
    }

    public func trimmedString(_ name: String, in object: [String: Any]) -> String? {
        guard let value = object[name] as? String else {
            return nil
        }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    // Quoting was resolved by the editor. Never trim a value or drop a positional argument.
    func programArguments(_ name: String, in object: [String: Any]) -> [String]? {
        guard let raw = object[name] else { return [] }
        guard let values = raw as? [String],
              values.allSatisfy({ !$0.utf8.contains(0) && !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }) else { return nil }
        return values
    }

    public func queryValue(_ name: String, in url: URL) -> String? {
        URLComponents(url: url, resolvingAgainstBaseURL: false)?
            .queryItems?
            .first(where: { $0.name == name })?
            .value?
            .replacingOccurrences(of: "+", with: " ")
    }

    func stringField(_ name: String, in body: Data?) -> ShellHTTPStringField {
        guard let body else {
            return .missing
        }
        guard let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any] else {
            return .malformedJSON
        }
        guard let value = object[name] as? String, !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return .missing
        }
        return .value(value)
    }

    func normalizedResponseBody(_ body: Data, responseFormat: ShellHTTPProxyResponseFormat) -> Data? {
        switch responseFormat {
        case .json:
            return (try? JSONSerialization.jsonObject(with: body)) == nil ? nil : body
        case .catalogList:
            return normalizeCatalogList(body)
        case .runtimeCacheStatus:
            return normalizeRuntimeCacheStatus(body)
        case .lifecycleAction(let action, let target):
            return normalizeLifecycleActionResult(body, action: action, target: target)
        }
    }

    /// The last `count` non-empty lines of a file, reading at most its last
    /// `window` bytes. A line cut by the window's start is dropped.
    public static func lastNonEmptyLines(ofFileAt url: URL, count: Int, window: UInt64 = 64 * 1024) -> [String] {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return [] }
        defer { try? handle.close() }
        guard let size = try? handle.seekToEnd() else { return [] }
        let start = size > window ? size - window : 0
        guard (try? handle.seek(toOffset: start)) != nil,
              let data = try? handle.readToEnd(), !data.isEmpty
        else { return [] }
        var lines = String(decoding: data, as: UTF8.self).components(separatedBy: .newlines)
        if start > 0, !lines.isEmpty { lines.removeFirst() }
        return Array(
            lines.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
                .suffix(count)
        )
    }

    /// Core's refusals of the file or folder the user picked
    /// (exevery-core/src/onboarding.rs). Messages stay path-free; raw
    /// diagnostics are omitted from private client input-error details.
    static func classifyUserAssetRejection(from stderr: String, privateContract: Bool = false) -> (code: String, message: String)? {
        if privateContract && (stderr.contains("private onboarding requires") || stderr.contains("private staged asset")
            || stderr.contains("private policy requires") || stderr.contains("private path")
            || stderr.contains("private files must") || stderr.contains("private data directory")
            || stderr.contains("private known folders require")) {
            return ("private_asset_staging_rejected", "Private installation requires a fresh instance and dedicated private storage with an independent selected asset.")
        }
        if privateContract && (stderr.contains("folder primary assets require --folder-executable")
            || stderr.contains("--folder-executable can only be used with a folder primary asset")
            || stderr.contains("folder executable must")
            || stderr.contains("folder executable cannot")
            || stderr.contains("M0 onboarding init only accepts")) {
            return ("invalid_launch_target", "Choose a supported Windows installer or a folder with a valid executable inside it.")
        }
        if stderr.contains("EXEVERY_INVALID_LAUNCH_TARGET") {
            return ("invalid_launch_target", "The chosen file is not a readable, complete Windows program.")
        }
        if stderr.contains("primary asset must be an existing file or folder") {
            return ("primary_asset_missing", "The chosen file or folder no longer exists.")
        }
        return nil
    }

    static func extractInsufficientDiskSpaceMessage(from stderr: String) -> String? {
        for line in stderr.components(separatedBy: .newlines) {
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if let range = trimmed.range(of: "insufficient_disk_space:") {
                return String(trimmed[range.lowerBound...])
            }
        }
        if stderr.contains("insufficient_disk_space") || stderr.contains("(os error \(ENOSPC))") {
            return "Not enough free disk space."
        }
        return nil
    }

    public func jsonResponse(statusCode: Int, object: [String: Any]) -> ShellHTTPResponse {
        let body = (try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])) ?? Data("{}".utf8)
        return ShellHTTPResponse(statusCode: statusCode, body: body)
    }

    public func errorResponse(
        statusCode: Int,
        code: String,
        message: String,
        details: [String: Any]? = nil
    ) -> ShellHTTPResponse {
        var error: [String: Any] = ["code": code, "message": message]
        var root: [String: Any] = ["ok": false]
        var headers: [String: String] = ["content-type": "application/json"]
        if let details, !details.isEmpty {
            error["details"] = details
            root["details"] = details
            if let retryAfter = details["retry_after_seconds"] as? Int {
                error["retry_after_seconds"] = retryAfter
                root["retry_after_seconds"] = retryAfter
                headers["retry-after"] = String(retryAfter)
            }
            if let capKey = details["capabilityKey"] as? String {
                let reqTier = (details["requiredTier"] as? String) ?? "paid"
                let effTier = (details["effectiveTier"] as? String) ?? "free"
                error["capabilityKey"] = capKey
                error["requiredTier"] = reqTier
                error["effectiveTier"] = effTier
                root["code"] = code
                root["capabilityKey"] = capKey
                root["requiredTier"] = reqTier
                root["effectiveTier"] = effTier
            }
            if let errCode = details["error_code"] as? String {
                error["error_code"] = errCode
                root["error_code"] = errCode
            }
            if let st = details["status"] as? String {
                error["status"] = st
                root["status"] = st
            }
            if let trialAvail = details["trial_available"] as? Bool {
                error["trial_available"] = trialAvail
                root["trial_available"] = trialAvail
            }
            if let preserveData = details["preserve_installed_data"] as? Bool {
                error["preserve_installed_data"] = preserveData
                root["preserve_installed_data"] = preserveData
            }
        }
        root["error"] = error
        let body = (try? JSONSerialization.data(withJSONObject: root, options: [.sortedKeys])) ?? Data("{}".utf8)
        return ShellHTTPResponse(statusCode: statusCode, headers: headers, body: body)
    }

    func compactDetails(_ details: [String: Any]) -> [String: Any] {
        details.filter { _, value in
            if let string = value as? String {
                return !string.isEmpty
            }
            return true
        }
    }

    func compactExcerpt(_ value: String, limit: Int = 500) -> String {
        if value.count <= limit {
            return value
        }
        return String(value.prefix(limit)) + "…"
    }
}
