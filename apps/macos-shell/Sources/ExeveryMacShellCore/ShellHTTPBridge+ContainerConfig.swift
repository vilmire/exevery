import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import UniformTypeIdentifiers
import ImageIO
#endif

extension ShellHTTPBridge {
    /// The Mac's browsers, as bundle id and name: the apps that open both web
    /// links and web pages. Other apps that only claim web links are left out.
    static func installedBrowsers() -> [[String: String]] {
        #if canImport(AppKit)
        let workspace = NSWorkspace.shared
        let pages = Set(workspace.urlsForApplications(toOpen: .html).compactMap { Bundle(url: $0)?.bundleIdentifier })
        var seen = Set<String>()
        return workspace.urlsForApplications(toOpen: URL(string: "https://example.com")!).compactMap { app in
            guard let id = Bundle(url: app)?.bundleIdentifier, pages.contains(id), seen.insert(id).inserted else { return nil }
            let name = FileManager.default.displayName(atPath: app.path)
            return ["id": id, "name": name.hasSuffix(".app") ? String(name.dropLast(4)) : name]
        }.sorted { ($0["name"] ?? "").localizedStandardCompare($1["name"] ?? "") == .orderedAscending }
        #else
        return []
        #endif
    }

    /// The game's display in the pixels Windows is given ("2940x1912"): what a
    /// game sees without a resolution of its own. On a scaled Retina mode that
    /// is the mode's backing size, not the panel's.
    static func displayPixels(_ display: CGDirectDisplayID) -> String? {
        guard let mode = CGDisplayCopyDisplayMode(display), mode.pixelWidth > 0, mode.pixelHeight > 0 else { return nil }
        return "\(mode.pixelWidth)x\(mode.pixelHeight)"
    }

    public static func normalizeContainerConfigForWebUI(
        _ raw: [String: Any], display: CGDirectDisplayID = CGMainDisplayID()
    ) -> [String: Any] {
        var cfg = raw
        // Older versions stored other engine names; core runs those apps on
        // host-metal, so show them as that.
        let storedEngine = raw["engine_backend"] as? String
        let engineBackend = storedEngine.flatMap { $0.hasPrefix("vm-guest") ? nil : $0 } ?? "host-metal-v1"
        let graphicsBackend = (raw["graphics_backend"] as? String) ?? "auto"
        let gameMode = (raw["game_mode"] as? Bool) ?? (raw["game_mode_enabled"] as? Bool) ?? true
        let metalHud = (raw["metal_hud"] as? Bool) ?? (raw["metal_hud_enabled"] as? Bool) ?? false
        let metalfx = (raw["metalfx"] as? Bool) ?? (raw["metalfx_upscaling"] as? Bool) ?? true
        let metalfxSharpening = (raw["metalfx_sharpening"] as? String) ?? "low"
        let metalfxScale = (raw["metalfx_scale"] as? String) ?? "1.5"
        let mouselook = (raw["mouselook_enabled"] as? Bool) ?? true
        let koreanSupport = (raw["korean_account_support"] as? Bool) ?? false
        let proxyAutoDetect = (raw["proxy_auto_detect"] as? Bool) ?? false
        let cjkFonts = (raw["cjk_font_replacements"] as? Bool) ?? true
        let mapControllers = (raw["map_controllers"] as? Bool) ?? true
        let retinaMode = (raw["retina_mode"] as? Bool) ?? false
        let highDpi = (raw["high_dpi"] as? Bool) ?? true
        let macOptionIsAlt = (raw["mac_option_is_alt"] as? Bool) ?? true
        let macCommandIsCtrl = (raw["mac_command_is_ctrl"] as? Bool) ?? true
        let syncMode = (raw["sync_mode"] as? String) ?? "msync"
        let wow64fex = raw["wow64fex"] as? [String: Any]
        let fexAvx = (raw["fex_avx"] as? Bool) ?? (wow64fex?["avx_enabled"] as? Bool) ?? true
        let fexTsoMode = (raw["fex_tso_mode"] as? String) ?? (wow64fex?["tso_mode"] as? String) ?? "relaxed"
        let driveMounts = (raw["drive_mounts"] as? [[String: Any]]) ?? []
        let classicAspectRatio = (raw["classic_aspect_ratio"] as? String) ?? "4:3"
        let classicWindowMode = (raw["classic_window_mode"] as? String) ?? "windowed"
        let maxFrameRate = (raw["max_frame_rate"] as? NSNumber)?.intValue ?? 0
        let frameGeneration = (raw["frame_generation"] as? NSNumber)?.intValue ?? 0
        let statsOverlay = (raw["stats_overlay"] as? String) ?? "hidden"
        let statsOverlayShortcut = (raw["stats_overlay_shortcut"] as? String) ?? "control+option+o"
        let statsOverlayPosition = (raw["stats_overlay_position"] as? String) ?? "top-left"
        let statsOverlaySize = (raw["stats_overlay_size"] as? String) ?? "medium"
        let statsOverlayBackground = (raw["stats_overlay_background"] as? NSNumber)?.intValue ?? 80
        let statsOverlayItems = (raw["stats_overlay_items"] as? [String]) ?? Self.statsOverlayItems
        let ddrawWrapper = (raw["ddraw_wrapper"] as? String) ?? "auto"
        let classicScreenFilter = (raw["classic_screen_filter"] as? String) ?? "sharp"
        // A stored value core would not accept reads as "all" at launch, so show it as that.
        let shaderMemoryLimit = (raw["shader_memory_limit"] as? String).flatMap(Self.normalizedShaderMemoryLimit) ?? "all"

        cfg["engine_backend"] = engineBackend
        // The only engine, whatever an older version stored; core reads it the
        // same way.
        cfg["host_engine"] = "arm64-fex"
        cfg["graphics_backend"] = graphicsBackend
        cfg["game_mode"] = gameMode
        cfg["game_mode_enabled"] = gameMode
        cfg["metal_hud"] = metalHud
        cfg["metal_hud_enabled"] = metalHud
        cfg["mac_option_is_alt"] = macOptionIsAlt
        // Each key's own choice, or "default" while it follows the on/off
        // settings above.
        for (key, allowed) in Self.macModifierKeyChoices {
            let value = (raw[key] as? String) ?? "default"
            cfg[key] = allowed.contains(value) ? value : "default"
        }
        // A game's render resolution (percent of the display's); absent = the game's own way.
        var renderScales = [String: Int]()
        for (exe, value) in (raw["game_render_scales"] as? [String: Any]) ?? [:] {
            if let n = value as? NSNumber { renderScales[exe] = n.intValue }
        }
        cfg["game_render_scales"] = renderScales
        cfg["game_d3d11_frame_latencies"] = raw["game_d3d11_frame_latencies"] as? [String: NSNumber] ?? [:]
        // What core says holds; missing where the installed runtime has no such option.
        cfg["low_latency_fullscreen"] = raw["low_latency_fullscreen_effective"] as? Bool
        cfg["low_latency_fullscreen_inherited"] = !(raw["low_latency_fullscreen"] is Bool)
        cfg["low_latency_fullscreen_display"] = CanvasDisplay.supported(on: display)
        cfg["low_latency_fullscreen_games"] = (raw["low_latency_fullscreen_games"] as? [String: Bool]) ?? [String: Bool]()
        cfg["overlay_choices_supported"] = (raw["overlay_choices_supported"] as? Bool) ?? false
        cfg["picture_scaling_supported"] = (raw["picture_scaling_supported"] as? Bool) ?? false
        cfg["picture_scaling_idle_games"] = (raw["picture_scaling_idle_games"] as? [String]) ?? [String]()
        cfg["picture_scaling_games"] = (raw["picture_scaling_games"] as? [String: String]) ?? [String: String]()
        cfg["mac_command_is_ctrl"] = macCommandIsCtrl
        cfg["metalfx"] = metalfx
        cfg["metalfx_upscaling"] = metalfx
        cfg["metalfx_temporal_inherited"] = !(raw["metalfx_temporal"] is Bool)
        cfg["metalfx_temporal"] = (raw["metalfx_temporal"] as? Bool) ?? metalfx
        cfg["metalfx_sharpening"] = metalfxSharpening
        cfg["metalfx_scale"] = metalfxScale
        cfg["game_display_limits"] = (raw["game_display_limits"] as? [String: String]) ?? [String: String]()
        cfg["display_modes"] = raw["display_modes"] as? [String] ?? []
        cfg["display_resolution_limit"] = (raw["display_resolution_limit"] as? String) ?? "native"
        cfg["mouselook_enabled"] = mouselook
        cfg["mouselook_always"] = (raw["mouselook_always"] as? Bool) ?? false
        cfg["main_display"] = displayPixels(display)
        cfg["korean_account_support"] = koreanSupport
        cfg["proxy_auto_detect"] = proxyAutoDetect
        cfg["cjk_font_replacements"] = cjkFonts
        cfg["map_controllers"] = mapControllers
        cfg["launcher_controller_mouse"] = (raw["launcher_controller_mouse"] as? Bool) ?? false
        cfg["controller_identity"] = (raw["controller_identity"] as? String) ?? "xbox"
        cfg["retina_mode"] = retinaMode
        cfg["high_dpi"] = highDpi
        cfg["sync_mode"] = syncMode
        cfg["fex_avx"] = fexAvx
        cfg["fex_tso_mode"] = fexTsoMode
        cfg["drive_mounts"] = driveMounts
        cfg["classic_aspect_ratio"] = classicAspectRatio
        cfg["classic_window_mode"] = classicWindowMode
        cfg["max_frame_rate"] = maxFrameRate
        cfg["close_launcher_after"] = (raw["close_launcher_after"] as? NSNumber)?.intValue ?? 0
        cfg["link_browser"] = (raw["link_browser"] as? String) ?? "default"
        cfg["mac_browsers"] = installedBrowsers()
        cfg["frame_generation"] = (1...4).contains(frameGeneration) ? frameGeneration : 0
        cfg["stats_overlay"] = ["summary", "full"].contains(statsOverlay) ? statsOverlay : "hidden"
        cfg["stats_overlay_shortcut"] = statsOverlayShortcut
        cfg["stats_overlay_position"] = ["top-left", "top-right", "bottom-left", "bottom-right"].contains(statsOverlayPosition)
            ? statsOverlayPosition : "top-left"
        cfg["stats_overlay_size"] = ["small", "medium", "large"].contains(statsOverlaySize) ? statsOverlaySize : "medium"
        cfg["stats_overlay_background"] = (30...100).contains(statsOverlayBackground) ? statsOverlayBackground / 10 * 10 : 80
        cfg["stats_overlay_mac_readings"] = Self.macReadingsMask(raw["stats_overlay_mac_readings"]) ?? 0
        cfg["stats_overlay_items"] = Self.statsOverlayItems.filter { statsOverlayItems.contains($0) }
        cfg["ddraw_wrapper"] = ddrawWrapper
        cfg["classic_screen_filter"] = classicScreenFilter
        cfg["shader_memory_limit"] = shaderMemoryLimit
        cfg["mac_memory_gb"] = Int(ProcessInfo.processInfo.physicalMemory >> 30)
        cfg["graphics_memory"] = (raw["graphics_memory"] as? String) ?? "auto"
        return cfg
    }

