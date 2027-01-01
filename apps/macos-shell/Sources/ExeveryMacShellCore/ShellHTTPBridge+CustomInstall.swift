import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    func launcherInstanceExistsResponse() -> ShellHTTPResponse {
        errorResponse(statusCode: 409, code: "launcher_instance_exists",
            message: "An environment with this ID already exists. Select a new environment ID to install the launcher.")
    }

    func handleCustomInstall(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let displayName = trimmedString("display_name", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: display_name.")
        }
        let recipe: InstallationRecipe?
        do {
            recipe = try object["installation_recipe"].map(InstallationRecipe.parse)
        } catch {
            return errorResponse(statusCode: 400, code: "invalid_installation_recipe", message: "Invalid installation recipe.")
        }
        let address = object["required_loopback"] as? String
        if object["required_loopback"] != nil && (recipe == nil || object["game_launcher"] as? Bool != true ||
            !ShellLoopbackAliases.isAdditionalAddress(address ?? "")) {
            return errorResponse(statusCode:400,code:"invalid_loopback_address",message:"Invalid launcher address.")
        }
        let scanner = trimmedString("library_scan", in: object)
        // Sent when the recipe asks: what the user chose on the install screen or its dialog.
        let scanDrives = object["library_scan_drives"] as? Bool
        if object["library_scan"] != nil && (recipe == nil || object["game_launcher"] as? Bool != true ||
            scanner == nil || (scanner?.utf8.count ?? 0) > 16384) {
            return errorResponse(statusCode: 400, code: "invalid_installation_recipe", message: "Invalid installation recipe.")
        }
        let launcherRecipe = trimmedString("launcher_recipe", in: object)
        if object["launcher_recipe"] != nil {
            guard let launcherRecipe, launcherRecipe.utf8.count <= 8192, recipe != nil,
                  object["game_launcher"] as? Bool == true, object["template_installer"] != nil,
                  object["launcher_catalog_id"] == nil, object["install_folder"] == nil,
                  object["installer_arguments"] == nil else {
                return errorResponse(statusCode: 400, code: "invalid_installation_recipe", message: "Invalid launcher recipe.")
            }
        }
        if object["launcher_catalog_id"] != nil {
            return errorResponse(statusCode: 400, code: "invalid_launcher_source", message: "Choose a local installer file.")
        }
        guard let primaryAssetPath = trimmedString("primary_asset_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: primary_asset_path.")
        }
        if let value = object["private_known_folders"], CFGetTypeID(value as CFTypeRef) != CFBooleanGetTypeID() {
            return errorResponse(statusCode: 400, code: "invalid_known_folder_policy", message: "private_known_folders must be a boolean.")
        }
        let privateKnownFolders = object["private_known_folders"] as? Bool ?? false
        if let value = object["game_launcher"], CFGetTypeID(value as CFTypeRef) != CFBooleanGetTypeID() {
            return errorResponse(statusCode: 400, code: "invalid_game_launcher", message: "game_launcher must be a boolean.")
        }
        let gameLauncher = object["game_launcher"] as? Bool ?? false
        let requestedLocale = trimmedString("locale", in: object)
        if let requestedLocale, !Self.isPlausibleLocaleValue(requestedLocale) {
            return errorResponse(statusCode: 400, code: "invalid_locale", message: "locale must be a locale name such as ja_JP.UTF-8, or auto.")
        }
        let folderExecutable = trimmedString("folder_executable", in: object)
        let installMode = trimmedString("install_mode", in: object) ?? "semi-automatic"
        guard ["automatic", "semi-automatic", "semi_automatic"].contains(installMode) else {
            return errorResponse(statusCode: 400, code: "invalid_install_mode", message: "install_mode must be automatic or semi-automatic.")
        }
        let requestedEngine = trimmedString("engine_backend", in: object) ?? "host-metal-v1"
        // Host-metal is the only engine.
        guard ["host-metal-v1", "host-metal"].contains(requestedEngine) else {
            return errorResponse(statusCode: 400, code: "invalid_engine_backend", message: "engine_backend must be host-metal-v1.")
        }
        let canonicalEngine = "host-metal-v1"
        let requestedGraphics = trimmedString("graphics_backend", in: object)
        guard var installerArgs = programArguments("installer_arguments", in: object) else {
            return errorResponse(statusCode: 400, code: "invalid_arguments", message: "Enter valid arguments for the Windows program.")
        }
        let destination = trimmedString("install_folder", in: object)
        if let destination, !Self.validInstallFolder(destination) {
            return errorResponse(statusCode: 400, code: "invalid_install_folder", message: "Choose a Windows folder on a connected drive.")
        }

        if !gameLauncher, !isFreeGameLauncherInstance(instanceID) {
            if let blockResponse = featureRefusal(action: "custom-install", target: instanceID) {
                return blockResponse
            }
        }
        guard let existingInstanceDir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        if FileManager.default.fileExists(atPath: existingInstanceDir.appendingPathComponent("instance.json").path) {
            for feature in features {
                if let blocked = feature.beforeProgramChange(instance: instanceID, on: self) { return blocked }
            }
        }
        guard reserveInstall(instanceID) else {
            return errorResponse(statusCode: 409, code: "custom_install_in_progress",
                message: "A custom install is already running for this instance id.")
        }
        var dispatched = false
        defer {
            if !dispatched { finishCustomInstall(instanceID) }
        }

        var staged: TemplateInstaller?
        defer { withExtendedLifetime(staged) {} }
        if object["template_installer"] != nil {
            guard let slot = object["template_installer"] as? [String: Any],
                  let expected = slot["expected"] as? String,
                  expected.isEmpty || TemplateInstaller.isDigest(expected),
                  !privateKnownFolders, folderExecutable == nil else {
                return errorResponse(statusCode: 400, code: "invalid_template", message: "Invalid installer slot.")
            }
            do {
                let copy = try TemplateInstaller(path: primaryAssetPath)
                if copy.digest != expected && copy.digest != (slot["approved"] as? String) {
                    return errorResponse(statusCode: 409, code: "review_installer",
                        message: "Review the selected installer.", details: ["actual": copy.digest])
                }
                staged = copy
            } catch let error as CocoaError where error.code == .fileWriteOutOfSpace {
                return errorResponse(statusCode: 507, code: "insufficient_disk_space", message: "Not enough space to prepare the installer.")
            } catch {
                return errorResponse(statusCode: 422, code: "installer_read_failed",
                    message: "Could not prepare the selected installer.")
            }
        }

        eventHub.publish(type: "action.started", payload: [
            "action": "custom-install",
            "target": instanceID
        ])

        var effectivePrimaryAssetPath = staged?.url.path ?? primaryAssetPath
        var effectiveFolderExecutable = folderExecutable
        if staged == nil && !privateKnownFolders && effectiveFolderExecutable == nil {
            let assetURL = URL(fileURLWithPath: primaryAssetPath).standardizedFileURL.resolvingSymlinksInPath()
            var isAssetDir: ObjCBool = false
            if FileManager.default.fileExists(atPath: assetURL.path, isDirectory: &isAssetDir),
               !isAssetDir.boolValue,
               assetURL.pathExtension.lowercased() == "exe" {
                let exeName = assetURL.lastPathComponent.precomposedStringWithCanonicalMapping
                let parentURL = assetURL.deletingLastPathComponent()
                let isLoose = isCommonLooseDirectory(parentURL)
                if !isLoose,
                   !exeLooksLikeInstaller(exeName: exeName, isLooseInCommonDir: false, folderURL: parentURL) {
                    let siblingEntries = ((try? FileManager.default.contentsOfDirectory(atPath: parentURL.path)) ?? [])
                        .filter { !$0.hasPrefix(".") }
                    let hasSiblingDataOrDir = siblingEntries.count > 1 && siblingEntries.contains(where: { name in
                        let ext = (name as NSString).pathExtension.lowercased()
                        return ext != "exe" && ext != "msi" && ext != "txt" && ext != "md"
                    })
                    if hasSiblingDataOrDir {
                        effectivePrimaryAssetPath = parentURL.path.precomposedStringWithCanonicalMapping
                        effectiveFolderExecutable = exeName
                    }
                }
            }
        }

        if FileManager.default.fileExists(atPath: existingInstanceDir.path) {
            if privateKnownFolders || Self.instanceUsesPrivateKnownFolders(instanceURL: existingInstanceDir) {
                return errorResponse(statusCode: 409, code: "known_folder_policy_requires_new_instance", message: "Private known folders require a new instance; existing data is preserved.")
            }
            return launcherInstanceExistsResponse()
        }

        // Private requests copy only the explicit selection, never inferred siblings.
        // Core remains the authority for dedicated-root eligibility and fresh init.
        var privateStaging: PrivateAssetStaging?
        // Retain through init as well as plan, including init's failure return.
        defer { withExtendedLifetime(privateStaging) {} }
        if privateKnownFolders {
            do {
                privateStaging = try PrivateAssetStaging(data: config.context.dataDirectory, source: primaryAssetPath)
                effectivePrimaryAssetPath = privateStaging!.path
            } catch let error as PrivateAssetStaging.Rejection where error.systemError == ENOSPC {
                return errorResponse(statusCode: 507, code: "insufficient_disk_space",
                    message: "Not enough free disk space to prepare private installation.")
            } catch let error as PrivateAssetStaging.Rejection where error.systemError == EIO {
                return errorResponse(statusCode: 502, code: "private_asset_staging_failed",
                    message: "Private storage could not be read or written. Try again after checking the storage device.")
            } catch {
                return errorResponse(statusCode: 422, code: "private_asset_staging_rejected",
                    message: "The selected asset could not be safely copied into private storage. Choose a readable, independent file or folder and try again.")
            }
        }
        // Read the approved copy for a template, so installer detection
        // and installation use the same file. NSIS requires /D= last.
        if let destination, effectiveFolderExecutable == nil,
           let flag = Self.installFolderArgument(installerPath: effectivePrimaryAssetPath, folder: destination) {
            installerArgs.append(flag)
        }
        var initArgs = [
            "onboarding", "init", instanceID,
            "--data-dir", config.context.dataDirectory,
            "--primary-asset", effectivePrimaryAssetPath,
            "--display-name", displayName,
            "--engine-backend", canonicalEngine,
            "--json"
        ]
        if let refusal = appendInstallLibrary(object["prefix_library"], args: &initArgs) { return refusal }
        if privateKnownFolders { initArgs += ["--private-known-folders"] }
        if gameLauncher { initArgs.append("--game-launcher") }
        if let effectiveFolderExecutable {
            initArgs += ["--folder-executable", effectiveFolderExecutable]
        }
        let flow: InstallationFlow?
        do {
            flow = try object["installation_flow"].map { value in
                guard recipe != nil, staged != nil || effectiveFolderExecutable != nil else {
                    throw InstallationFlow.Failure.invalid
                }
                return try InstallationFlow(value, folder:effectiveFolderExecutable != nil)
            }
        } catch InstallationFlow.Failure.checksum {
            return errorResponse(statusCode:409,code:"installer_checksum_mismatch",message:"Prerequisite checksum mismatch.")
        } catch InstallationFlow.Failure.cancelled {
            return errorResponse(statusCode:409,code:"custom_install_cancelled",message:"Installation cancelled.")
        } catch {
            return errorResponse(statusCode:422,code:"invalid_installation_recipe",message:"Could not prepare prerequisites.")
        }
        defer { withExtendedLifetime(flow) {} }
        if let error = runSetupStep(args: initArgs, action: "custom-install", target: instanceID, privateDiagnostics: privateKnownFolders) {
            recordInstallFailure(instanceID, response: error)
            return error
        }
        do {
            try recipe?.save(in: existingInstanceDir, scan: scanner, drives: scanDrives)
            if let address { try ShellLoopbackAliases.declare(address,in:existingInstanceDir) }
        } catch {
            let failure = errorResponse(statusCode: 500, code: "installation_recipe_write_failed",
                message: "Could not save the installation recipe.")
            recordInstallFailure(instanceID, response: failure)
            return failure
        }
        // Before the installer runs: it writes its text in the system code
        // page, so a locale chosen after install can be too late.
        if let requestedLocale {
            Self.writeInstanceLocale(instanceURL: existingInstanceDir, locale: requestedLocale)
        }
        if !privateKnownFolders, effectiveFolderExecutable != nil,
           FileManager.default.fileExists(atPath: existingInstanceDir.path) {
            try? (effectivePrimaryAssetPath + "\n").write(
                to: existingInstanceDir.appendingPathComponent("source-folder.txt"),
                atomically: true,
                encoding: .utf8
            )
        }

        var cfgArgs = [
            "container", "config-set",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--engine-backend", canonicalEngine
        ]
        if let requestedGraphics {
            cfgArgs += ["--graphics-backend", requestedGraphics]
        }
        cfgArgs.append("--json")
        if gameLauncher {
            cfgArgs += ["--game-launcher", "true"]
            if let error = runSetupStep(args: cfgArgs, action: "custom-install", target: instanceID, privateDiagnostics: privateKnownFolders) {
                recordInstallFailure(instanceID, response: error)
                return error
            }
        } else {
            _ = try? executor.run(args: cfgArgs)
        }

        var planArgs = [
            "onboarding", "plan", instanceID,
            "--data-dir", config.context.dataDirectory,
            "--mode", installMode == "semi_automatic" ? "semi-automatic" : installMode,
            "--json"
        ]
        // Pass only an explicitly reviewed plan. The installation report is diagnostic.
        let input = existingInstanceDir.appendingPathComponent("launcher-\(UUID().uuidString).luau")
        defer { if launcherRecipe != nil { try? FileManager.default.removeItem(at: input) } }
        if let launcherRecipe {
            do { try Data(launcherRecipe.utf8).write(to: input, options: .withoutOverwriting) }
            catch {
                let failure = errorResponse(statusCode: 500, code: "installation_recipe_write_failed", message: "Could not save the launcher recipe.")
                recordInstallFailure(instanceID, response: failure)
                return failure
            }
            planArgs += ["--launcher-recipe", input.path]
        }
        if let flow { planArgs += flow.arguments }
        planArgs += installerArgs.map { "--installer-arg=\($0)" }
        if let error = runSetupStep(args: planArgs, action: "custom-install", target: instanceID, privateDiagnostics: privateKnownFolders) {
            recordInstallFailure(instanceID, response: error)
            return error
        }

        // The plan now owns a verified private copy.
        if staged != nil { pendingInstallers.consumed(primaryAssetPath) }
        let dispatchWork = CustomInstallDispatchWork(
            instanceID: instanceID,
            displayName: displayName,
            effectiveFolderExecutable: effectiveFolderExecutable,
            retry: false, observeLauncher:gameLauncher
        )
        dispatched = true
        enqueueInstall(dispatchWork)

        return jsonResponse(statusCode: 202, object: [
            "ok": true,
            "mode": "shell-http",
            "accepted": true,
            "instance_id": instanceID,
            "message": "Custom install accepted; dispatch continues in the background."
        ])
    }

    static func validInstallFolder(_ path: String) -> Bool {
        let parts = path.components(separatedBy: "\\")
        guard path.utf16.count <= 240, parts.count > 1, parts[0].range(of: "^[C-Y]:$", options: .regularExpression) != nil,
              !["windows", "$recycle.bin", "system volume information"].contains(parts[1].lowercased()) else { return false }
        let invalid = CharacterSet(charactersIn: "<>:\"/|?*").union(.controlCharacters)
        return parts.dropFirst().allSatisfy {
            !$0.isEmpty && !$0.hasSuffix(".") && !$0.hasSuffix(" ") && $0.rangeOfCharacter(from: invalid) == nil &&
            $0.range(of: #"^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)"#, options: [.regularExpression, .caseInsensitive]) == nil
        }
    }

    /// The command-line argument that sets an installer's folder, by the
    /// installer's kind: Inno Setup's `/DIR=`, NSIS's `/D=` (which must come
    /// last). Nil for any other kind, or a file that cannot be read.
    static func installFolderArgument(installerPath: String, folder: String) -> String? {
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: installerPath), options: .alwaysMapped) else { return nil }
        if data.range(of: Data("Inno Setup Setup Data".utf8)) != nil { return "/DIR=\(folder)" }
        if data.range(of: Data("NullsoftInst".utf8)) != nil { return "/D=\(folder)" }
        return nil
    }

    private func installKey(_ id: String) -> String {
        config.context.dataDirectory + "/" + id
    }

    private func reserveInstall(_ id: String) -> Bool {
        Self.customInstallDispatchLock.withLock {
            let key = installKey(id)
            guard Self.inFlightCustomInstallDispatches[key] == nil else { return false }
            Self.inFlightCustomInstallDispatches[key] = .init()
            return true
        }
    }

    private func finishCustomInstall(_ id: String) {
        Self.customInstallDispatchLock.withLock {
            _ = Self.inFlightCustomInstallDispatches.removeValue(forKey: installKey(id))
        }
        eventHub.publish(type: "instances.changed", payload: ["target": id])
    }

    private func advanceInstall(_ id: String, to stage: String) -> Bool {
        Self.customInstallDispatchLock.withLock {
            let key = installKey(id)
            guard let current = Self.inFlightCustomInstallDispatches[key], current.phase != "cancelling" else { return false }
            Self.inFlightCustomInstallDispatches[key]?.phase = stage
            Self.inFlightCustomInstallDispatches[key]?.runtimeBytes = nil
            return true
        }
    }

    private struct CustomInstallDispatchWork {
        let instanceID: String
        let displayName: String
        let effectiveFolderExecutable: String?
        let retry: Bool
        var observeLauncher = false
    }

    private func enqueueInstall(_ work: CustomInstallDispatchWork) {
        let dispatch = DispatchWorkItem { [self] in
            defer { finishCustomInstall(work.instanceID) }
            runCustomInstallDispatchPhase(work)
        }
        Self.customInstallDispatchQueue.async(execute: dispatch)
    }

    private func installFailureURL(_ directory: URL) -> URL {
        directory.appendingPathComponent("install-dispatch-failure.json")
    }

    private func recordInstallFailure(_ id: String, category: String, message: String) {
        guard let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: id),
              let data = try? JSONSerialization.data(withJSONObject: [
                "category": category, "message": String(message.prefix(1200))
              ]) else { return }
        // When the drive is full, the inactive-plan fallback in /instances can
        // still report an interruption even if this diagnostic cannot be saved.
        do {
            try data.write(to: installFailureURL(directory), options: .atomic)
        } catch {
            fputs("EXEVERY_INSTALL_DISPATCH_DIAGNOSTIC_UNAVAILABLE\n", stderr)
        }
    }

    private func recordInstallFailure(_ id: String, response: ShellHTTPResponse) {
        let error = jsonObject(in: response.body)?["error"] as? [String: Any]
        recordInstallFailure(id, category: error?["code"] as? String ?? "installer_failed",
            message: lifecycleFailureMessage(from: response) ?? "Windows installation could not start.")
    }

    func populateCustomInstallStatus(_ item: inout [String: Any], directory: URL, id: String) {
        guard item["profile_slug"] as? String == "raw-onboarding" else { return }
        let progress = Self.customInstallDispatchLock.withLock { Self.inFlightCustomInstallDispatches[installKey(id)] }
        let installerDir = directory.appendingPathComponent("installers", isDirectory: true)
        item["saved_installer_path"] = ["primary-installer.exe", "primary-installer.msi"]
            .map { installerDir.appendingPathComponent($0) }
            .first { (try? $0.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true }?.path
        let mailbox = directory.appendingPathComponent(".metal-owned-control", isDirectory: true)
        let installerRunning = (item["onboarding_state"] as? String)?.hasPrefix("install_running") == true
        if installerRunning, FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("installer-finish-ready").path),
           !FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("result").path) {
            item["install_phase"] = FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("installer-finish-request").path)
                ? "finishing" : "ready_to_finish"
            return
        }
        if let progress {
            item["install_phase"] = progress.phase
            item["install_runtime_phases"] = progress.runtimePhases
            item["install_runtime_bytes"] = progress.runtimeBytes
            return
        }
        // Listing installations is read-only. Recovery requires an explicit
        // Finish and the core checks the generation, result and prefix.
        if installerRunning,
           FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("installer-finish-ready").path),
           FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("result").path),
           !FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("cancelled").path),
           !FileManager.default.fileExists(atPath: mailbox.appendingPathComponent("request").path) {
            item["install_phase"] = "ready_to_finish"
            return
        }
        let failure = (try? Data(contentsOf: installFailureURL(directory))).flatMap { jsonObject(in: $0) }
        let status = item["status"] as? String
        let onboarding = item["onboarding_state"] as? String
        if status == "installing", let failure, onboarding == nil || onboarding == "asset_ingested" || onboarding == "plan_ready",
           !FileManager.default.fileExists(atPath: directory.appendingPathComponent("action.lock").path) {
            item["status"] = failure["category"] as? String == "custom_install_cancelled" ? "cancelled" : "install_failed"
            item["last_error"] = failure
        } else if status == "install_failed", let failure {
            item["last_error"] = failure
        }
    }

    func handleCustomInstallControl(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body), let id = trimmedString("instance_id", in: object),
              let action = trimmedString("action", in: object),
              let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: id) else {
            return errorResponse(statusCode: 404, code: "custom_install_missing", message: "Windows installation not found.")
        }
        guard let data = try? Data(contentsOf: directory.appendingPathComponent("instance.json")),
              let record = jsonObject(in: data), record["profile_slug"] as? String == "raw-onboarding" else {
            return errorResponse(statusCode: 404, code: "custom_install_missing", message: "Windows installation not found.")
        }
        let planState = (try? Data(contentsOf: directory.appendingPathComponent("onboarding.json")))
            .flatMap { jsonObject(in: $0)?["state"] as? String }
        if action == "finish" {
            if planState == "waiting_for_registration" {
                return jsonResponse(statusCode: 200, object: ["ok": true])
            }
            guard planState?.hasPrefix("install_running") == true else {
                return errorResponse(statusCode: 409, code: "installer_finish_not_ready", message: "Finish the Windows installer first.")
            }
            return proxyExeveryCore(args: ["onboarding", "finish-install", id,
                "--data-dir", config.context.dataDirectory], responseFormat: .json)
        }
        if action == "cancel" {
            let stage = Self.customInstallDispatchLock.withLock {
                let key = installKey(id)
                let stage = Self.inFlightCustomInstallDispatches[key]?.phase
                if let stage, stage == "queued" || stage == "preparing" || stage.hasPrefix("runtime_") || stage.hasPrefix("dotnet_") {
                    Self.inFlightCustomInstallDispatches[key]?.phase = "cancelling"
                }
                return stage
            }
            if stage == "starting" {
                return handleContainerStopMetal(instanceID: id)
            }
            if stage == nil {
                if planState?.hasPrefix("install_running") == true,
                   FileManager.default.fileExists(atPath: directory.appendingPathComponent("action.lock").path) {
                    return handleContainerStopMetal(instanceID: id)
                }
                guard record["status"] as? String == "installing", planState == nil || planState == "asset_ingested" || planState == "plan_ready",
                      !FileManager.default.fileExists(atPath: directory.appendingPathComponent("action.lock").path) else {
                    return errorResponse(statusCode: 409, code: "custom_install_not_active", message: "This installation is no longer active.")
                }
                recordInstallFailure(id, category: "custom_install_cancelled", message: "Installation cancelled.")
            }
            return jsonResponse(statusCode: 200, object: ["ok": true])
        }
        guard action == "retry" else {
            return errorResponse(statusCode: 400, code: "custom_install_action_invalid", message: "Choose retry or cancel.")
        }
        if !isFreeGameLauncherInstance(id),
           let denied = featureRefusal(action: "custom-install", target: id) {
            return denied
        }
        // An install whose cleanup was unresolved may retry: the core starts
        // the installer only once the prefix is quiet, and fails again if not.
        guard let planState, ["plan_ready", "failed", "cancelled"].contains(planState), reserveInstall(id) else {
            return errorResponse(statusCode: 409, code: "custom_install_in_progress",
                message: "This installation is already running.")
        }
        enqueueInstall(.init(instanceID: id, displayName: record["display_name"] as? String ?? id,
            effectiveFolderExecutable: nil, retry: true))
        return jsonResponse(statusCode: 202, object: ["ok": true, "accepted": true, "instance_id": id])
    }

    private func runCustomInstallDispatchPhase(_ work: CustomInstallDispatchWork) {
        let instanceID = work.instanceID
        let displayName = work.displayName
        let effectiveFolderExecutable = work.effectiveFolderExecutable
        guard advanceInstall(instanceID, to: "preparing") else {
            recordInstallFailure(instanceID, category: "custom_install_cancelled", message: "Installation cancelled.")
            return
        }
        let started = ProcessInfo.processInfo.systemUptime
        let key = installKey(instanceID)
        let follow: @Sendable (String) -> Void = { line in
            guard let update = RuntimePreparationProgress(line: line) else { return }
            Self.customInstallDispatchLock.withLock {
                guard var progress = Self.inFlightCustomInstallDispatches[key], progress.phase != "cancelling" else { return }
                progress.phase = update.phase
                progress.runtimeBytes = update.bytes
                if !progress.runtimePhases.contains(update.phase) { progress.runtimePhases.append(update.phase) }
                Self.inFlightCustomInstallDispatches[key] = progress
            }
        }
        let prepError = ensureHostMetalRuntimePreparedIfNeeded(
            action: "custom-install", target: instanceID, progress: follow)
        // The app starts from it, when it has been downloaded.
        if prepError == nil { prepareDotnetBase(downloadedOnly: true, progress: follow) }
        let preparationMS = Int((ProcessInfo.processInfo.systemUptime - started) * 1000)
        fputs("EXEVERY_INSTALL_TIMING stage=runtime status=\(prepError?.statusCode ?? 200) elapsed_ms=\(preparationMS)\n", stderr)
        guard advanceInstall(instanceID, to: prepError == nil ? "starting" : "preparing") else {
            recordInstallFailure(instanceID, category: "custom_install_cancelled", message: "Installation cancelled.")
            return
        }
        if let prepError {
            recordInstallFailure(instanceID, response: prepError)
            return
        }

        var args = ["onboarding", "dispatch-install", instanceID, "--data-dir", config.context.dataDirectory, "--ndjson"]
        if work.retry { args.append("--retry") }
        if effectiveFolderExecutable == nil {
            _ = handleLaunchCandidates(instanceID:instanceID, library:true, captureBaseline:true)
        }
        let observer: DispatchSourceTimer?
        if work.observeLauncher, let directory = ShellInstanceID.directoryURL(dataDirectory:config.context.dataDirectory,instanceID:instanceID) {
            observer = installInventory.observe(instanceID, prefix:Self.hostMetalPrefixPath(instanceURL:directory))
        } else { observer = nil }
        defer { observer?.cancel() }
        let installerStarted = ProcessInfo.processInfo.systemUptime
        let dispatchResponse = proxyExeveryCore(args: args, responseFormat: .lifecycleAction(action: "custom-install", target: instanceID))
        let installerMS = Int((ProcessInfo.processInfo.systemUptime - installerStarted) * 1000)
        fputs("EXEVERY_INSTALL_TIMING stage=installer status=\(dispatchResponse.statusCode) elapsed_ms=\(installerMS)\n", stderr)
        if dispatchResponse.statusCode != 200 {
            recordInstallFailure(instanceID, response: dispatchResponse)
        } else if let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) {
            try? FileManager.default.removeItem(at: installFailureURL(directory))
        }
        if dispatchResponse.statusCode == 200,
           let effectiveFolderExecutable {
            let guestTargetPath = Self.folderAppPath(instanceID: instanceID, relative: effectiveFolderExecutable)
            _ = try? executor.run(args: [
                "onboarding", "register", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--registration-id", "main",
                "--label", displayName,
                "--path", guestTargetPath,
                "--source", "user-selected",
                "--confidence", "user-confirmed",
                "--primary-registration-id", "main",
                "--json"
            ])
            _ = try? executor.run(args: [
                "onboarding", "record-verification", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--verdict", "passed",
                "--summary", "Portable folder executable auto-registered.",
                "--json"
            ])
        }
    }

    func handleCustomRegisterLaunchTarget(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let rawTargetPath = trimmedString("target_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: target_path.")
        }
        var targetPath = normalizeCustomLaunchTargetPath(instanceID: instanceID, targetPath: rawTargetPath)
        if URL(fileURLWithPath: targetPath).pathExtension.lowercased() == "lnk" {
            guard let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
                return invalidInstanceIDResponse()
            }
            let driveC = URL(fileURLWithPath: Self.hostMetalPrefixPath(instanceURL: directory)).appendingPathComponent("drive_c")
            let host = rawTargetPath.hasPrefix("/") ? rawTargetPath : Self.hostPath(forWindowsPath: targetPath, driveC: driveC)
            guard let host, let executable = Self.shortcutTargetPath(of: URL(fileURLWithPath: host)),
                  executable.lowercased().hasSuffix(".exe") else {
                return errorResponse(statusCode: 422, code: "invalid_launch_target", message: "This shortcut does not point to a Windows executable.")
            }
            targetPath = executable.replacingOccurrences(of: "\\", with: "/")
        }
        let label = trimmedString("label", in: object) ?? instanceID
        guard let launchArgs = programArguments("arguments", in: object) else {
            return errorResponse(statusCode: 400, code: "invalid_arguments", message: "Enter valid arguments for the Windows program.")
        }

        eventHub.publish(type: "action.started", payload: [
            "action": "custom-register",
            "target": instanceID
        ])

        var registerArgs = [
            "onboarding", "register", instanceID,
            "--data-dir", config.context.dataDirectory,
            "--registration-id", "main",
            "--label", label,
            "--path", targetPath,
            "--source", "user-selected",
            "--confidence", "user-confirmed",
            "--primary-registration-id", "main",
            "--json"
        ]
        registerArgs += launchArgs.map { "--arg=\($0)" }
        if let error = runSetupStep(args: registerArgs, action: "custom-register", target: instanceID) {
            return error
        }

        let verifyArgs = [
            "onboarding", "record-verification", instanceID,
            "--data-dir", config.context.dataDirectory,
            "--verdict", "passed",
            "--summary", "User confirmed the launch target after manual custom installation.",
            "--json"
        ]
        if let error = runSetupStep(args: verifyArgs, action: "custom-register", target: instanceID) {
            return error
        }

        publishLifecycleFinished((action: "custom-register", target: instanceID), ok: true, message: "launch target registered")
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "mode": "shell-http",
            "registration_id": "main",
            "message": "custom launch target registered for \(instanceID)"
        ])
    }

    /// Rewrites a host path inside the prefix's `drive_c` to its `C:/...` form.
    /// Anything else passes unchanged, including the
    /// `folderAppPath` of an app added as a folder: it lies outside the prefix and has no `C:/...` form.
    func normalizeCustomLaunchTargetPath(instanceID: String, targetPath: String) -> String {
        guard targetPath.hasPrefix("/") else {
            return targetPath
        }

        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return targetPath
        }
        let driveC = URL(fileURLWithPath: Self.hostMetalPrefixPath(instanceURL: instanceURL), isDirectory: true)
            .appendingPathComponent("drive_c", isDirectory: true).standardizedFileURL.path
        let normalizedTarget = URL(fileURLWithPath: targetPath).standardizedFileURL.path

        if normalizedTarget == driveC {
            return "C:/"
        }
        guard normalizedTarget.hasPrefix("\(driveC)/") else {
            return targetPath
        }
        let relative = normalizedTarget.dropFirst(driveC.count + 1)
        return "C:/\(relative)"
    }

    func handleFileDialog(kind: ShellFileDialogKind, body: Data?) -> ShellHTTPResponse {
        guard let fileDialogProvider else {
            return errorResponse(
                statusCode: 503,
                code: "file_dialog_unavailable",
                message: "Native file dialog is not available in this shell."
            )
        }
        let result: ShellFileDialogResult
        if kind == .file, let object = jsonObject(in: body), object["instance_id"] != nil {
            guard let id = trimmedString("instance_id", in: object),
                  let instance = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: id)
            else { return invalidInstanceIDResponse() }
            func destination() -> (createdAt: String, driveC: String)? {
                guard let data = try? Data(contentsOf: instance.appendingPathComponent("instance.json")),
                      let record = jsonObject(in: data),
                      let stamp = record["created_at"] as? String else { return nil }
                let prefix = Self.hostMetalPrefixPath(instanceURL: instance, instance: record)
                return (stamp, URL(fileURLWithPath: prefix).appendingPathComponent("drive_c").path)
            }
            guard let start = destination() else { return changedLifecycleTarget() }
            let picked = fileDialogProvider.selectRegistrationPath(startingIn: start.driveC)
            guard let current = destination(), current == start else { return changedLifecycleTarget() }
            let path = picked.path.map { normalizeCustomLaunchTargetPath(instanceID: id, targetPath: $0) }
            result = ShellFileDialogResult(path: path, cancelled: picked.cancelled)
        } else {
            result = fileDialogProvider.selectPath(kind: kind)
        }
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "cancelled": result.cancelled,
            "path": result.path ?? ""
        ])
    }

    func runSetupStep(
        args: [String], action: String, target: String, privateDiagnostics: Bool = false,
        stderrLine: (@Sendable (String) -> Void)? = nil
    ) -> ShellHTTPResponse? {
        do {
            if let stderrLine {
                _ = try executor.run(args: args, stderrLine: stderrLine)
            } else {
                _ = try executor.run(args: args)
            }
            return nil
        } catch ExeveryCoreExecutorError.processFailed(let exitCode, let stderr) {
            if action == Self.installRuntimeAction, stderr.contains("the server answered 404") {
                let message = "This Windows runtime version is unavailable on the download server."
                publishLifecycleFinished((action: action, target: target), ok: false, message: message)
                return errorResponse(statusCode: 404, code: "runtime_download_not_found", message: message)
            }
            if let rawDiskMessage = Self.extractInsufficientDiskSpaceMessage(from: stderr) {
                let diskMessage = privateDiagnostics ? "Not enough free disk space for private installation." : rawDiskMessage
                publishLifecycleFinished((action: action, target: target), ok: false, message: diskMessage)
                return errorResponse(
                    statusCode: 507,
                    code: "insufficient_disk_space",
                    message: diskMessage,
                    details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": privateDiagnostics ? "" : compactExcerpt(stderr)])
                )
            }
            if let failure = featureFailure(stderr: stderr, step: .setup) {
                let message = privateDiagnostics ? failure.privateMessage : failure.message
                publishLifecycleFinished((action: action, target: target), ok: false, message: message)
                return errorResponse(
                    statusCode: failure.statusCode,
                    code: failure.code,
                    message: message,
                    details: compactDetails(failure.details.merging(
                        ["exit_code": Int(exitCode), "stderr_excerpt": privateDiagnostics ? "" : compactExcerpt(stderr)]) { $1 })
                )
            }
            // A file core refused is a problem with that file, not with the
            // bridge, so it is not reported as a 502.
            if let (code, message) = Self.classifyUserAssetRejection(from: stderr, privateContract: privateDiagnostics) {
                publishLifecycleFinished((action: action, target: target), ok: false, message: message)
                return errorResponse(
                    statusCode: 422,
                    code: code,
                    message: message,
                    details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": privateDiagnostics ? "" : compactExcerpt(stderr)])
                )
            }
            publishLifecycleFinished((action: action, target: target), ok: false, message: "exevery-core setup step exited with status \(exitCode).")
            return errorResponse(
                statusCode: 502,
                code: "exevery_core_failed",
                message: "exevery-core exited with a nonzero status.",
                details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": privateDiagnostics ? "" : compactExcerpt(stderr)])
            )
        } catch {
            publishLifecycleFinished((action: action, target: target), ok: false, message: "Failed to launch exevery-core setup step.")
            return errorResponse(
                statusCode: 502,
                code: "exevery_core_launch_failed",
                message: "Failed to launch exevery-core.",
                details: compactDetails(["error": privateDiagnostics ? "" : String(describing: error)])
            )
        }
    }
}
