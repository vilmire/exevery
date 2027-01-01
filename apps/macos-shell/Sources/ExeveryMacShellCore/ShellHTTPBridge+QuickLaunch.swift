import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    static func fnv1a64Hex(_ text: String) -> String {
        var hash: UInt64 = 0xcbf29ce484222325
        for byte in text.utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 0x100000001b3
        }
        return String(format: "%016llx", hash)
    }

    static func makePortableInstanceID(displayName: String) -> String {
        let lower = displayName.lowercased()
        var slug = ""
        var prevDash = false
        for scalar in lower.unicodeScalars {
            if (scalar.value >= 97 && scalar.value <= 122) || (scalar.value >= 48 && scalar.value <= 57) {
                slug.unicodeScalars.append(scalar)
                prevDash = false
            } else if !prevDash && !slug.isEmpty {
                slug.append("-")
                prevDash = true
            }
        }
        while slug.hasSuffix("-") { slug.removeLast() }
        if slug.isEmpty { slug = "portable-app" }
        if slug.count > 24 { slug = String(slug.prefix(24)) }
        while slug.hasSuffix("-") { slug.removeLast() }
        let ts = Int(Date().timeIntervalSince1970 * 1000)
        return "\(slug).\(ts)"
    }

    /// Opens an `.exe` file, in one of two modes:
    /// - `"register-and-run"`: adds its folder (or, for a loose file in ~/Downloads, a
    ///   folder of its own) as a portable app and opens it.
    /// - `"quick-run-unregistered"`: opens it in a hidden instance (`quick-run.<hash>`)
    ///   linked to the original folder, without adding it to the library.
    func handleExeQuickLaunch(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        if object["private_known_folders"] != nil {
            return errorResponse(statusCode: 400, code: "known_folder_policy_requires_custom_install", message: "Select private_known_folders through custom install for a new instance.")
        }
        guard let rawExePath = trimmedString("exe_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: exe_path.")
        }
        let mode = trimmedString("mode", in: object) ?? "register-and-run"
        guard ["register-and-run", "quick-run-unregistered"].contains(mode) else {
            return errorResponse(statusCode: 400, code: "invalid_mode", message: "mode must be register-and-run or quick-run-unregistered.")
        }

        let exeURL = URL(fileURLWithPath: rawExePath).standardizedFileURL.resolvingSymlinksInPath()
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: exeURL.path, isDirectory: &isDir), !isDir.boolValue else {
            return errorResponse(statusCode: 404, code: "exe_not_found", message: "The specified executable does not exist: \(rawExePath)")
        }

        if let blockResponse = featureRefusal(action: "quick-launch", target: exeURL.lastPathComponent) {
            return blockResponse
        }

        // Already in the library: open that app, with this .exe if another one was registered.
        if mode == "register-and-run", let matched = findRegisteredInstanceForExe(exeURL: exeURL) {
            guard let instance = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: matched.instanceID),
                  prepareSelectedPortableExecutable(
                    instanceURL: instance,
                    sourceFolderURL: URL(fileURLWithPath: matched.sourceFolder, isDirectory: true),
                    exeName: matched.relativeExePath,
                    displayName: matched.displayName
                  ) else {
                return errorResponse(statusCode: 500, code: "registration_write_failed", message: "Change executable failed.")
            }
            // Its settings are the user's by now; opening the file again keeps them.
            return handleOpenApp(instanceID: matched.instanceID)
        }

        let exeName = exeURL.lastPathComponent.precomposedStringWithCanonicalMapping
        let parentURL = exeURL.deletingLastPathComponent()
        let isLoose = isCommonLooseDirectory(parentURL)
        let sourceFolder: String
        let relativeExePath: String
        let defaultDisplayName: String

        if isLoose {
            let stem = (exeName as NSString).deletingPathExtension
            defaultDisplayName = stem.isEmpty ? exeName : stem
            let wrapperDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
                .appendingPathComponent("portable-singles", isDirectory: true)
                .appendingPathComponent(Self.fnv1a64Hex(exeURL.path), isDirectory: true)
            try? FileManager.default.createDirectory(at: wrapperDir, withIntermediateDirectories: true)
            let linkedExe = wrapperDir.appendingPathComponent(exeName)
            try? FileManager.default.removeItem(at: linkedExe)
            if (try? FileManager.default.linkItem(at: exeURL, to: linkedExe)) == nil {
                try? FileManager.default.copyItem(at: exeURL, to: linkedExe)
            }
            sourceFolder = wrapperDir.path.precomposedStringWithCanonicalMapping
            relativeExePath = exeName
        } else {
            sourceFolder = parentURL.path.precomposedStringWithCanonicalMapping
            relativeExePath = exeName
            defaultDisplayName = parentURL.lastPathComponent.precomposedStringWithCanonicalMapping
        }

        let displayName = trimmedString("display_name", in: object) ?? defaultDisplayName
        let instanceID: String
        if mode == "quick-run-unregistered" {
            instanceID = "quick-run.\(Self.fnv1a64Hex(sourceFolder))"
        } else {
            instanceID = Self.makePortableInstanceID(displayName: displayName)
        }

        let instanceDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
            .appendingPathComponent(instanceID, isDirectory: true)
        let guestTargetPath = Self.folderAppPath(instanceID: instanceID, relative: relativeExePath)

        if FileManager.default.fileExists(atPath: instanceDir.appendingPathComponent("instance.json").path) {
            guard prepareSelectedPortableExecutable(
                instanceURL: instanceDir,
                sourceFolderURL: URL(fileURLWithPath: sourceFolder, isDirectory: true),
                exeName: relativeExePath,
                displayName: displayName
            ) else {
                return errorResponse(statusCode: 500, code: "registration_write_failed", message: "Change executable failed.")
            }
        } else {
            let dataDir = config.context.dataDirectory
            let steps: [[String]] = [
                [
                    "onboarding", "init", instanceID,
                    "--data-dir", dataDir,
                    "--primary-asset", sourceFolder,
                    "--folder-executable", relativeExePath,
                    "--display-name", displayName,
                    "--json"
                ],
                [
                    "onboarding", "plan", instanceID,
                    "--data-dir", dataDir,
                    "--mode", "automatic",
                    "--json"
                ],
                [
                    "onboarding", "mark-install-running", instanceID,
                    "--data-dir", dataDir,
                    "--json"
                ],
                [
                    "onboarding", "mark-install-result", instanceID,
                    "--data-dir", dataDir,
                    "--ok",
                    "--json"
                ],
                [
                    "onboarding", "register", instanceID,
                    "--data-dir", dataDir,
                    "--registration-id", "main",
                    "--label", displayName,
                    "--path", guestTargetPath,
                    "--source", "user-selected",
                    "--confidence", "user-confirmed",
                    "--primary-registration-id", "main",
                    "--json"
                ],
                [
                    "onboarding", "record-verification", instanceID,
                    "--data-dir", dataDir,
                    "--verdict", "passed",
                    "--summary", "One-click portable executable onboarding completed.",
                    "--json"
                ]
            ]
            for stepArgs in steps {
                if let err = runSetupStep(args: stepArgs, action: "exe-quick-launch", target: instanceID) {
                    return err
                }
            }
            if mode == "register-and-run" {
                eventHub.publish(type: "instances.changed", payload: [
                    "reason": "exe-quick-launch",
                    "target": instanceID
                ])
            }
        }

        // The defaults every other way of adding an app gets.
        if let requestedGraphics = trimmedString("graphics_backend", in: object) {
            _ = try? executor.run(args: [
                "container", "config-set", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--graphics-backend", requestedGraphics, "--json"
            ])
        }

        return handleOpenApp(instanceID: instanceID)
    }

    func instanceUsesHostMetalEngine(instanceID: String, metadata: [String: Any]? = nil, migrate: Bool = true) -> Bool {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID)?.appendingPathComponent("instance.json") else {
            return false
        }
        var obj: [String: Any]
        if let metadata { obj = metadata }
        else {
            guard let data = try? Data(contentsOf: instanceURL),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return false }
            obj = object
        }
        if let slug = obj["profile_slug"] as? String,
           Self.hostMetalStoreSlugs.contains(slug) {
            return true
        }
        if let runtimeLock = obj["runtime_lock"] as? [String: Any],
           let vmImage = runtimeLock["vm_image"] as? String,
           vmImage.contains("host-metal") {
            return true
        }
        var cfg = (obj["container_config"] as? [String: Any]) ?? [:]
        let engine = (cfg["engine_backend"] as? String) ?? ""
        if engine == "host-metal-v1" || engine == "host-metal" {
            return true
        }
        // An instance an older version stored without the host-metal engine is
        // moved onto it. Quit only looks up which apps to stop, so it must not
        // migrate anything.
        if !migrate { return true }
        cfg["engine_backend"] = "host-metal-v1"
        let currentGraphics = (cfg["graphics_backend"] as? String) ?? ""
        if currentGraphics.isEmpty || currentGraphics == "wined3d" {
            cfg["graphics_backend"] = "dxmt"
        }
        obj["container_config"] = cfg
        obj["backend"] = "host-metal-v1"
        let currentStatus = (obj["status"] as? String) ?? ""
        if !["installed", "verified", "running", "ready_to_run"].contains(currentStatus) {
            obj["status"] = "installed"
        }
        if let updatedData = try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys]) {
            try? updatedData.write(to: instanceURL, options: .atomic)
        }
        return true
    }

    /// Not the environment's own program, such as its launcher.
    private func isGameRegistration(_ id: String, instanceID: String) -> Bool {
        guard let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else { return false }
        let store = (try? Data(contentsOf: directory.appendingPathComponent("registrations.json"))).flatMap(jsonObject(in:))
        return !id.isEmpty && id != "main" && id != store?["primary_registration_id"] as? String
    }

    public func dispatchHostMetalOpen(instanceID: String, registrationID: String?, utility: String? = nil, recordFPS: Bool = false, lifecycleGuard: Any? = nil, documents: [String] = [], programArguments: [String] = []) -> ShellHTTPResponse {
        var reviewed: String?
        if let lifecycleGuard {
            reviewed = checkedLifecycleArgument(lifecycleGuard, instanceID: instanceID, registrationID: registrationID)
            guard reviewed != nil else { return changedLifecycleTarget() }
        }
        if utility == nil {
            for feature in features {
                if let blocked = feature.beforeProgramOpen(instance: instanceID, registration: registrationID, on: self) {
                    return blocked
                }
            }
        }
        if utility == nil, let blocked = prepareLauncherAddress(instanceID:instanceID) { return blocked }
        if let libraryID = Self.libraryID(ofPrefix: resolveHostMetalPrefixPath(instanceID: instanceID)) {
            Self.libraryImagesReclaimed(libraryID)
        }
        _ = try? refreshPrefixLibraries()
        // From the first moment of an open until it returns, the app reads as
        // running, also during the steps before core is called.
        let launchPrefixPath = resolveHostMetalPrefixPath(instanceID: instanceID)
        #if canImport(AppKit)
        if let registrationID, isGameRegistration(registrationID, instanceID: instanceID) {
            ShellGameHandoff.gameStarts(instanceID: instanceID, prefix: URL(fileURLWithPath: launchPrefixPath).standardizedFileURL.path)
        }
        #endif
        Self.setLaunchInFlight(prefixPath: launchPrefixPath, true)
        // Before anything starts, and for a launcher that is open already.
        let displayPrefix = URL(fileURLWithPath: launchPrefixPath).standardizedFileURL.path
        let displayGame = displayGame(instanceID: instanceID, registrationID: registrationID)
        var placed = true
        #if canImport(AppKit)
        // What runs there stays where it is, unless it is another game that starts.
        let startsGame = utility == nil && isGameRegistration(registrationID ?? "", instanceID: instanceID)
        let canPlace = startsGame || Self.programs(inPrefix: displayPrefix).isEmpty
        #endif
        // Cleared on every return path, after any pid has been recorded.
        defer { Self.setLaunchInFlight(prefixPath: launchPrefixPath, false) }
        guard let instURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        let launchPrefix = URL(fileURLWithPath: launchPrefixPath)
        if Self.isManagedPrefixLocation(launchPrefix),
           !FileManager.default.fileExists(atPath: launchPrefix.path) {
            return errorResponse(statusCode: 409, code: "prefix_location_unavailable",
                                 message: "Reconnect the drive containing this Windows environment.")
        }
        if let unmounted = Self.checkUnmountedExternalDriveForInstance(
            instanceURL: instURL, registrationID: registrationID, utility: utility != nil
        ) {
            eventHub.publish(type: "action.finished", payload: [
                "action": "open",
                "target": instanceID,
                "ok": false,
                "mode": "host-metal-v1",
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
        if FileManager.default.fileExists(atPath: instURL.path) {
            _ = Self.healExcludedInstallerRegistrationsAndRecipe(instanceURL: instURL)
        }
        if !isFreeGameLauncherInstance(instanceID) {
            if let blockResponse = featureRefusal(action: "open", target: instanceID) {
                return blockResponse
            }
            if FileManager.default.fileExists(atPath: instURL.path) {
                _ = Self.autoHealPortableInstanceFromSourceFolder(instanceURL: instURL)
                _ = Self.synchronizeInstanceEntrypoints(instanceURL: instURL)
            }
        }
        syncExternalDrives(instanceID: instanceID)
        if let prepError = ensureHostMetalRuntimePreparedIfNeeded(action: "open", target: instanceID) {
            return prepError
        }
        Self.markHostMetalPrefixLaunched(prefixPath: launchPrefixPath, instanceID: instanceID)
        var args = [
            "container", "launch-metal",
            instanceID,
            "--data-dir", config.context.dataDirectory
        ]
        if let reviewed { args.append(reviewed) }
        for argument in programArguments { args.append("--program-arg=" + argument) }
        for document in documents { args.append("--open-document=" + document) }
        if let registrationID, !registrationID.isEmpty {
            args += ["--registration-id", registrationID]
        }
        if let utility, !utility.isEmpty {
            args += ["--utility", utility]
        }
        if let runner = config.context.metalRunnerPath, !runner.isEmpty {
            args += ["--runner", ShellRuntimePaths.resolveExistingExecutablePath(runner)]
        }
        if let rtDir = resolveEffectiveMetalRuntimeDirectory(), !rtDir.isEmpty {
            args += ["--runtime-dir", rtDir]
        }
        args.append("--json")
        let observers: [ShellProgramLaunch] = utility == nil ? features.compactMap {
            $0.prepareProgramLaunch(instance: instanceID, registration: registrationID, review: lifecycleGuard, on: self)
        } : []
        if observers.contains(where: { $0.cancelled }) {
            observers.forEach { $0(false) }
            return errorResponse(statusCode: 409, code: "launch_cancelled", message: "Launch cancelled.")
        }
        if let mode = observers.compactMap(\.gameMode).first {
            args.append("--game-mode=" + String(mode))
        }
        let requested = observers.compactMap(\.display).first
        #if canImport(AppKit)
        if canPlace {
            placed = displays.place(prefix: displayPrefix, game: displayGame, requested: requested)
        }
        #endif
        let response = launchWithFrameStats(instanceID: instanceID, args: args, enabled: recordFPS)
        let ok = response.statusCode == 200
        observers.forEach { $0(ok) }
        if ok {
            // The first start makes the environment.
            if !placed { displays.place(prefix: displayPrefix, game: displayGame, requested: requested) }
            Self.recordLaunchRunnerPid(prefixPath: launchPrefixPath, responseBody: response.body)
        }
        eventHub.publish(type: "action.finished", payload: [
            "action": "open",
            "target": instanceID,
            "ok": ok,
            "mode": "host-metal-v1",
            "message": ok ? "3D Metal session launched" : "3D Metal launch failed"
        ])
        if ok {
            features.forEach { $0.programOpened(instance: instanceID, registration: registrationID, on: self) }
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-launch-metal",
                "target": instanceID
            ])
        }
        return response
    }
}