    /// The render resolutions core accepts for a game (100 = the display's).
    static let gameRenderScalePercents: Set<Int> = [100, 75, 67, 50]

    static let macModifierKeyChoices: [(String, [String])] = [
        ("mac_left_option_key", ["option", "alt", "ctrl", "win"]),
        ("mac_right_option_key", ["option", "alt", "ctrl", "win"]),
        ("mac_left_command_key", ["alt", "ctrl", "win"]),
        ("mac_right_command_key", ["alt", "ctrl", "win"]),
    ]

    private static func macReadingsMask(_ value: Any?) -> Int? {
        guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(),
              let mask = n as? Int, (0...1023).contains(mask) else { return nil }
        return mask
    }

    /// The stats overlay's rows, in core's order and names.
    static let statsOverlayItems = ["fps", "graph", "times", "metalfx", "framegen", "load", "engine"]

    /// The Shader memory setting as core stores it: "all", "first", or a whole
    /// number of MiB from 1 to 9999999 with no leading zero. Nil for anything
    /// else, which DXMT would silently read as "all".
    public static func normalizedShaderMemoryLimit(_ raw: String) -> String? {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if value == "all" || value == "first" { return value }
        let isMiB = !value.isEmpty
            && value.count <= 7
            && !value.hasPrefix("0")
            && value.unicodeScalars.allSatisfy { $0.value >= 48 && $0.value <= 57 }
        return isMiB ? value : nil
    }

