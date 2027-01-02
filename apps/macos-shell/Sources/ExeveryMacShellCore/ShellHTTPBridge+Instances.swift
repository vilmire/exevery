import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    static func persistentPECacheFileURL(dataDirectory: String) -> URL {
        URL(fileURLWithPath: dataDirectory, isDirectory: true)
            .appendingPathComponent("cache", isDirectory: true)
            .appendingPathComponent("pe-metadata-cache-v2.json", isDirectory: false)
    }

    static func loadPersistentPECacheIfNeeded(dataDirectory: String, pictures: PictureCache) {
        peIconCacheLock.lock()
        if loadedPersistentPECacheDirs.contains(dataDirectory) {
            peIconCacheLock.unlock()
            return
        }
        loadedPersistentPECacheDirs.insert(dataDirectory)
        peIconCacheLock.unlock()

        let cacheURL = persistentPECacheFileURL(dataDirectory: dataDirectory)
        guard let data = try? Data(contentsOf: cacheURL),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else {
            return
        }
        // The icons themselves are in the picture cache; one it does not have is read again.
        let sources = (root["sources"] as? [String: String]) ?? [:]
        let icons = ((root["icons"] as? [String: String]) ?? [:]).compactMapValues { pictures.dataURL($0) }
        let metadata = (root["metadata"] as? [String: [String: Any]]) ?? [:]
        peIconCacheLock.lock()
        for (k, v) in icons where peIconCache[k] == nil {
            guard let source = sources[k] else { continue }
            peIconCache[k] = v
            peIconSources[k] = source
        }
        for (k, v) in metadata where peMetadataCache[k] == nil {
            peMetadataCache[k] = v
        }
        peIconCacheLock.unlock()
    }

    static func savePersistentPECache(dataDirectory: String, pictures: PictureCache) {
        peIconCacheLock.lock()
        let iconsSnapshot = peIconCache.filter { !$0.value.isEmpty }
        let sourcesSnapshot = peIconSources
        let metadataSnapshot = peMetadataCache
        peIconCacheLock.unlock()

        let cacheURL = persistentPECacheFileURL(dataDirectory: dataDirectory)
        try? FileManager.default.createDirectory(
            at: cacheURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        let payload: [String: Any] = [
            "icons": iconsSnapshot.compactMapValues { pictures.name(ofDataURL: $0) },
            "sources": sourcesSnapshot.filter { iconsSnapshot[$0.key] != nil },
            "metadata": metadataSnapshot
        ]
        if let data = try? JSONSerialization.data(withJSONObject: payload, options: []) {
            try? data.write(to: cacheURL, options: .atomic)
            // The cache file of an older version, which held every icon.
            try? FileManager.default.removeItem(at: cacheURL.deletingLastPathComponent().appendingPathComponent("pe-metadata-cache-v1.json"))
        }
    }

    public func enqueueAndPublishOpenFiles(_ paths: [String]) {
        let normalized = paths
            .map { ($0 as NSString).standardizingPath.precomposedStringWithCanonicalMapping }
            .filter { !$0.isEmpty }
        guard !normalized.isEmpty else { return }
        pendingOpenFilesLock.lock()
        for p in normalized where !pendingOpenFiles.contains(p) {
            pendingOpenFiles.append(p)
        }
        pendingOpenFilesLock.unlock()
        for p in normalized where !Self.isRecipeFile(p) {
            eventHub.publish(type: "shell.open-file", payload: ["path": p])
        }
    }

    func handlePendingOpenFiles() -> ShellHTTPResponse {
        pendingOpenFilesLock.lock()
        // Bound the text returned in one poll, even for a large Finder selection.
        let drained = Array(pendingOpenFiles.prefix(8))
        pendingOpenFiles.removeFirst(drained.count)
        let notices = pendingLauncherLinkNotices
        pendingLauncherLinkNotices.removeAll()
        pendingOpenFilesLock.unlock()
        var applications: [String: String] = [:]
        let recipes: [Any] = drained.filter(Self.isRecipeFile).enumerated().map { index, path in
            guard let text = Self.recipeText(at: path) else { return NSNull() }
            for feature in features {
                if let id = feature.recipeApplication(at: path, text: text) {
                    applications[String(index)] = id
                    break
                }
            }
            return text
        }
        // Launcher-link outcomes ride this poll: the page already makes it,
        // authenticated, every 1.5 s.
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "files": drained.filter { !Self.isRecipeFile($0) },
            "recipe_files": recipes,
            "recipe_applications": applications,
            "launcher_link_notices": notices
        ])
    }

    func readInstancesDirectlyFromDataDir() -> [[String: Any]] {
        let fm = FileManager.default
        let instancesRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        guard let entries = try? fm.contentsOfDirectory(
            at: instancesRoot,
            includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles]
        ) else {
            return []
        }
        var results: [[String: Any]] = []
        for dirURL in entries {
            let dirName = dirURL.lastPathComponent
            if dirName.hasPrefix("quick-run.") {
                continue
            }
            let recordURL = dirURL.appendingPathComponent("instance.json")
            guard let data = try? Data(contentsOf: recordURL),
                  var obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
                continue
            }
            if obj["instance_id"] == nil {
                obj["instance_id"] = dirName
            }
            if obj["env_id"] == nil {
                obj["env_id"] = "default"
            }
            results.append(obj)
        }
        results.sort { a, b in
            let idA = (a["instance_id"] as? String) ?? ""
            let idB = (b["instance_id"] as? String) ?? ""
            return idA < idB
        }
        return results
    }

    /// Whether the runtime was built with low-latency full screen, as core's
    /// `low_latency::supported` finds it.
    public static func runtimeHasLowLatencyFullscreen(atPath runtime: String?) -> Bool {
        guard let runtime, !runtime.isEmpty else { return false }
        let url = URL(fileURLWithPath: runtime).appendingPathComponent("wine/EXEVERY_BUILD.json")
        guard let data = try? Data(contentsOf: url) else { return false }
        return data.range(of: Data("\"wine-winemac-canvas-low-latency-arm64.patch\"".utf8)) != nil
    }

    /// Adds what `exevery-core app list` says of low-latency full screen
    /// (`low_latency::shown_config`); the list read here has only the stored
    /// settings.
    public static func withLowLatencyFullscreen(_ instance: [String: Any], supported: Bool) -> [String: Any] {
        guard supported else { return instance }
        var instance = instance
        var cfg = (instance["container_config"] as? [String: Any]) ?? [:]
        cfg["low_latency_fullscreen_effective"] = (cfg["low_latency_fullscreen"] as? Bool) ?? true
        instance["container_config"] = cfg
        return instance
    }

    func handleListInstances(namingIcons: Bool = false, currentSettings: Bool = false) -> ShellHTTPResponse {
        let requestStartNs = DispatchTime.now().uptimeNanoseconds
        let syncPEBudgetNs: UInt64 = (executor is ExeveryCoreProcessExecutor) ? 0 : 15_000_000
        let dataDir = config.context.dataDirectory
        Self.loadPersistentPECacheIfNeeded(dataDirectory: dataDir, pictures: pictures)

        var object: [String: Any]
        let instances: [[String: Any]]
        let responseHeaders: [String: String]
        // The library polls the stored records. An editor needs the core's
        // merged view, including changes made inside a running program.
        if !currentSettings && executor is ExeveryCoreProcessExecutor {
            let lowLatency = Self.runtimeHasLowLatencyFullscreen(atPath: resolveEffectiveMetalRuntimeDirectory())
            instances = readInstancesDirectlyFromDataDir().map {
                Self.withLowLatencyFullscreen($0, supported: lowLatency)
            }
            object = ["instances": instances]
            responseHeaders = ["content-type": "application/json"]
        } else {
            let response = proxyExeveryCore(
                args: ["app", "list", "--data-dir", dataDir, "--json"],
                responseFormat: .json
            )
            guard response.statusCode == 200,
                  let parsedObj = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any],
                  let parsedInstances = parsedObj["instances"] as? [[String: Any]]
            else {
                return response
            }
            object = parsedObj
            instances = parsedInstances
            responseHeaders = response.headers
        }
        let instancesRoot = URL(fileURLWithPath: dataDir, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        let effectiveMetalRtDir = self.resolveEffectiveMetalRuntimeDirectory()
        let isMetalRuntimeReady = ShellRuntimePaths.isHostMetalRuntimeReady(atPath: effectiveMetalRtDir)
        Self.retryMissingRegistrationIcons(
            volumes: ((try? FileManager.default.contentsOfDirectory(atPath: "/Volumes")) ?? []).sorted())
        var uncachedExePathsToWarm: Set<String> = []
        var peCacheDirty = false

        func resolveIconBounded(_ exePath: String) -> String? {
            if let cached = Self.cachedPEIcon(exePath) {
                return cached.isEmpty ? nil : cached
            }
            if DispatchTime.now().uptimeNanoseconds &- requestStartNs < syncPEBudgetNs {
                peCacheDirty = true
                return Self.extractPEIconDataURL(fromExecutableAt: exePath)
            }
            uncachedExePathsToWarm.insert(exePath)
            return nil
        }

        func resolvePEMetaBounded(_ exePath: String) -> [String: Any]? {
            Self.peIconCacheLock.lock()
            if let cached = Self.peMetadataCache[exePath] {
                Self.peIconCacheLock.unlock()
                return cached
            }
            Self.peIconCacheLock.unlock()
            if DispatchTime.now().uptimeNanoseconds &- requestStartNs < syncPEBudgetNs {
                peCacheDirty = true
                return Self.inspectPEExecutableMetadata(atPath: exePath)
            }
            uncachedExePathsToWarm.insert(exePath)
            return nil
        }

        // Leave out quick-run instances (`quick-run.*`), which are not in the
        // library, and add executable, source folder, locale and icon to the rest.
        object["instances"] = instances.compactMap { rawItem -> [String: Any]? in
            var item = rawItem
            guard let id = (item["instance_id"] as? String) ?? (item["id"] as? String) else {
                return item
            }
            if id.hasPrefix("quick-run.") {
                return nil
            }
            let instanceURL = instancesRoot.appendingPathComponent(id, isDirectory: true)
            if let backgrounds = try? Data(contentsOf: ShellBackgrounds.list(in: instanceURL)) {
                item["background_revision"] = SHA256.hash(data: backgrounds).map { String(format: "%02x", $0) }.joined()
            }
            if let revision = ShellTileEdit.artworkRevision(instanceURL) {
                item["background_revision"] = (item["background_revision"] as? String ?? "") + "." + revision
            }
            let launcherRecipe = instanceURL.appendingPathComponent("launcher-recipe.json")
            if let revision = PictureCache.state(ofFileAt: launcherRecipe.path) {
                item["background_revision"] = (item["background_revision"] as? String ?? "") + "." + revision
            }
            let appearance = ShellAppAppearance.load(from: instanceURL)
            item["app_name_override"] = appearance.app.name
            item["environment_name"] = appearance.environmentName
            let recipeURL = instanceURL.appendingPathComponent("compatibility-recipe.json")
            let hasRecipe = FileManager.default.fileExists(atPath: recipeURL.path)
            item["has_compatibility_recipe"] = hasRecipe
            item["hasCompatibilityRecipe"] = hasRecipe
            let recipeObj = (try? Data(contentsOf: recipeURL)).flatMap {
                try? JSONSerialization.jsonObject(with: $0) as? [String: Any]
            }
            if let relExe = folderPrimaryAssetEntrypoint(instanceURL: instanceURL, allowDirectoryScan: false) {
                item["relative_executable_path"] = relExe
            }
            if !Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL),
               let rawSrc = try? String(contentsOf: instanceURL.appendingPathComponent("source-folder.txt"), encoding: .utf8) {
                let trimmedSrc = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmedSrc.isEmpty {
                    item["source_folder"] = trimmedSrc
                }
            }
            if let rawLoc = try? String(contentsOf: instanceURL.appendingPathComponent("locale.txt"), encoding: .utf8) {
                let trimmedLoc = rawLoc.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmedLoc.isEmpty {
                    item["locale"] = trimmedLoc
                }
            }
            if let onbData = try? Data(contentsOf: instanceURL.appendingPathComponent("onboarding.json")),
               let onbObj = try? JSONSerialization.jsonObject(with: onbData) as? [String: Any],
               let onboardingState = onbObj["state"] as? String,
               !onboardingState.isEmpty {
                item["onboarding_state"] = onboardingState
            }
            if let recipeLocale = (recipeObj?["locale"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
               !recipeLocale.isEmpty {
                item["locale"] = recipeLocale
            }
            if let rawFont = try? String(contentsOf: instanceURL.appendingPathComponent("font-override.txt"), encoding: .utf8) {
                let trimmedFont = rawFont.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmedFont.isEmpty {
                    item["font_override"] = trimmedFont
                }
            }
            let hostExePath = resolveHostExecutablePath(instanceURL: instanceURL, allowDirectoryScan: false)
            if let hostExePath {
                if let iconDataURL = resolveIconBounded(hostExePath) {
                    item["icon_data_url"] = iconDataURL
                }
                if let peMeta = resolvePEMetaBounded(hostExePath) {
                    if let arch = peMeta["architecture"] as? String {
                        item["pe_architecture"] = arch
                    }
                    if let dlls = peMeta["imported_graphics_dlls"] as? [String] {
                        item["imported_graphics_dlls"] = dlls
                    }
                }
            }
            let instObj: [String: Any]?
            if currentSettings || executor is ExeveryCoreProcessExecutor {
                instObj = item
            } else {
                instObj = (try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json"))).flatMap {
                    try? JSONSerialization.jsonObject(with: $0) as? [String: Any]
                }
            }
            if let instObj {
                if let instStatus = instObj["status"] as? String, !instStatus.isEmpty {
                    let currentItemStatus = (item["status"] as? String) ?? ""
                    if ["onboarding_pending", "install_failed", "not_installed", ""].contains(currentItemStatus) {
                        item["status"] = instStatus
                    }
                }
                if let cfg = instObj["container_config"] as? [String: Any] {
                    let normalizedCfg = Self.normalizeContainerConfigForWebUI(
                        cfg, display: gameDisplay(prefix: Self.hostMetalPrefixPath(instanceURL: instanceURL, instance: instObj)))
                    item["container_config"] = normalizedCfg
                    if let backend = normalizedCfg["engine_backend"] as? String, !backend.isEmpty {
                        item["engine_backend"] = backend
                    }
                }
                if item["engine_backend"] == nil,
                   let runtimeLock = instObj["runtime_lock"] as? [String: Any],
                   let vmImage = runtimeLock["vm_image"] as? String,
                   vmImage.contains("host-metal") {
                    item["engine_backend"] = "host-metal-v1"
                }
                if item["engine_backend"] == nil,
                   let slug = (instObj["profile_slug"] as? String) ?? (item["profile_slug"] as? String),
                   Self.hostMetalStoreSlugs.contains(slug) {
                    item["engine_backend"] = "host-metal-v1"
                    if item["container_config"] == nil {
                        item["container_config"] = Self.normalizeContainerConfigForWebUI([
                            "engine_backend": "host-metal-v1",
                            "graphics_backend": "dxmt",
                            "store_preset": slug
                        ])
                    }
                }
                if let prefixOverride = instObj["prefix_path_override"] as? String, !prefixOverride.isEmpty {
                    item["prefix_path_override"] = prefixOverride
                }
                if let created = instObj["created_at"] as? String { item["created_at"] = created }
                if let shareOverride = instObj["share_dir_override"] as? String, !shareOverride.isEmpty {
                    item["share_dir_override"] = shareOverride
                }
            }
            populateCustomInstallStatus(&item, directory: instanceURL, id: id)
            // Present only for a recipe that asks to read other drives.
            if let data = try? Data(contentsOf: instanceURL.appendingPathComponent("library-scan.json")),
               let allowed = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["drives"] as? Bool {
                item["drive_access"] = allowed
            }
            let effectivePrefixPath = Self.hostMetalPrefixPath(instanceURL: instanceURL, instance: item)
            let dosdevices = URL(fileURLWithPath: effectivePrefixPath).appendingPathComponent("dosdevices")
            var windowsDrivePaths: [String: String] = [:]
            for link in (try? FileManager.default.contentsOfDirectory(at: dosdevices, includingPropertiesForKeys: nil)) ?? [] {
                let name = link.lastPathComponent.uppercased()
                guard name.utf8.count == 2, name.hasSuffix(":"),
                      let letter = name.utf8.first, (65...90).contains(letter),
                      let target = try? FileManager.default.destinationOfSymbolicLink(atPath: link.path) else { continue }
                let resolved = target.hasPrefix("/") ? target : dosdevices.appendingPathComponent(target).standardizedFileURL.path
                windowsDrivePaths[name] = resolved
            }
            if !windowsDrivePaths.isEmpty { item["windows_drive_paths"] = windowsDrivePaths }
            var loadedRegs: [[String: Any]] = []
            var loadedPrimaryRegID: String?
            if let regData = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")),
               let regObj = try? JSONSerialization.jsonObject(with: regData) as? [String: Any],
               let regs = regObj["registrations"] as? [[String: Any]] {
                if let primaryId = regObj["primary_registration_id"] as? String {
                    loadedPrimaryRegID = primaryId
                    item["primary_registration_id"] = primaryId
                }
                loadedRegs = regs.map { rawReg in
                    var reg = rawReg
                    if let regID = reg["id"] as? String, let program = appearance.programs[regID] {
                        if let name = program.name { reg["label"] = name }
                        if let icon = program.iconDataURL { reg["icon_data_url"] = icon }
                    }
                    if reg["icon_data_url"] == nil,
                       let targetPath = (reg["path"] as? String) ?? (reg["target_path"] as? String),
                       let regIcon = self.cachedRegistrationIcon(
                           instanceID: id,
                           targetPath: targetPath,
                           storeIcon: Self.scanArtwork(reg)?["icon"] ?? ((reg["source"] as? String) == "auto_discovered" ? reg["icon_path"] as? String : nil),
                           installDir: (reg["launch_override"] as? [String: Any])?["install_dir"] as? String,
                           instanceURL: instanceURL,
                           prefixPath: effectivePrefixPath
                       ) {
                        reg["icon_data_url"] = regIcon
                    }
                    return reg
                }
                item["registrations"] = loadedRegs
                // A launcher can replace a game without changing the number of entries.
                item["registrations_revision"] = SHA256.hash(data: regData).map { String(format: "%02x", $0) }.joined()
            }
            let primary = loadedPrimaryRegID.flatMap { id in loadedRegs.first { ($0["id"] as? String) == id } }
            let config = item["container_config"] as? [String: Any]
            if config?["store_preset"] is String || (config?["game_launcher"] as? Bool == true && !loadedRegs.isEmpty) {
                scheduleStoreRegistrationSync(instanceID: id, prefixPath: effectivePrefixPath, instanceURL: instanceURL)
            }
            if let icon = appearance.app.iconDataURL ?? (primary?["icon_data_url"] as? String) {
                item["icon_data_url"] = icon
            }
            if item["icon_data_url"] == nil,
               let hostExePath,
               let iconDataURL = resolveIconBounded(hostExePath) {
                item["icon_data_url"] = iconDataURL
            }
            if (item["engine_backend"] as? String) == "host-metal-v1" {
                item["runtime_ready"] = isMetalRuntimeReady
                let inspection = Self.inspectHostMetalPrefix(
                    prefixPath: effectivePrefixPath,
                    registrations: loadedRegs,
                    primaryRegistrationID: loadedPrimaryRegID
                )
                // An install drives Wine in this same prefix, so the inspection
                // sees it as running; the app itself is not.
                let recordedStatus = item["status"] as? String
                let onboardingState = item["onboarding_state"] as? String ?? ""
                let installInProgress = recordedStatus == "installing"
                    || onboardingState.hasPrefix("install_running")
                // The server stops briefly while the runner commits the registry changes.
                let running = inspection.running && inspection.live
                if !installInProgress && running, let pending = Self.pendingLaunchPhase(prefixPath: effectivePrefixPath) {
                    item["launch_phase"] = pending.phase
                    if pending.startedAt > 0 { item["launch_started_at_ms"] = Int(pending.startedAt * 1000) }
                } else if (installInProgress || !running) && Self.updatingEnvironment(prefixPath: effectivePrefixPath) {
                    item["launch_phase"] = "updating_environment"
                }
                if installInProgress {
                    item["status"] = "installing"
                    item.removeValue(forKey: "active_session_id")
                    item.removeValue(forKey: "active_registration_id")
                    item.removeValue(forKey: "active_registration_label")
                } else if running {
                    item["status"] = "running"
                    item["active_session_id"] = "host-metal:\(id)"
                    item["active_session_revision"] = Self.sessionRevision(instanceURL)
                    if let activeRegID = inspection.activeRegistrationID {
                        item["active_registration_id"] = activeRegID
                    }
                    if let activeRegLabel = inspection.activeRegistrationLabel {
                        item["active_registration_label"] = activeRegLabel
                    }
                } else {
                    if item["launch_phase"] == nil { Self.clearPendingLaunch(prefixPath: effectivePrefixPath) }
                    if let curStatus = item["status"] as? String,
                       curStatus == "running" || curStatus == "launch_failed" {
                        item["status"] = "installed"
                    }
                    item.removeValue(forKey: "active_session_id")
                    item.removeValue(forKey: "active_registration_id")
                    item.removeValue(forKey: "active_registration_label")
                }
            }
            return item
        }
        if !uncachedExePathsToWarm.isEmpty {
            let pathsSnapshot = Array(uncachedExePathsToWarm).sorted()
            let hub = self.eventHub
            let pictures = self.pictures
            Self.peIconCacheLock.lock()
            let alreadyWarming = Self.inFlightPEWarmupDirs.contains(dataDir)
            if !alreadyWarming {
                Self.inFlightPEWarmupDirs.insert(dataDir)
            }
            Self.peIconCacheLock.unlock()
            if !alreadyWarming {
                DispatchQueue.global(qos: .utility).async {
                    for exePath in pathsSnapshot {
                        _ = Self.extractPEIconDataURL(fromExecutableAt: exePath)
                        _ = Self.inspectPEExecutableMetadata(atPath: exePath)
                    }
                    Self.savePersistentPECache(dataDirectory: dataDir, pictures: pictures)
                    Self.peIconCacheLock.lock()
                    Self.inFlightPEWarmupDirs.remove(dataDir)
                    Self.peIconCacheLock.unlock()
                    hub.publish(type: "instances.changed", payload: [
                        "reason": "pe-icon-warmup"
                    ])
                }
            }
        } else if peCacheDirty {
            DispatchQueue.global(qos: .utility).async { [pictures] in
                Self.savePersistentPECache(dataDirectory: dataDir, pictures: pictures)
            }
        }
        if namingIcons { object["instances"] = (object["instances"] as? [[String: Any]])?.map(self.namingIcons) }
        guard let body = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]) else {
            return ShellHTTPResponse(statusCode: 500, headers: responseHeaders, body: Data("{\"error\":\"serialization_failed\"}".utf8))
        }
        return ShellHTTPResponse(statusCode: 200, headers: responseHeaders, body: body)
    }

    func cachedRegistrationIcon(
        instanceID: String,
        targetPath: String,
        storeIcon: String? = nil,
        installDir: String? = nil,
        instanceURL: URL,
        prefixPath: String
    ) -> String? {
        let artworkFile: URL? = storeIcon.flatMap { guest in
            guard case .file(let file) = Self.scanCandidate(guest, prefix: URL(fileURLWithPath: prefixPath), instance: instanceURL)
            else { return nil }
            return file
        }
        // `settled` is false while the game's own files have not been found.
        let lookup = { @Sendable [self] () -> (icon: String, settled: Bool) in
            if let artworkFile {
                let icon = artworkFile.pathExtension.lowercased() == "exe"
                    ? Self.extractPEIconDataURL(fromExecutableAt: artworkFile.path)
                    : Self.localGameIcon(artworkFile)
                if let icon { return (icon, true) }
            }
            if let installDir {
                // A game can advertise the launcher's exe as DisplayIcon and
                // ship its own standalone icon next to the version file.
                if let dir = resolveWindowsOrGuestPathToHostPath(rawPath: installDir, instanceURL: instanceURL, prefixPath: prefixPath),
                   let contents = try? FileManager.default.contentsOfDirectory(at: URL(fileURLWithPath: dir), includingPropertiesForKeys: nil, options: .skipsHiddenFiles) {
                    let icons = contents.filter { $0.pathExtension.lowercased() == "ico" }
                    if icons.count == 1, let icon = Self.localGameIcon(icons[0]) { return (icon, true) }
                }
            }
            // A game launched through its store's client (Battle.net
            // `--exec=launch <code>`) targets the client's .exe; its own icon
            // is on the game's executable in the install folder.
            var foundGame = false
            if let installDir,
               let hostDir = resolveWindowsOrGuestPathToHostPath(
                   rawPath: installDir,
                   instanceURL: instanceURL,
                   prefixPath: prefixPath
               ) {
                // A target inside the install folder is the game itself.
                let folder = installDir.replacingOccurrences(of: "\\", with: "/").lowercased() + "/"
                if targetPath.replacingOccurrences(of: "\\", with: "/").lowercased().hasPrefix(folder),
                   let exe = resolveWindowsOrGuestPathToHostPath(rawPath: targetPath, instanceURL: instanceURL, prefixPath: prefixPath),
                   let icon = Self.extractPEIconDataURL(fromExecutableAt: exe) {
                    return (icon, true)
                }
                var icon: String?
                _ = ShellGameExecutableLocator.mainExecutable(inInstallDirectory: hostDir) { exe in
                    foundGame = true
                    icon = Self.extractPEIconDataURL(fromExecutableAt: exe)
                    return icon != nil
                }
                if let icon { return (icon, true) }
            }
            guard let exePath = resolveWindowsOrGuestPathToHostPath(
                rawPath: targetPath,
                instanceURL: instanceURL,
                prefixPath: prefixPath
            ) else { return ("", false) }
            let icon = Self.extractPEIconDataURL(fromExecutableAt: exePath) ?? ""
            return (icon, !icon.isEmpty && (installDir == nil || foundGame))
        }
        guard executor is ExeveryCoreProcessExecutor else {
            let icon = lookup().icon
            return icon.isEmpty ? nil : icon
        }
        let iconStamp = artworkFile.flatMap { PictureCache.state(ofFileAt: $0.path) }
        let key = [instanceID, targetPath, installDir ?? "", storeIcon ?? "", artworkFile?.path ?? "", iconStamp ?? ""]
            .joined(separator: "\u{0}")
        Self.hostMetalSyncLock.lock()
        defer { Self.hostMetalSyncLock.unlock() }
        let cached = Self.registrationIconCache[key]
        let known = cached.flatMap { $0.isEmpty ? nil : $0 }
        let retry = Self.registrationIconRetries[key]
        if cached != nil, retry.map({ $0.after > Date() }) ?? true { return known }
        guard Self.pendingIconLookups.insert(key).inserted else { return known }
        let hub = eventHub
        DispatchQueue.global(qos: .utility).async {
            let (icon, settled) = lookup()
            Self.hostMetalSyncLock.lock()
            Self.registrationIconCache[key] = icon.isEmpty ? (known ?? "") : icon
            let delay = min((Self.registrationIconRetries[key]?.delay ?? 1) * 2, 600)
            // A launcher can retarget its Windows link during an update.
            if settled {
                Self.registrationIconRetries[key] = installDir == nil && storeIcon == nil ? (Date().addingTimeInterval(60), 1) : nil
            } else {
                Self.registrationIconRetries[key] = (Date().addingTimeInterval(delay), delay)
            }
            Self.pendingIconLookups.remove(key)
            Self.hostMetalSyncLock.unlock()
            if !icon.isEmpty, icon != known {
                hub.publish(type: "instances.changed", payload: ["action": "icon", "target": instanceID])
            }
        }
        return known
    }

    /// A drive or the library image that has just opened may hold the missing icons.
    static func retryMissingRegistrationIcons(volumes: [String]) {
        hostMetalSyncLock.lock()
        defer { hostMetalSyncLock.unlock() }
        guard volumes != registrationIconVolumes else { return }
        registrationIconVolumes = volumes
        registrationIconRetries = registrationIconRetries.mapValues { _ in (Date(), 1) }
    }

    private static func localGameIcon(_ file: URL) -> String? {
        guard let attrs = try? file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
              attrs.isRegularFile == true, attrs.isSymbolicLink == false,
              let size = attrs.fileSize, (22...4194304).contains(size),
              let data = try? Data(contentsOf: file), data.starts(with: [0, 0, 1, 0]) || PictureCache.type(of: data) != nil else { return nil }
        // Send one thumbnail in the regularly polled list, not every size
        // embedded in a multi-resolution Windows icon.
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceThumbnailMaxPixelSize: 128
              ] as CFDictionary),
              let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
        else { return nil }
        return "data:image/png;base64," + png.base64EncodedString()
    }

    // Protected by hostMetalSyncLock. The core supplies the precise guest
    // paths even for products that are still downloading.
    nonisolated(unsafe) private static var storeWatchFiles: [String: [String]] = [:]

    // A missing manifest is a dependency too. Its first appearance starts a scan.
    static func libraryMarkers(prefix: URL, instanceURL: URL, watchFiles: [String]) -> [String] {
        let fm = FileManager.default
        let drive = prefix.appendingPathComponent("drive_c")
        var markers = [prefix.path]
        func mark(_ url: URL) {
            guard let attrs = try? fm.attributesOfItem(atPath: url.path),
                  let date = attrs[.modificationDate] as? Date else { return }
            markers.append("\(url.path):\(date.timeIntervalSince1970):\(attrs[.size] ?? 0)")
        }
        mark(instanceURL.appendingPathComponent("library-scan.json"))
        mark(instanceURL.appendingPathComponent("launcher-recipe.json"))
        var roots = ["c:": drive]
        let devices = prefix.appendingPathComponent("dosdevices")
        for link in (try? fm.contentsOfDirectory(at: devices, includingPropertiesForKeys: nil)) ?? [] {
            let name = link.lastPathComponent.lowercased()
            guard name.utf8.count == 2, name.hasSuffix(":"), let letter = name.utf8.first,
                  (100...121).contains(letter), let target = try? fm.destinationOfSymbolicLink(atPath: link.path)
            else { continue }
            let root = link.resolvingSymlinksInPath()
            guard fm.fileExists(atPath: root.path) else { continue }
            markers.append("\(name):\(target)")
            roots[name] = root
            mark(root.appendingPathComponent("Exevery Games"))
        }
        // Removing just an exe need not change the library root's timestamp.
        for path in watchFiles {
            if path == "user.reg" || path == "system.reg" { mark(prefix.appendingPathComponent(path)); continue }
            let parts = path.replacingOccurrences(of: "\\", with: "/").split(separator: "/")
            guard parts.count > 1, let root = roots[parts[0].lowercased()],
                  !parts.dropFirst().contains(where: { $0 == ".." || $0.contains(":") }) else { continue }
            let file = root.appendingPathComponent(parts.dropFirst().joined(separator: "/"))
            mark(file)
        }
        return markers.sorted()
    }

    /// The sync reads the instance's drive letters, and a slow or stuck external drive must not
    /// hold up the app list: it answers from what is registered now, and the scan's
    /// `instances.changed` event refreshes it. Other executors run in line.
    func scheduleStoreRegistrationSync(
        instanceID: String,
        prefixPath: String,
        instanceURL: URL
    ) {
        guard executor is ExeveryCoreProcessExecutor else {
            autoSyncStoreRegistrationsIfNeeded(
                instanceID: instanceID,
                prefixPath: prefixPath,
                instanceURL: instanceURL
            )
            return
        }
        Self.hostMetalSyncLock.lock()
        let alreadyPending = !Self.pendingStoreSyncs.insert(instanceID).inserted
        Self.hostMetalSyncLock.unlock()
        guard !alreadyPending else { return }
        DispatchQueue.global(qos: .utility).async { [self] in
            autoSyncStoreRegistrationsIfNeeded(
                instanceID: instanceID,
                prefixPath: prefixPath,
                instanceURL: instanceURL
            )
            Self.hostMetalSyncLock.lock()
            Self.pendingStoreSyncs.remove(instanceID)
            Self.hostMetalSyncLock.unlock()
        }
    }

    func autoSyncStoreRegistrationsIfNeeded(
        instanceID: String,
        prefixPath: String,
        instanceURL: URL
    ) {
        let fm = FileManager.default
        let driveC = URL(fileURLWithPath: prefixPath, isDirectory: true)
            .appendingPathComponent("drive_c", isDirectory: true)
        guard fm.fileExists(atPath: driveC.path) else { return }

        Self.hostMetalSyncLock.lock()
        let files = Self.storeWatchFiles[instanceID] ?? []
        Self.hostMetalSyncLock.unlock()
        let prefix = driveC.deletingLastPathComponent()
        let manifestMarkers = Self.libraryMarkers(prefix: prefix, instanceURL: instanceURL, watchFiles: files)
        // The repair opens every exe of a game's folder, and this runs on every
        // poll of the app list: do it again only after something it reads changed.
        func healInputs() -> String {
            (manifestMarkers + ["registrations.json", "compatibility-recipe.json"].map { name in
                let attrs = try? fm.attributesOfItem(atPath: instanceURL.appendingPathComponent(name).path)
                let mtime = (attrs?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
                return "\(name):\(mtime):\((attrs?[.size] as? UInt64) ?? 0)"
            }).joined(separator: "|")
        }
        Self.hostMetalSyncLock.lock()
        let healedInputs = Self.installerHealInputs[instanceURL.path]
        Self.hostMetalSyncLock.unlock()
        var healedInstaller = false
        if healedInputs != healInputs() {
            healedInstaller = Self.healExcludedInstallerRegistrationsAndRecipe(instanceURL: instanceURL)
            let inputs = healInputs()
            Self.hostMetalSyncLock.lock()
            Self.installerHealInputs[instanceURL.path] = inputs
            Self.hostMetalSyncLock.unlock()
        }
        guard !manifestMarkers.isEmpty else { return }

        let regPath = instanceURL.appendingPathComponent("registrations.json").path
        let hasRegFile = fm.fileExists(atPath: regPath)
        let fingerprint = manifestMarkers.joined(separator: "|") + "|reg:\(hasRegFile)"

        Self.hostMetalSyncLock.lock()
        if healedInstaller {
            Self.storeScanFingerprints.removeValue(forKey: instanceID)
        }
        let prev = Self.storeScanFingerprints[instanceID]
        if prev == fingerprint || Self.inFlightStoreScans.contains(instanceID) {
            Self.hostMetalSyncLock.unlock()
            return
        }
        Self.storeScanFingerprints[instanceID] = fingerprint
        Self.inFlightStoreScans.insert(instanceID)
        Self.hostMetalSyncLock.unlock()

        let scanArgs = [
            "container", "scan-games",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--json"
        ]
        let finish: @Sendable (Data?) -> Void = { response in
            let json = response.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
            let scan = json?["scan"] as? [String: Any]
            let next = scan?["watch_files"] as? [String] ?? []
            // Keep the pre-scan timestamp for known inputs so a concurrent install
            // gets a second pass. New watches get their initial baseline here.
            let baseline = next == files ? fingerprint :
                Self.libraryMarkers(prefix: prefix, instanceURL: instanceURL, watchFiles: next).joined(separator: "|") + "|reg:\(hasRegFile)"
            Self.hostMetalSyncLock.lock()
            if json?["ok"] as? Bool == true {
                Self.storeWatchFiles[instanceID] = next
                Self.storeScanFingerprints[instanceID] = baseline
            }
            Self.inFlightStoreScans.remove(instanceID)
            Self.hostMetalSyncLock.unlock()
        }
        if let procExec = executor as? ExeveryCoreProcessExecutor {
            let hub = self.eventHub
            DispatchQueue.global(qos: .utility).async {
                finish(try? procExec.run(args: scanArgs))
                hub.publish(type: "instances.changed", payload: [
                    "action": "scan-games",
                    "target": instanceID
                ])
            }
        } else {
            finish(try? executor.run(args: scanArgs))
        }
    }
}