    func normalizeContainerConfigResponse(_ response: ShellHTTPResponse, fallbackInstanceID: String) -> ShellHTTPResponse {
        guard response.statusCode == 200,
              var obj = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any]
        else {
            return response
        }
        if let rawCfg = obj["container_config"] as? [String: Any] {
            var normCfg = Self.normalizeContainerConfigForWebUI(
                rawCfg, display: gameDisplay(prefix: resolveHostMetalPrefixPath(instanceID: fallbackInstanceID)))
            for feature in features { normCfg.merge(feature.config(from: rawCfg)) { _, theirs in theirs } }
            obj["container_config"] = normCfg
            if obj["engine_backend"] == nil, let backend = normCfg["engine_backend"] as? String {
                obj["engine_backend"] = backend
            }
        }
        if let regStore = obj["registrations"] as? [String: Any] {
            if let regs = regStore["registrations"] as? [[String: Any]] {
                obj["registrations"] = regs
            }
            if let primaryId = regStore["primary_registration_id"] as? String {
                obj["primary_registration_id"] = primaryId
            }
        }
        if obj["instance_id"] == nil {
            obj["instance_id"] = fallbackInstanceID
        }
        guard let body = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]) else {
            return response
        }
        return ShellHTTPResponse(statusCode: 200, headers: response.headers, body: body)
    }

    public func handleContainerSurface(instanceID: String) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: ["container", "config-get", instanceID, "--surface", "--data-dir", config.context.dataDirectory, "--json"],
            responseFormat: .json
        )
        let empty = ShellHTTPResponse(statusCode: 200, headers: response.headers, body: Data("{}".utf8))
        guard response.statusCode == 200,
              let data = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any],
              data["instance_id"] as? String == instanceID, data["installing"] as? Bool == false,
              let prefix = data["prefix_dir"] as? String, Self.pendingLaunchPhase(prefixPath: prefix) == nil,
              let regs = data["registrations"] as? [[String: Any]],
              let surface = data["display_status"] as? [String: Any] else { return empty }
        let live = Self.inspectHostMetalPrefix(
            prefixPath: prefix, registrations: regs, primaryRegistrationID: data["primary"] as? String)
        guard live.running, live.live else { return empty }
        var result: [String: Any] = ["instance_id": instanceID, "display_status": surface]
        result["created_at"] = data["created_at"]
        if let id = live.activeRegistrationID {
            result["active_registration_id"] = id
            result["active_program"] = regs.first { $0["id"] as? String == id }?["path"]
        }
        guard let body = try? JSONSerialization.data(withJSONObject: result) else { return empty }
        return ShellHTTPResponse(statusCode: 200, headers: response.headers, body: body)
    }

    func handleContainerConfigGet(instanceID: String) -> ShellHTTPResponse {
        let response = proxyExeveryCore(
            args: [
                "container", "config-get",
                instanceID,
                "--data-dir", config.context.dataDirectory,
                "--json"
            ],
            responseFormat: .json
        )
        return normalizeContainerConfigResponse(response, fallbackInstanceID: instanceID)
    }

    func handleContainerConfigSet(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        if object["private_known_folders"] != nil {
            return errorResponse(statusCode: 409, code: "known_folder_policy_requires_new_instance", message: "Choose private_known_folders only during new custom onboarding; existing prefixes are preserved.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        if let libraryID = object["move_prefix_to_library"] as? String {
            var moveArgs = ["container", "move-prefix", instanceID, "--data-dir", config.context.dataDirectory]
            do {
                let libraries = try refreshPrefixLibraries()
                if !libraryID.isEmpty && !libraries.contains(where: {
                    $0["id"] as? String == libraryID && $0["connected"] as? Bool == true
                }) {
                    return errorResponse(statusCode: 409, code: "prefix_location_unavailable",
                                         message: "Reconnect the selected Exevery library and try again.")
                }
            } catch {
                return errorResponse(statusCode: 409, code: "prefix_location_unavailable",
                                     message: "Connect the selected APFS volume and try again.")
            }
            if !libraryID.isEmpty {
                moveArgs += ["--library", libraryID]
            }
            let response = proxyExeveryCore(args: moveArgs, responseFormat: .json)
            if response.statusCode == 200 {
                eventHub.publish(type: "instances.changed", payload: ["reason": "prefix-moved", "target": instanceID])
            }
            return response
        }
        var args = [
            "container", "config-set",
            instanceID,
            "--data-dir", config.context.dataDirectory
        ]
        if let guardValue = object["display_guard"] {
            guard let fields = guardValue as? [String: Any], let data = try? JSONSerialization.data(withJSONObject: fields),
                  data.count <= 4096, let value = String(data: data, encoding: .utf8) else {
                return errorResponse(statusCode: 400, code: "invalid_display_guard", message: "The display request was not valid.")
            }
            args.append("--display-guard=" + value)
        }
        if let engineBackend = trimmedString("engine_backend", in: object) {
            args += ["--engine-backend", engineBackend]
        }
        if let hostEngine = trimmedString("host_engine", in: object) {
            guard hostEngine == "arm64-fex" else {
                return errorResponse(statusCode: 400, code: "invalid_host_engine", message: "host_engine must be \"arm64-fex\".")
            }
            args += ["--host-engine", hostEngine]
        }
        if let graphicsBackend = trimmedString("graphics_backend", in: object) {
            args += ["--graphics-backend", graphicsBackend]
        }
        if let gameMode = (object["game_mode"] as? Bool) ?? (object["game_mode_enabled"] as? Bool) {
            args += ["--game-mode-enabled", gameMode ? "true" : "false"]
        }
        if let metalHud = (object["metal_hud"] as? Bool) ?? (object["metal_hud_enabled"] as? Bool) {
            args += ["--metal-hud-enabled", metalHud ? "true" : "false"]
        }
        if let retina = object["retina_mode"] as? Bool {
            args += ["--retina-mode", retina ? "true" : "false"]
        }
        if let highDpi = object["high_dpi"] as? Bool {
            args += ["--high-dpi", highDpi ? "true" : "false"]
        }
        // A game's render resolution: percent of the display's in each
        // dimension, or "default" to leave it to the game.
        if let game = trimmedString("game_render_scale_game", in: object), object["game_render_scale"] as? String == "default" {
            args += ["--game-render-scale", "\(game)=default"]
        } else if let game = trimmedString("game_render_scale_game", in: object), object.keys.contains("game_render_scale") {
            guard let number = object["game_render_scale"] as? NSNumber,
                  CFGetTypeID(number) != CFBooleanGetTypeID(),
                  Self.gameRenderScalePercents.contains(number.intValue),
                  number.doubleValue == Double(number.intValue) else {
                return errorResponse(
                    statusCode: 400,
                    code: "invalid_game_render_scale",
                    message: "game_render_scale must be default, 100, 75, 67 or 50."
                )
            }
            args += ["--game-render-scale", "\(game)=\(number.intValue)"]
        }
        if object.keys.contains("game_performance") {
            guard let game = trimmedString("game_performance_game", in: object),
                  game.lowercased().hasSuffix(".exe"), !game.contains("="),
                  let action = trimmedString("game_performance", in: object),
                  ["on", "off", "reset", "default", "1000"].contains(action) || UInt16(action).map({ $0 <= 360 }) == true else {
                return errorResponse(statusCode: 400, code: "invalid_game_performance",
                                     message: "Choose a game and a valid profile setting.")
            }
            args += ["--game-performance=\(game)=\(action)"]
        }
        if object.keys.contains("game_d3d11_frame_latency") {
            guard let game = trimmedString("game_d3d11_frame_latency_game", in: object),
                  let number = object["game_d3d11_frame_latency"] as? NSNumber,
                  CFGetTypeID(number) != CFBooleanGetTypeID(),
                  number.doubleValue == 1 || number.doubleValue == 2 else {
                return errorResponse(statusCode: 400, code: "invalid_game_d3d11_frame_latency",
                                     message: "Provide a game and a D3D11 frame queue depth of 1 or 2.")
            }
            args += ["--game-d3d11-frame-latency", "\(game)=\(number.intValue)"]
        }
        if let on = object["low_latency_fullscreen"] as? Bool {
            args += ["--low-latency-fullscreen", on ? "on" : "off"]
        } else if (object["low_latency_fullscreen"] as? String) == "default" {
            args += ["--low-latency-fullscreen", "default"]
        }
        if object.keys.contains("game_low_latency_fullscreen") {
            guard let game = trimmedString("game_low_latency_fullscreen_game", in: object),
                  let choice = trimmedString("game_low_latency_fullscreen", in: object),
                  ["on", "off", "default"].contains(choice) else {
                return errorResponse(statusCode: 400, code: "invalid_game_low_latency_fullscreen",
                                     message: "Provide a game and on, off or default.")
            }
            args += ["--game-low-latency-fullscreen", "\(game)=\(choice)"]
        }
        if object.keys.contains("game_picture_scaling") {
            guard let game = trimmedString("game_picture_scaling_game", in: object),
                  let choice = trimmedString("game_picture_scaling", in: object),
                  ["smooth", "sharp", "integer", "default"].contains(choice) else {
                return errorResponse(statusCode: 400, code: "invalid_game_picture_scaling",
                                     message: "Provide a game and smooth, sharp, integer or default.")
            }
            args += ["--game-picture-scaling", "\(game)=\(choice)"]
        }
        for (key, allowed) in Self.macModifierKeyChoices {
            if let value = trimmedString(key, in: object)?.lowercased(),
               value == "default" || allowed.contains(value) {
                args += ["--" + key.replacingOccurrences(of: "_", with: "-"), value]
            }
        }
        if let on = object["mac_option_is_alt"] as? Bool {
            args += ["--mac-option-is-alt", on ? "true" : "false"]
        }
        if let on = object["mac_command_is_ctrl"] as? Bool {
            args += ["--mac-command-is-ctrl", on ? "true" : "false"]
        }
        if let gameLauncher = object["game_launcher"] as? Bool {
            args += ["--game-launcher", gameLauncher ? "true" : "false"]
        }
        if let metalfx = (object["metalfx"] as? Bool) ?? (object["metalfx_enabled"] as? Bool) ?? (object["metalfx_upscaling"] as? Bool) {
            args += ["--metalfx-upscaling", metalfx ? "true" : "false"]
        }
        if let temporal = object["metalfx_temporal"] as? Bool {
            args += ["--metalfx-temporal", temporal ? "true" : "false"]
        }
        if let metalfxSharpening = trimmedString("metalfx_sharpening", in: object) {
            args += ["--metalfx-sharpening", metalfxSharpening]
        }
        if let game = trimmedString("game_display_limit_game", in: object),
           let limit = trimmedString("game_display_limit", in: object) {
            args += ["--game-display-limit", "\(game)=\(limit)"]
        }
        if let modes = object["display_modes"] {
            guard let sizes = modes as? [String], sizes.count <= 16,
                  sizes.allSatisfy({ !$0.isEmpty && $0.utf8.count <= 24 && !$0.contains(",") && !$0.contains("\0") })
            else { return errorResponse(statusCode: 400, code: "invalid_display_modes", message: "Invalid display modes.") }
            args.append("--display-modes=" + sizes.joined(separator: ","))
        }
        if let limit = trimmedString("display_resolution_limit", in: object) {
            args += ["--display-resolution-limit", limit]
        }
        if let metalfxScale = trimmedString("metalfx_scale", in: object) {
            args += ["--metalfx-scale", metalfxScale]
        }
        if let rawShaderMemory = object["shader_memory_limit"] {
            // Accept the UI's string or a plain whole number; refuse anything else
            // here so an invalid value never reaches the saved config.
            var candidate: String?
            if let text = rawShaderMemory as? String {
                candidate = text
            } else if let number = rawShaderMemory as? NSNumber,
                      CFGetTypeID(number) != CFBooleanGetTypeID(),
                      number.doubleValue == number.doubleValue.rounded() {
                candidate = number.stringValue
            }
            guard let limit = candidate.flatMap(Self.normalizedShaderMemoryLimit) else {
                return errorResponse(
                    statusCode: 400,
                    code: "invalid_shader_memory_limit",
                    message: "shader_memory_limit must be \"all\", \"first\", or a whole number of MiB from 1 to 9999999."
                )
            }
            args += ["--shader-memory-limit", limit]
        }
        if let graphicsMemory = trimmedString("graphics_memory", in: object) {
            args += ["--graphics-memory", graphicsMemory]
        }
        if let mouselook = object["mouselook_enabled"] as? Bool {
            args += ["--mouselook-enabled", mouselook ? "true" : "false"]
        }
        if let always = object["mouselook_always"] as? Bool {
            args += ["--mouselook-always", always ? "true" : "false"]
        }
        if let koreanSupport = object["korean_account_support"] as? Bool {
            args += ["--korean-account-support", koreanSupport ? "true" : "false"]
        }
        if let proxyAuto = object["proxy_auto_detect"] as? Bool {
            args += ["--proxy-auto-detect", proxyAuto ? "true" : "false"]
        }
        if let appVcruntime = object["app_vcruntime"] as? Bool {
            args += ["--app-vcruntime", appVcruntime ? "true" : "false"]
        }
        if let cpuCores = trimmedString("cpu_cores", in: object) {
            args += ["--cpu-cores", cpuCores]
        }
        if let cpuClock = trimmedString("cpu_clock", in: object) {
            args += ["--cpu-clock", cpuClock]
        }
        if let cjkFonts = object["cjk_font_replacements"] as? Bool {
            args += ["--cjk-font-replacements", cjkFonts ? "true" : "false"]
        }
        if let mapControllers = object["map_controllers"] as? Bool {
            args += ["--map-controllers", mapControllers ? "true" : "false"]
        }
        args += features.flatMap { $0.configArguments(from: object) }
        if let mouse = object["launcher_controller_mouse"] as? Bool {
            args += ["--launcher-controller-mouse", mouse ? "true" : "false"]
        }
        if let identity = trimmedString("controller_identity", in: object) {
            args += ["--controller-identity", identity]
        }
        if let syncMode = trimmedString("sync_mode", in: object) {
            args += ["--sync-mode", syncMode]
        }
        if let wow64fex = object["wow64fex_enabled"] as? Bool {
            args += ["--wow64fex-enabled", wow64fex ? "true" : "false"]
        }
        if let tsoMode = trimmedString("fex_tso_mode", in: object) {
            args += ["--fex-tso-mode", tsoMode]
        }
        if let avx = (object["fex_avx"] as? Bool) ?? (object["fex_avx_enabled"] as? Bool) ?? (object["avx_enabled"] as? Bool) {
            args += ["--avx-enabled", avx ? "true" : "false"]
        }
        if let winVer = trimmedString("windows_version", in: object) {
            args += ["--windows-version", winVer]
        }
        if let rawPrefixOverride = object["prefix_path_override"] as? String {
            args += ["--prefix-path-override", rawPrefixOverride]
        }
        if let customEnv = object["custom_env"] as? [String: String],
           let envData = try? JSONSerialization.data(withJSONObject: customEnv, options: [.sortedKeys]),
           let envString = String(data: envData, encoding: .utf8) {
            args += ["--custom-env-json", envString]
        }
        if let classicAspect = trimmedString("classic_aspect_ratio", in: object) {
            args += ["--classic-aspect-ratio", classicAspect]
        }
        if let classicWindow = trimmedString("classic_window_mode", in: object) {
            args += ["--classic-window-mode", classicWindow]
        }
        if let ddrawWrapper = trimmedString("ddraw_wrapper", in: object) {
            args += ["--ddraw-wrapper", ddrawWrapper]
        }
        if let screenFilter = trimmedString("classic_screen_filter", in: object) {
            args += ["--classic-screen-filter", screenFilter]
        }
        if let seconds = object["close_launcher_after"] as? NSNumber {
            args += ["--close-launcher-after", String(max(0, seconds.intValue))]
        }
        if let browser = trimmedString("link_browser", in: object) {
            args += ["--link-browser", browser]
        }
        if let maxFps = object["max_frame_rate"] as? NSNumber {
            args += ["--max-frame-rate", String(max(0, maxFps.intValue))]
        }
        if let multiplier = object["frame_generation"] as? NSNumber {
            args += ["--frame-generation", String((1...4).contains(multiplier.intValue) ? multiplier.intValue : 0)]
        }
        if let overlay = trimmedString("stats_overlay", in: object) {
            args += ["--stats-overlay", overlay]
        }
        if let shortcut = trimmedString("stats_overlay_shortcut", in: object) {
            args += ["--stats-overlay-shortcut", shortcut]
        }
        if let position = trimmedString("stats_overlay_position", in: object) {
            args += ["--stats-overlay-position", position]
        }
        if let size = trimmedString("stats_overlay_size", in: object) {
            args += ["--stats-overlay-size", size]
        }
        if let background = object["stats_overlay_background"] as? NSNumber {
            args += ["--stats-overlay-background", String(background.intValue)]
        }
        if let raw = object["stats_overlay_mac_readings"] {
            guard let mask = Self.macReadingsMask(raw) else {
                return errorResponse(statusCode: 400, code: "invalid_stats_overlay_mac_readings",
                                     message: "Choose valid performance display rows.")
            }
            args += ["--stats-overlay-mac-readings", String(mask)]
        }
        if let edits = object["stats_overlay_item_changes"] {
            let supported = Self.statsOverlayItems + ["mac_temperature", "mac_gpu_clock", "mac_gpu_power", "mac_ram", "mac_thermal", "mac_cpu_clock", "mac_cpu_power", "mac_gpu_memory", "mac_swap", "mac_pressure"]
            guard object["stats_overlay_items"] == nil, let rows = edits as? [String: String],
                  !rows.isEmpty, rows.allSatisfy({ supported.contains($0.key) &&
                      ($0.value == "on" || $0.value == "off") }) else {
                return errorResponse(statusCode: 400, code: "invalid_overlay_edits",
                                     message: "Choose valid performance display rows.")
            }
            let changes = supported.compactMap { key in rows[key].map { key + "=" + $0 } }
            args.append("--stats-overlay-item-changes=" + changes.joined(separator: ","))
            if let allow = object["stats_overlay_allow_empty"] as? NSNumber,
               CFGetTypeID(allow) == CFBooleanGetTypeID(), allow.boolValue {
                args.append("--stats-overlay-allow-empty")
            }
        }
        if let items = object["stats_overlay_items"] as? [String] {
            // An empty list is a choice (every row off), passed as "=" so the
            // flag still has its value.
            args.append("--stats-overlay-items=" + items.filter { Self.statsOverlayItems.contains($0) }.joined(separator: ","))
        }
        args.append("--json")
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-config-set",
                "target": instanceID
            ])
        }
        return normalizeContainerConfigResponse(response, fallbackInstanceID: instanceID)
    }

    func handleContainerDriveAdd(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let letter = trimmedString("letter", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: letter.")
        }
        guard let hostPath = trimmedString("host_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: host_path.")
        }
        var args = [
            "container", "drive-add",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--letter", letter,
            "--host-path", hostPath
        ]
        if let label = trimmedString("label", in: object) {
            args += ["--label", label]
        }
        args.append("--json")
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-drive-add",
                "target": instanceID
            ])
        }
        return normalizeContainerConfigResponse(response, fallbackInstanceID: instanceID)
    }

    func handleContainerDriveRemove(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let letter = trimmedString("letter", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: letter.")
        }
        guard let path = object["expected_path"] as? String, !path.isEmpty else {
            return errorResponse(statusCode: 409, code: "environment_changed", message: "Select a Windows environment.")
        }
        // Never put the user's mount path on the command line.
        let digest = SHA256.hash(data: Data(path.utf8)).map { String(format: "%02x", $0) }.joined()
        var args = [
            "container", "drive-remove",
            "--expected-path-digest=" + digest,
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--letter", letter,
            "--json"
        ]
        if let raw = object["expected_created_at"] {
            guard let stamp = raw as? String, !stamp.isEmpty else {
                return errorResponse(statusCode: 409, code: "environment_changed", message: "Select a Windows environment.")
            }
            args.append("--expected-created-at=" + stamp)
        }
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-drive-remove",
                "target": instanceID
            ])
        }
        return normalizeContainerConfigResponse(response, fallbackInstanceID: instanceID)
    }

    func handleContainerScanGames(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        var args = [
            "container", "scan-games",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--json"
        ]
        if let allowed = object["drives"] as? Bool { args += ["--drives", String(allowed)] }
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-scan-games",
                "target": instanceID
            ])
            if var obj = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any] {
                if let regStore = obj["registrations"] as? [String: Any],
                   let regs = regStore["registrations"] as? [[String: Any]] {
                    obj["registrations"] = regs
                } else if !(obj["registrations"] is [[String: Any]]) {
                    // core writes `null` while the container has no registrations.json,
                    // which arrives as NSNull rather than nil.
                    obj["registrations"] = [] as [[String: Any]]
                }
                if obj["discovered_count"] == nil,
                   let scan = obj["scan"] as? [String: Any],
                   let disc = scan["discovered"] as? [Any] {
                    obj["discovered_count"] = disc.count
                }
                if let bodyData = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]) {
                    return ShellHTTPResponse(statusCode: 200, headers: response.headers, body: bodyData)
                }
            }
        }
        return response
    }

    // A list without a revision can still carry the target the editor saw.
    // Only a digest of that document should cross the process boundary.
    private func reviewedOverride(_ raw: Any, instanceID: String, registrationID: String) -> String? {
        guard var fields = raw as? [String: Any],
              fields["registration_id"] as? String == registrationID,
              fields["created_at"] == nil || (fields["created_at"] as? String)?.isEmpty == false else {
            return nil
        }
        if let expected = fields.removeValue(forKey: "expected") as? [String: Any] {
            guard fields["registrations_revision"] == nil,
                  let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID),
                  let data = try? Data(contentsOf: directory.appendingPathComponent("registrations.json")),
                  let rows = jsonObject(in: data)?["registrations"] as? [[String: Any]],
                  let row = rows.first(where: { $0["id"] as? String == registrationID }),
                  let path = row["path"] as? String else { return nil }
            let current: [String: Any] = [
                "path": path, "args": row["args"] ?? [], "launch_override": row["launch_override"] ?? [:]
            ]
            guard let seen = try? JSONSerialization.data(withJSONObject: expected, options: [.sortedKeys]),
                  let now = try? JSONSerialization.data(withJSONObject: current, options: [.sortedKeys]),
                  seen == now else { return nil }
            fields["registrations_revision"] = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        }
        guard let revision = fields["registrations_revision"] as? String, revision.utf8.count == 64,
              let data = try? JSONSerialization.data(withJSONObject: fields), data.count <= 4096 else { return nil }
        return String(data: data, encoding: .utf8)
    }

    func handleContainerGameOverride(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let registrationID = trimmedString("registration_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: registration_id.")
        }
        if let request = object["game_recipe"] {
            guard let recipe = request as? [String: Any],
                  let data = try? JSONSerialization.data(withJSONObject: recipe, options: [.sortedKeys]),
                  data.count <= 16384, let text = String(data: data, encoding: .utf8) else {
                return errorResponse(statusCode: 400, code: "invalid_recipe", message: "Invalid recipe.")
            }
            guard let body = recipe["recipe"] as? [String: Any] else {
                return errorResponse(statusCode: 400, code: "invalid_recipe", message: "Invalid recipe.")
            }
            let response: ShellHTTPResponse
            let scope = body["scope"] as? String
            if scope == "history" || scope == "defaults" || body["undo"] as? Bool == true {
                response = proxyExeveryCore(args: [
                    "container", "game-recipe", instanceID,
                    "--data-dir", config.context.dataDirectory, "--registration-id", registrationID,
                    "--request", text, "--json"
                ], responseFormat: .json)
            } else if let extra = features.lazy.compactMap({
                $0.programSettings(instance: instanceID, registration: registrationID, request: text, on: self)
            }).first {
                response = extra
            } else {
                return errorResponse(statusCode: 400, code: "invalid_recipe", message: "Invalid recipe.")
            }
            if response.statusCode == 200, recipe["confirm"] is String {
                eventHub.publish(type: "instances.changed", payload: [
                    "reason": "container-game-override", "target": instanceID
                ])
            }
            return response
        }
        var args = [
            "container", "game-override",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--registration-id", registrationID
        ]
        if let raw = object["override_guard"] {
            guard let value = reviewedOverride(raw, instanceID: instanceID, registrationID: registrationID) else {
                return errorResponse(statusCode: 409, code: "registration_changed", message: "The selected app changed. Reopen its settings.")
            }
            args.append("--override-guard=" + value)
        }
        if let graphicsBackend = object["graphics_backend"] as? String {
            args += ["--graphics-backend", graphicsBackend]
        }
        if let launchURI = object["launch_uri"] as? String {
            args += ["--launch-uri", launchURI]
        }
        if let storeAppID = object["store_app_id"] as? String {
            args += ["--store-app-id", storeAppID]
        }
        if let preferDirectExe = object["prefer_direct_exe"] as? Bool {
            args += ["--prefer-direct-exe", preferDirectExe ? "true" : "false"]
        }
        if let graphicsMemory = object["graphics_memory"] as? String {
            args += ["--graphics-memory", graphicsMemory]
        }
        if object["args"] != nil && !(object["args"] is String) {
            guard let argList = programArguments("args", in: object) else {
                return errorResponse(statusCode: 400, code: "invalid_arguments", message: "Enter valid arguments for the Windows program.")
            }
            if argList.isEmpty {
                // An empty list empties the field; --arg alone can only add.
                args.append("--clear-args")
            }
            for a in argList {
                args += ["--arg", a]
            }
        } else if let argStr = trimmedString("args", in: object) {
            for a in argStr.split(separator: " ") {
                args += ["--arg", String(a)]
            }
        }
        if let envOverrides = object["env_overrides"] as? [String: String],
           let envData = try? JSONSerialization.data(withJSONObject: envOverrides, options: [.sortedKeys]),
           let envString = String(data: envData, encoding: .utf8) {
            args += ["--env-overrides-json", envString]
        }
        args.append("--json")
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-game-override",
                "target": instanceID
            ])
        }
        return response
    }

    // Only a revision of the runner binding leaves the shell.
    static func sessionRevision(_ instance: URL) -> String? {
        let binding = instance.appendingPathComponent(".metal-owned-control/binding")
        guard let info = try? binding.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey]),
              info.isRegularFile == true, (info.fileSize ?? Int.max) <= 8192,
              let data = try? Data(contentsOf: binding) else { return nil }
        return SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }

    func changedLifecycleTarget() -> ShellHTTPResponse {
        errorResponse(statusCode: 409, code: "registration_changed", message: "The selected app changed. Reopen its settings.")
    }

    // Reject before display placement or cleanup. The core checks again under the launch lock.
    func checkedLifecycleArgument(_ raw: Any, instanceID: String, registrationID: String? = nil, stopping: Bool = false) -> String? {
        guard let fields = raw as? [String: Any],
              fields["instance_id"] as? String == instanceID,
              !["all", "*"].contains(instanceID.lowercased()),
              let stamp = fields["created_at"] as? String, !stamp.isEmpty,
              let dir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID),
              let data = try? Data(contentsOf: dir.appendingPathComponent("instance.json")),
              let rec = jsonObject(in: data), rec["created_at"] as? String == stamp,
              rec["instance_id"] as? String == instanceID,
              fields["registration_id"] as? String == registrationID else { return nil }
        let file = dir.appendingPathComponent("registrations.json")
        var list: [String: Any]?
        var reviewed: [String: Any] = ["instance_id": instanceID, "created_at": stamp]
        if let registrationID { reviewed["registration_id"] = registrationID }
        if let expected = fields["registrations_revision"] {
            guard let bytes = try? Data(contentsOf: file), let obj = jsonObject(in: bytes),
                  expected as? String == SHA256.hash(data: bytes).map({ String(format: "%02x", $0) }).joined() else { return nil }
            list = obj
            reviewed["registrations_revision"] = expected
        } else if registrationID != nil || FileManager.default.fileExists(atPath: file.path) { return nil }
        if stopping {
            let prefix = resolveHostMetalPrefixPath(instanceID: instanceID)
            let live = Self.inspectHostMetalPrefix(prefixPath: prefix,
                registrations: list?["registrations"] as? [[String: Any]] ?? [],
                primaryRegistrationID: list?["primary_registration_id"] as? String)
            guard live.activeRegistrationID == fields["active_registration_id"] as? String,
                  Self.sessionRevision(dir) == fields["active_session_revision"] as? String,
                  rec["status"] as? String != "installing" else { return nil }
            reviewed["active_session_revision"] = fields["active_session_revision"]
        }
        guard let bytes = try? JSONSerialization.data(withJSONObject: reviewed), bytes.count <= 4096,
              let text = String(data: bytes, encoding: .utf8) else { return nil }
        return "--lifecycle-guard=" + text
    }

    func handleContainerLaunchMetal(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        let registrationID = trimmedString("registration_id", in: object)
        return dispatchHostMetalOpen(instanceID: instanceID, registrationID: registrationID, recordFPS: object["record_fps"] as? Bool == true, lifecycleGuard: object["lifecycle_guard"])
    }

    func handleContainerStopMetal(instanceID: String, lifecycleGuard: Any? = nil) -> ShellHTTPResponse {
        var reviewed: String?
        if let lifecycleGuard {
            reviewed = checkedLifecycleArgument(lifecycleGuard, instanceID: instanceID, stopping: true)
            guard reviewed != nil else { return changedLifecycleTarget() }
        }
        // "Stop all" is not an instance: every app is stopped as at quit, a
        // running one through its owner and the rest by a prefix census.
        if ["all", "*"].contains(instanceID.trimmingCharacters(in: .whitespaces).lowercased()) {
            let resolved = stopAllHostMetalInstances()
            eventHub.publish(type: "instances.changed", payload: ["reason": "container-stop-metal", "target": "all"])
            guard resolved else {
                return errorResponse(statusCode: 409, code: "cleanup_unresolved",
                    message: "Owned runner cleanup is unresolved; no unowned processes were signaled.",
                    details: ["cleanup_resolved": false])
            }
            let payload: [String: Any] = ["ok": true, "cleanup_resolved": true, "instance_id": "all",
                "message": "Stopped every Windows app"]
            let data = (try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])) ?? Data("{}".utf8)
            return ShellHTTPResponse(statusCode: 200, body: data)
        }
        let prefixPath = resolveHostMetalPrefixPath(instanceID: instanceID)
        Self.hostMetalSyncLock.lock()
        Self.emptyForegroundSinceByPrefix.removeValue(forKey: URL(fileURLWithPath: prefixPath).standardizedFileURL.path)
        Self.launchRunnerPidByPrefix.removeValue(forKey: URL(fileURLWithPath: prefixPath).standardizedFileURL.path)
        Self.launchInFlightPrefixes.remove(URL(fileURLWithPath: prefixPath).standardizedFileURL.path)
        Self.hostMetalSyncLock.unlock()
        // Stop addresses the live owner directly. It must still work
        // when the runtime disk is busy or has been unplugged.
        var args = ["container", "stop-metal", instanceID, "--data-dir", config.context.dataDirectory, "--json"]
        if let reviewed { args.append(reviewed) }
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        let census = Self.prefixResidualObservation(prefixPath: prefixPath, result: host.prefixCensus(prefixPath))
        let observed = census.quiet
        let owned = response.statusCode == 200 && Self.ownedCleanupResolved(response.body)
        fputs("EXEVERY_SHELL_STOP_BOUNDARY core_status=\(response.statusCode) owner_cleanup_resolved=\(owned) prefix_residual_zero=\(observed) monotonic=\(ProcessInfo.processInfo.systemUptime)\n", stderr)
        guard owned,observed else {
            let object = (try? JSONSerialization.jsonObject(with: response.body)) as? [String: Any]
            var details = object?["details"] as? [String: Any] ?? [:]
            // Never forward arbitrary stderr, paths, or environment values.
            details = details.filter { ["cleanup_resolved", "failures"].contains($0.key) }
            if details["failures"] == nil {
                details["failures"] = owned ? [] : [["stage": response.statusCode == 200 ? "owner_ack" : "core_stop",
                    "reason": response.statusCode == 200 ? "clean_ack_missing" : "core_stop_failed"]]
            }
            details["owner_cleanup_resolved"] = owned
            details["cleanup_resolved"] = false
            details["prefix_residual_zero"] = observed
            if !observed {
                var failures = details["failures"] as? [[String: Any]] ?? []
                failures.append(census.failure ?? ["stage": "prefix_residual", "reason": census.reason])
                details["failures"] = failures
            }
            if let data = try? JSONSerialization.data(withJSONObject: details, options: [.sortedKeys]),
               let text = String(data: data, encoding: .utf8) {
                fputs("EXEVERY_SHELL_STOP_DIAGNOSTICS \(text)\n", stderr)
            }
            return errorResponse(statusCode:409,code:"cleanup_unresolved",message:"Owned runner cleanup is unresolved; no unowned processes were signaled.", details: details)
        }
        Self.hostMetalSyncLock.lock();Self.activeHostMetalInstanceIDs.remove(instanceID);Self.hostMetalSyncLock.unlock()
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-stop-metal",
                "target": instanceID
            ])
        }
        return response
    }

    /// Core reports to the shell on stderr. Only fixed public codes are
    /// accepted, so nothing private in the text gets through.
    public static func ownedStopDiagnostics(_ stderr: String) -> [String: Any]? {
        let stages: Set<String> = ["launch_lock", "owner_control", "generation", "owner_ready", "cancel_request", "owner_ack", "prefix_residual", "server_lease", "script_group"]
        let reasons: Set<String> = ["missing_owner_control", "missing_binding", "binding_mismatch", "missing_token", "instance_replaced", "control_replaced", "unsafe_control", "prefix_changed", "unsafe_control_file", "oversized_control_file", "concurrent_or_unsafe_launch", "owner_not_ready", "generation_changed", "owner_cleanup_unresolved", "owner_ack_missing", "prefix_socket_residual", "prefix_lock_residual", "prefix_lock_identity", "prefix_identity", "io_error", "invalid_control", "unclassified_failure", "owned_group_signal_failed", "server_start_failed", "server_cleanup_unresolved", "helper_residual", "group_identity_unresolved", "prefix_not_quiet", "census_read_failed"]
        let marker = "EXEVERY_OWNED_STOP_DIAGNOSTICS "
        for line in stderr.split(separator: "\n") {
            guard let range = line.range(of: marker),
                  let data = String(line[range.upperBound...]).data(using: .utf8),
                  let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                  object["cleanup_resolved"] as? Bool == false,
                  let failures = object["failures"] as? [[String: Any]], !failures.isEmpty else { continue }
            var safe: [[String: Any]] = []
            for failure in failures {
                guard let stage = failure["stage"] as? String, stages.contains(stage),
                      let reason = failure["reason"] as? String, reasons.contains(reason) else { return nil }
                var item: [String: Any] = ["stage": stage, "reason": reason]
                if let number = failure["os_error"] as? NSNumber,
                   CFGetTypeID(number) != CFBooleanGetTypeID(),
                   number.doubleValue == Double(number.intValue), (1...255).contains(number.intValue) {
                    item["os_error"] = number.intValue
                }
                safe.append(item)
            }
            return ["cleanup_resolved": false, "failures": safe]
        }
        return nil
    }

    func handleContainerUtility(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard var utility = trimmedString("utility", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: utility.")
        }
        guard let arguments = programArguments("arguments", in: object), arguments.count <= 128,
              arguments.reduce(0, { $0 + $1.utf8.count }) <= 16_384 else {
            return errorResponse(statusCode: 400, code: "invalid_arguments", message: "Enter valid arguments for the Windows program.")
        }
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        if utility == "stop" || utility == "kill" || utility == "clean_tray" {
            if let error = changedEnvironment() { return error }
            return handleContainerStopMetal(instanceID: instanceID, lifecycleGuard: object["lifecycle_guard"])
        }
        let prefixURL = URL(fileURLWithPath: resolveHostMetalPrefixPath(instanceID: instanceID), isDirectory: true)
        let driveCURL = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
        let fm = FileManager.default

        if utility == "drive_c" || utility == "open_drive_c" {
            try? fm.createDirectory(at: driveCURL, withIntermediateDirectories: true)
            return handleOpenInFinder(path: driveCURL.path)
        }
        if utility == "open_program_files" || utility == "program_files" {
            let programFiles = driveCURL.appendingPathComponent("Program Files", isDirectory: true)
            try? fm.createDirectory(at: programFiles, withIntermediateDirectories: true)
            return handleOpenInFinder(path: programFiles.path)
        }
        if utility == "open_appdata" || utility == "appdata" {
            let appData = driveCURL.appendingPathComponent("users/user/AppData", isDirectory: true)
            try? fm.createDirectory(at: appData, withIntermediateDirectories: true)
            return handleOpenInFinder(path: appData.path)
        }
        if utility == "open_downloads" {
            let homeDownloads = fm.homeDirectoryForCurrentUser.appendingPathComponent("Downloads", isDirectory: true)
            if fm.fileExists(atPath: homeDownloads.path) {
                return handleOpenInFinder(path: homeDownloads.path)
            }
            let prefixDownloads = driveCURL.appendingPathComponent("users/user/Downloads", isDirectory: true)
            try? fm.createDirectory(at: prefixDownloads, withIntermediateDirectories: true)
            return handleOpenInFinder(path: prefixDownloads.path)
        }
        if utility == "open_documents" {
            let homeDocs = fm.homeDirectoryForCurrentUser.appendingPathComponent("Documents", isDirectory: true)
            if fm.fileExists(atPath: homeDocs.path) {
                return handleOpenInFinder(path: homeDocs.path)
            }
            let prefixDocs = driveCURL.appendingPathComponent("users/user/Documents", isDirectory: true)
            try? fm.createDirectory(at: prefixDocs, withIntermediateDirectories: true)
            return handleOpenInFinder(path: prefixDocs.path)
        }
        if utility == "open_saves" {
            let savedGames = driveCURL.appendingPathComponent("users/user/Saved Games", isDirectory: true)
            let localLow = driveCURL.appendingPathComponent("users/user/AppData/LocalLow", isDirectory: true)
            if fm.fileExists(atPath: savedGames.path) {
                return handleOpenInFinder(path: savedGames.path)
            }
            if fm.fileExists(atPath: localLow.path) {
                return handleOpenInFinder(path: localLow.path)
            }
            try? fm.createDirectory(at: savedGames, withIntermediateDirectories: true)
            return handleOpenInFinder(path: savedGames.path)
        }
        if utility == "open_app_dir" {
            let instanceData = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json"))
            let instanceRecord = instanceData.flatMap { jsonObject(in: $0) }
            let registrationID = trimmedString("registration_id", in: object)
            if registrationID != nil || instanceRecord?["profile_slug"] as? String == "raw-onboarding" {
                let data = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json"))
                let store = data.flatMap { jsonObject(in: $0) }
                let selectedID = registrationID ?? store?["primary_registration_id"] as? String
                let programs = store?["registrations"] as? [[String: Any]] ?? []
                if let selectedID, let path = programs.first(where: { $0["id"] as? String == selectedID })?["path"] as? String {
                    let hostPath = path.hasPrefix("/") ? path : Self.hostPath(
                        forWindowsPath: path.replacingOccurrences(of: "\\", with: "/"), driveC: driveCURL)
                    if let hostPath {
                        let program = URL(fileURLWithPath: hostPath)
                        if (try? program.resolvingSymlinksInPath().resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true {
                            return handleOpenInFinder(path: program.deletingLastPathComponent().path, createIfMissing: false)
                        }
                        if registrationID != nil {
                            return errorResponse(statusCode: 404, code: "program_folder_unavailable", message: "The registered program’s folder could not be found.")
                        }
                    }
                }
            }
            if let sourceFolder = (instanceRecord?["source_folder"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
               !sourceFolder.isEmpty,
               fm.fileExists(atPath: sourceFolder) {
                return handleOpenInFinder(path: sourceFolder)
            }
            let candidates: [URL]
            if let folders = LibraryRules.bundled?.shell.clients.first(where: { instanceID.hasPrefix($0.id + ".") })?.folders {
                candidates = folders.map { driveCURL.appendingPathComponent($0, isDirectory: true) }
            } else {
                let primaryAsset = instanceURL.appendingPathComponent("shared/primary-asset", isDirectory: true)
                candidates = [
                    primaryAsset,
                    driveCURL.appendingPathComponent("Program Files", isDirectory: true),
                    driveCURL.appendingPathComponent("Program Files (x86)", isDirectory: true),
                    driveCURL
                ]
            }
            for cand in candidates where fm.fileExists(atPath: cand.path) {
                return handleOpenInFinder(path: cand.path)
            }
            try? fm.createDirectory(at: driveCURL, withIntermediateDirectories: true)
            return handleOpenInFinder(path: driveCURL.path)
        }
        if utility == "create_mac_shortcut" || utility.hasPrefix("create_mac_shortcut:") || utility.hasPrefix("remove_mac_shortcut:") {
            let removing = utility.hasPrefix("remove_mac_shortcut:")
            let shortcutPrefix = removing ? "remove_mac_shortcut:" : "create_mac_shortcut:"
            var regID: String? = nil
            var customLabel: String? = nil
            if utility.hasPrefix(shortcutPrefix) {
                let rest = String(utility.dropFirst(shortcutPrefix.count))
                let parts = rest.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
                if let first = parts.first, !first.isEmpty {
                    regID = first
                }
                if parts.count > 1, !parts[1].isEmpty {
                    customLabel = parts[1]
                }
            }
            var appTitle = customLabel ?? ""
            if appTitle.isEmpty,
               let data = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
               let instObj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               let dn = (instObj["display_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
               !dn.isEmpty {
                appTitle = dn
            }
            if appTitle.isEmpty {
                appTitle = instanceID
            }
            let safeName = appTitle
                .replacingOccurrences(of: "/", with: "-")
                .replacingOccurrences(of: ":", with: "-")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let appsDir = fm.homeDirectoryForCurrentUser.appendingPathComponent("Applications", isDirectory: true)
            let bundleURL = appsDir.appendingPathComponent("\(safeName.isEmpty ? instanceID : safeName).app", isDirectory: true)
            let contentsURL = bundleURL.appendingPathComponent("Contents", isDirectory: true)
            let macOSURL = contentsURL.appendingPathComponent("MacOS", isDirectory: true)
            let resourcesURL = contentsURL.appendingPathComponent("Resources", isDirectory: true)
            let safeBundleID = (instanceID + (regID.map { "-\($0)" } ?? ""))
                .lowercased()
                .replacingOccurrences(of: "[^a-z0-9.-]", with: "-", options: .regularExpression)
            let shortcutID = "\(ShellIdentity.current.shortcutIdentifier).\(safeBundleID)"
            let plistURL = contentsURL.appendingPathComponent("Info.plist")
            if (try? bundleURL.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true {
                return errorResponse(statusCode: 409, code: "shortcut_name_in_use", message: "Another item uses this shortcut name.")
            }
            if fm.fileExists(atPath: bundleURL.path) {
                let scriptURL = macOSURL.appendingPathComponent("launcher")
                guard [contentsURL, plistURL, macOSURL, scriptURL].allSatisfy({
                    (try? $0.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false
                }), let launcher = try? String(contentsOf: scriptURL, encoding: .utf8),
                    ShortcutReview.targets(launcher, instanceID: instanceID, registrationID: regID) else {
                    return errorResponse(statusCode: 409, code: "shortcut_name_in_use", message: "Another app uses this shortcut name.")
                }
                let existing = (try? Data(contentsOf: plistURL)).flatMap {
                    (try? PropertyListSerialization.propertyList(from: $0, options: [], format: nil)) as? [String: Any]
                }
                guard existing?["CFBundleIdentifier"] as? String == shortcutID,
                      existing?["CFBundleExecutable"] as? String == "launcher",
                      (existing?["ExeveryShortcutDataDirectory"] as? String).map({ $0 == config.context.dataDirectory })
                        ?? (config.context.dataDirectory == ShellRuntimePaths.appFolder("").standardizedFileURL.path) else {
                    return errorResponse(statusCode: 409, code: "shortcut_name_in_use", message: "Another app uses this shortcut name.")
                }
                if removing {
                    guard let regID, object["registration_id"] as? String == regID,
                          let guardFields = object["override_guard"] as? [String: Any],
                          guardFields["registration_id"] as? String == regID,
                          let created = guardFields["created_at"] as? String,
                          let instance = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")) else {
                        return errorResponse(statusCode: 409, code: "shortcut_changed", message: "The selected app changed. Reopen its settings.")
                    }
                    let url = instanceURL.appendingPathComponent("registrations.json")
                    let registered = fm.fileExists(atPath: url.path)
                    let review = reviewedOverride(guardFields, instanceID: instanceID, registrationID: regID)
                    let revision = review.flatMap { jsonObject(in: Data($0.utf8)) }?["registrations_revision"] as? String
                    let expected = guardFields["expected"] as? [String: Any]
                    let name = ShellAppAppearance.load(from: instanceURL).programs[regID]?.name
                    let rows = try? Data(contentsOf: url)
                    guard registered == (rows != nil), registered == (revision != nil),
                          ShortcutReview.matches(instanceID: instanceID, registrationID: regID,
                              instance: instance, createdAt: created, registrations: rows, revision: revision,
                              label: appTitle, customName: name,
                              fallbackPath: registered ? nil : folderPrimaryAssetEntrypoint(instanceURL: instanceURL, allowDirectoryScan: false),
                              reviewedPath: expected?["path"] as? String) else {
                        return errorResponse(statusCode: 409, code: "shortcut_changed", message: "The selected app changed. Reopen its settings.")
                    }
                    do {
                        try fm.trashItem(at: bundleURL, resultingItemURL: nil)
                    } catch {
                        return errorResponse(statusCode: 500, code: "shortcut_remove_failed", message: "The Mac shortcut could not be moved to the Trash.")
                    }
                    return jsonResponse(statusCode: 200, object: ["ok": true, "removed": true, "message": "Mac shortcut removed."])
                }
            } else if removing {
                return jsonResponse(statusCode: 200, object: ["ok": true, "removed": false, "message": "No Mac shortcut found."])
            }
            do {
                try fm.createDirectory(at: macOSURL, withIntermediateDirectories: true)
                try fm.createDirectory(at: resourcesURL, withIntermediateDirectories: true)
            } catch {
                return errorResponse(statusCode: 500, code: "shortcut_create_failed", message: "The Mac shortcut could not be created.")
            }
            let infoPlist: [String: Any] = [
                "CFBundleName": appTitle,
                "CFBundleDisplayName": appTitle,
                "CFBundleExecutable": "launcher",
                "CFBundleIconFile": "AppIcon",
                "CFBundleIdentifier": shortcutID,
                "ExeveryShortcutDataDirectory": config.context.dataDirectory,
                "CFBundlePackageType": "APPL",
                "CFBundleShortVersionString": "1.0",
                "CFBundleVersion": "1",
                "NSHighResolutionCapable": true
            ]
            if let plistData = try? PropertyListSerialization.data(fromPropertyList: infoPlist, format: .xml, options: 0) {
                try? plistData.write(to: plistURL, options: .atomic)
            }

            // The shortcut asks the running shell to launch: core alone has none
            // of the shell's launch context. See ShellBridgeDiscovery.
            let script = ShellShortcutLauncher.script(
                discoveryPath: ShellBridgeDiscovery.fileURL(dataDirectory: config.context.dataDirectory).path,
                shellAppPath: ShellShortcutLauncher.openableShellApp(),
                appTitle: appTitle,
                instanceID: instanceID,
                registrationID: regID,
                messages: ShellShortcutLauncher.messages(locale: ShellShortcutLauncher.currentLocale())
            )
            let launcherURL = macOSURL.appendingPathComponent("launcher")
            try? script.data(using: .utf8)?.write(to: launcherURL, options: .atomic)
            try? fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: launcherURL.path)

            #if canImport(AppKit)
            try? fm.removeItem(at: bundleURL.appendingPathComponent("Icon\r"))
            let xattrProc = Process()
            xattrProc.executableURL = URL(fileURLWithPath: "/usr/bin/xattr")
            xattrProc.arguments = ["-cr", bundleURL.path]
            try? xattrProc.run()
            xattrProc.waitUntilExit()

            let hostExePath = resolveHostExecutablePath(instanceURL: instanceURL, registrationID: regID)
            if let bundleIcon = Self.renderMacAppBundleIcon(sourceExePath: hostExePath, title: appTitle) {
                let icnsURL = resourcesURL.appendingPathComponent("AppIcon.icns")
                Self.writeICNSFile(from: bundleIcon, to: icnsURL)
            }
            let signProc = Process()
            signProc.executableURL = URL(fileURLWithPath: "/usr/bin/codesign")
            signProc.arguments = ["--force", "--sign", "-", bundleURL.path]
            try? signProc.run()
            signProc.waitUntilExit()

            let lsregisterPath = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
            if fm.fileExists(atPath: lsregisterPath) {
                let lsProc = Process()
                lsProc.executableURL = URL(fileURLWithPath: lsregisterPath)
                lsProc.arguments = ["-f", bundleURL.path]
                try? lsProc.run()
                lsProc.waitUntilExit()
            }
            try? fm.setAttributes([.modificationDate: Date()], ofItemAtPath: bundleURL.path)
            NSWorkspace.shared.activateFileViewerSelecting([bundleURL])
            #endif

            return jsonResponse(statusCode: 200, object: [
                "status": "ok",
                "instance_id": instanceID,
                "utility": "create_mac_shortcut",
                "shortcut_path": bundleURL.path,
                "message": "Created a shortcut in the macOS Applications folder (~/Applications/\(bundleURL.lastPathComponent))."
            ])
        }
        // A chooser can outlive the environment from which it was opened.
        func changedEnvironment() -> ShellHTTPResponse? {
            guard let expected = object["expected_created_at"] else { return nil }
            guard let stamp = expected as? String, !stamp.isEmpty,
                  let data = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
                  let record = jsonObject(in: data),
                  record["instance_id"] == nil || record["instance_id"] as? String == instanceID,
                  record["created_at"] as? String == stamp else {
                return errorResponse(statusCode: 409, code: "environment_changed", message: "Select a Windows environment.")
            }
            return nil
        }
        if let error = changedEnvironment() { return error }
        // Taking a shortcut off the list runs nothing, so a launcher's
        // environment may do it too (for a game its launcher no longer lists).
        if ["run_installer", "run_program", "add_program", "add_candidate"].contains(utility) || utility.hasPrefix("exe:") || !isFreeGameLauncherInstance(instanceID) {
            if let blockResponse = featureRefusal(action: "container-utility", target: instanceID) {
                return blockResponse
            }
        }
        if utility == "remove_program" {
            guard let registrationID = trimmedString("registration_id", in: object) else {
                return errorResponse(statusCode: 400, code: "missing_required_field", message: "Choose a program shortcut.")
            }
            guard let raw = object["override_guard"],
                  let value = reviewedOverride(raw, instanceID: instanceID, registrationID: registrationID) else {
                return errorResponse(statusCode: 409, code: "registration_changed", message: "The selected app changed. Reopen its settings.")
            }
            let response = proxyExeveryCore(args: [
                "container", "remove-program", instanceID, "--data-dir", config.context.dataDirectory,
                "--registration-id=\(registrationID)", "--override-guard=" + value, "--json"
            ], responseFormat: .json)
            if response.statusCode == 200 {
                eventHub.publish(type: "instances.changed", payload: ["target": instanceID])
            }
            return response
        }
        // Re-enumerate under the instance root. A recipe cannot submit a Mac
        // path, a command line, or a shortcut with arbitrary arguments.
        if utility == "add_candidate" {
            guard arguments.isEmpty, let requested = trimmedString("candidate_exe", in: object),
                  requested.hasPrefix("C:/"), requested.lowercased().hasSuffix(".exe"),
                  !requested.contains("\\"), !requested.split(separator: "/").contains(".."),
                  fm.fileExists(atPath: instanceURL.appendingPathComponent("registrations.json").path) else {
                return errorResponse(statusCode: 400, code: "invalid_candidate", message: "Choose an installed executable.")
            }
            let scan = handleLaunchCandidates(instanceID: instanceID, library: true)
            guard scan.statusCode == 200,
                  let rows = jsonObject(in: scan.body)?["candidates"] as? [[String: Any]],
                  let host = Self.hostPath(forWindowsPath: requested, driveC: driveCURL),
                  rows.contains(where: { row in
                      guard row["windows_path"] as? String == requested, let path = row["host_path"] as? String else { return false }
                      return URL(fileURLWithPath: path).resolvingSymlinksInPath().path == URL(fileURLWithPath: host).resolvingSymlinksInPath().path
                  }) else {
                return errorResponse(statusCode: 409, code: "candidate_changed", message: "Scan again before adding this program.")
            }
            let root = driveCURL.resolvingSymlinksInPath().standardizedFileURL
            let file = URL(fileURLWithPath: host).resolvingSymlinksInPath().standardizedFileURL
            guard file.pathComponents.starts(with: root.pathComponents),
                  file.pathComponents.dropFirst(root.pathComponents.count).joined(separator: "/") == String(requested.dropFirst(3)),
                  (try? file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true else {
                return errorResponse(statusCode: 409, code: "candidate_changed", message: "The selected executable has moved.")
            }
            let result = proxyExeveryCore(args: [
                "container", "add-program", instanceID, "--data-dir", config.context.dataDirectory,
                "--path", file.path, "--json"
            ], responseFormat: .json)
            guard result.statusCode == 200 else { return result }
            eventHub.publish(type: "instances.changed", payload: ["target": instanceID])
            return jsonResponse(statusCode: 200, object: ["ok": true, "status": "ok", "instance_id": instanceID])
        }
        func programResult(_ response: ShellHTTPResponse) -> ShellHTTPResponse {
            guard response.statusCode == 200 else { return response }
            let result = jsonObject(in: response.body)
            let added = result?["added"] as? Bool ?? true
            var payload: [String: Any] = [
                "status": "ok",
                "instance_id": instanceID,
                "utility": "add_program",
                "added": added,
                "message": added ? "Added the program to the list." : "This program is already in the list."
            ]
            if let program = result?["registration"] as? [String: Any], let id = program["id"] as? String {
                payload["registration_id"] = id
            }
            eventHub.publish(type: "instances.changed", payload: ["reason": "program-added", "target": instanceID])
            return jsonResponse(statusCode: 200, object: payload)
        }
        // A program an install record lists (scan-games' installed_programs):
        // core checks it against the records again, so no path is trusted.
        if utility == "add_program", let listed = trimmedString("installed_exe", in: object) {
            let response = proxyExeveryCore(args: [
                "container", "add-program", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--path", listed, "--installed",
                "--json"
            ], responseFormat: .json)
            return programResult(response)
        }
        if utility == "add_program" {
            guard let fileDialogProvider else {
                return errorResponse(statusCode: 503, code: "file_dialog_unavailable", message: "Native file dialog is not available in this shell.")
            }
            let driveC = prefixURL.appendingPathComponent("drive_c", isDirectory: true).path
            // An install record's folder, when the record names no program.
            var isFolder: ObjCBool = false
            let recordFolder = trimmedString("start_folder", in: object).flatMap { folder in
                FileManager.default.fileExists(atPath: folder, isDirectory: &isFolder) && isFolder.boolValue ? folder : nil
            }
            let picked = fileDialogProvider.selectRegistrationPath(
                startingIn: recordFolder ?? (FileManager.default.fileExists(atPath: driveC) ? driveC : nil)
            )
            guard !picked.cancelled, let path = picked.path, !path.isEmpty else {
                return jsonResponse(statusCode: 200, object: [
                    "status": "cancelled",
                    "instance_id": instanceID,
                    "utility": "add_program",
                    "message": "Choosing a program was cancelled."
                ])
            }
            if let error = changedEnvironment() { return error }
            let selected = URL(fileURLWithPath: path)
            let executablePath: String
            if selected.pathExtension.lowercased() == "lnk" {
                guard let target = Self.shortcutTargetPath(of: selected),
                      target.lowercased().hasSuffix(".exe"),
                      let host = Self.hostPath(forWindowsPath: target.replacingOccurrences(of: "\\", with: "/"), driveC: driveCURL) else {
                    return errorResponse(statusCode: 422, code: "invalid_launch_target", message: "This shortcut does not point to a Windows executable.")
                }
                executablePath = host
            } else {
                executablePath = path
            }
            if let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID),
               let onboarding = try? Data(contentsOf: directory.appendingPathComponent("onboarding.json")),
               jsonObject(in: onboarding)?["state"] as? String == "waiting_for_registration",
               !FileManager.default.fileExists(atPath: directory.appendingPathComponent("registrations.json").path) {
                let body = try? JSONSerialization.data(withJSONObject: [
                    "instance_id": instanceID,
                    "target_path": executablePath,
                    "label": selected.deletingPathExtension().lastPathComponent,
                    "arguments": arguments,
                ])
                return handleCustomRegisterLaunchTarget(body: body)
            }
            let response = proxyExeveryCore(args: [
                "container", "add-program", instanceID,
                "--data-dir", config.context.dataDirectory,
                "--path", executablePath,
                "--json"
            ] + arguments.map { "--arg=\($0)" }, responseFormat: .json)
            return programResult(response)
        }
        if utility == "run_installer" || utility == "run_program" {
            guard let fileDialogProvider else {
                return errorResponse(statusCode: 503, code: "file_dialog_unavailable", message: "Native file dialog is not available in this shell.")
            }
            let picked = utility == "run_program"
                ? fileDialogProvider.selectProgramPath(startingIn: driveCURL.path)
                : fileDialogProvider.selectPath(kind: .file)
            if picked.cancelled || (picked.path ?? "").isEmpty {
                return jsonResponse(statusCode: 200, object: [
                    "status": "cancelled",
                    "instance_id": instanceID,
                    "utility": utility,
                    "message": "Choosing an installer (.exe/.msi) was cancelled."
                ])
            }
            guard let path = picked.path,
                  (utility == "run_program" ? ["exe"] : ["exe", "msi"]).contains(URL(fileURLWithPath: path).pathExtension.lowercased()) else {
                return errorResponse(statusCode: 400, code: "invalid_installer", message: "Choose a Windows executable or installer.")
            }
            if let error = changedEnvironment() { return error }
            utility = "exe:\(path)"
        }

        if utility == "reboot_wine" {
            utility = "wineboot"
        }
        let isCustomTarget = utility.hasPrefix("exe:")
        guard arguments.isEmpty || isCustomTarget else {
            return errorResponse(statusCode: 400, code: "invalid_arguments", message: "Arguments require a Windows executable or installer.")
        }
        guard isCustomTarget || ["winecfg", "regedit", "cmd", "taskmgr", "uninstaller", "control", "wineboot", "notepad"].contains(utility) else {
            return errorResponse(statusCode: 400, code: "invalid_utility", message: "Unsupported container utility: \(utility)")
        }
        Self.markHostMetalPrefixLaunched(prefixPath: prefixURL.path, instanceID: instanceID)
        #if canImport(AppKit)
        // Beside a game that runs, it opens on the game's display.
        let prefix = prefixURL.standardizedFileURL.path
        if Self.programs(inPrefix: prefix).isEmpty { displays.placeTool(prefix: prefix) }
        #endif
        var args = [
            "container", "launch-metal",
            instanceID,
            "--data-dir", config.context.dataDirectory,
            "--utility", utility
        ]
        if let runner = config.context.metalRunnerPath, !runner.isEmpty {
            args += ["--runner", ShellRuntimePaths.resolveExistingExecutablePath(runner)]
        }
        if let rtDir = resolveEffectiveMetalRuntimeDirectory(), !rtDir.isEmpty {
            args += ["--runtime-dir", rtDir]
        }
        args += arguments.map { "--utility-arg=\($0)" }
        args.append("--json")
        let response = proxyExeveryCore(args: args, responseFormat: .json)
        if response.statusCode == 200 {
            eventHub.publish(type: "instances.changed", payload: [
                "reason": "container-utility",
                "target": instanceID
            ])
        }
        return response
    }

    /// Coordinate with the core's sibling lock across atomic replacements.
    public static func publishRegistrations(_ data: Data, at file: URL, replacing expected: Data?) -> Bool {
        let directory = file.deletingLastPathComponent()
        let lock = directory.appendingPathComponent(".registrations.json.lock")
        let fd = Darwin.open(lock.path, O_WRONLY | O_CREAT | O_EXLOCK | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { return false }
        defer { Darwin.close(fd) }
        var info = stat()
        guard lstat(directory.appendingPathComponent("action.lock").path, &info) != 0, errno == ENOENT else { return false }
        if let expected {
            guard lstat(file.path, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG,
                  (try? Data(contentsOf: file)) == expected else { return false }
        } else {
            guard lstat(file.path, &info) != 0, errno == ENOENT else { return false }
        }
        do {
            try data.write(to: file, options: .atomic)
            return true
        } catch {
            return false
        }
    }

    func updateInstancePrimaryRegistration(instanceID: String, label: String, guestTargetPath: String) -> Bool {
        guard let instanceDir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return false
        }
        let regURL = instanceDir.appendingPathComponent("registrations.json")
        var original: Data?
        var store: [String: Any]
        if FileManager.default.fileExists(atPath: regURL.path) {
            guard let data = try? Data(contentsOf: regURL),
                  let current = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let id = current["primary_registration_id"] as? String,
                  var rows = current["registrations"] as? [[String: Any]],
                  let index = rows.firstIndex(where: { $0["id"] as? String == id }) else { return false }
            original = data
            // Switching the program keeps its arguments, overrides and sibling shortcuts.
            rows[index]["path"] = guestTargetPath
            rows[index]["source"] = "user_selected"
            rows[index]["confidence"] = "user_confirmed"
            store = current
            store["registrations"] = rows
        } else {
            store = [
                "primary_registration_id": "main",
                "registrations": [[
                    "id": "main", "label": label, "path": guestTargetPath, "args": [] as [String],
                    "source": "user_selected", "confidence": "user_confirmed"
                ]]
            ]
        }
        do {
            let data = try JSONSerialization.data(withJSONObject: store, options: [.prettyPrinted, .sortedKeys])
            return Self.publishRegistrations(data, at: regURL, replacing: original)
        } catch {
            return false
        }
    }
}
