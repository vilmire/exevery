import Foundation

/// Gives the next game of an open environment the settings changed in game.
///
/// The performance display writes MetalFX and frame generation to its settings file
/// (`DXMT_OVERLAY_CONFIG`), while a game takes its starting values from the rules file
/// (`WINE_COMPATDB_FILE`). Without this, a setting changed in one game would not reach
/// the next one until the whole environment is restarted.
public enum GameSettingsSync {
    static let metalFX = "env=DXMT_METALFX_SPATIAL_SWAPCHAIN="
    static let frameGeneration = "env=DXMT_FRAME_GENERATION="
    static let overlay = "env=DXMT_OVERLAY="
    static let appDPI = "env=WINE_APP_DPI="

    /// `rules` with the game-only values `settings` asks for. A line that sets the
    /// overlay is Exevery's: with a value it is for games, and with an empty one it keeps
    /// a launcher from inheriting them. Every other rule stays as it is.
    /// The core writes the same fields (`game_only_env_fields`, `launch_env.rs`).
    public static func updatedRules(_ rules: String, settings: String) -> String {
        var values: [String: String] = [:]
        for line in settings.split(whereSeparator: \.isNewline) where !line.hasPrefix("#") {
            let pair = line.split(separator: "=", maxSplits: 1)
            if pair.count == 2 { values[String(pair[0])] = pair[1].trimmingCharacters(in: .whitespaces) }
        }
        var wanted: [(key: String, value: String?)] = []
        switch values["frame_generation"].flatMap({ Int($0) }) {
        case 0?: wanted.append((frameGeneration, nil))
        case 1?: wanted.append((frameGeneration, "auto"))
        case let n? where (2...4).contains(n): wanted.append((frameGeneration, String(n)))
        default: break
        }
        switch values["metalfx_upscaling"] {
        case "true"?: wanted.append((metalFX, "1"))
        case "false"?: wanted.append((metalFX, nil))
        default: break
        }
        let updated = rules.components(separatedBy: "\n").map { line in
            var fields = line.components(separatedBy: ";")
            guard let own = fields.first(where: { $0.hasPrefix(overlay) }) else { return line }
            let isGame = own != overlay
            for (key, value) in wanted {
                let at = fields.firstIndex { $0.hasPrefix(key) }
                let field = value.map { isGame ? key + $0 : key }
                switch (at, field) {
                case let (at?, field?): fields[at] = field
                case let (at?, nil): fields.remove(at: at)
                case let (nil, field?): fields.append(field)
                case (nil, nil): break
                }
            }
            return fields.joined(separator: ";")
        }.joined(separator: "\n")
        return withDisplayLimitDPI(updated, settings: settings)
    }

    /// Windows' scale for the games with a display of their own, as the core writes it
    /// (`set_display_limit_dpi`, `launch_env.rs`): always the first field of a rule, and
    /// not where a render resolution already sets a DPI.
    public static func withDisplayLimitDPI(_ rules: String, settings: String,
                                    display: () -> (Int, Int)? = MetalRunnerPlanner.mainDisplayPixels) -> String {
        let key = "program_display_limit="
        var lines = rules.components(separatedBy: "\n").compactMap { line -> String? in
            var fields = line.components(separatedBy: ";")
            guard fields.count > 1, fields[1].hasPrefix(appDPI) else { return line }
            fields.remove(at: 1)
            return fields.count > 1 ? fields.joined(separator: ";") : nil
        }
        for line in settings.split(whereSeparator: \.isNewline) where line.hasPrefix(key) {
            let pair = line.dropFirst(key.count).split(separator: ":", maxSplits: 1)
            guard pair.count == 2,
                  let dpi = MetalRunnerPlanner.windowsDPI(forProgramLimit: String(pair[0]), display: display) else { continue }
            let exe = pair[1].trimmingCharacters(in: .whitespaces)
                .replacingOccurrences(of: "%", with: "%25").replacingOccurrences(of: ";", with: "%3B")
            let start = "exe=\(exe);", field = "\(appDPI)\(dpi):\(exe)"
            if let at = lines.firstIndex(where: { $0.lowercased().hasPrefix(start.lowercased()) }) {
                var fields = lines[at].components(separatedBy: ";")
                if !fields.contains(where: { $0.hasPrefix(appDPI) }) {
                    fields.insert(field, at: 1)
                    lines[at] = fields.joined(separator: ";")
                }
            } else {
                // Before the empty line that a final line break leaves.
                lines.insert(start + field, at: lines.last == "" ? lines.count - 1 : lines.count)
            }
        }
        return lines.joined(separator: "\n")
    }

    /// Returns whether the rules file changed.
    @discardableResult
    public static func sync(settingsPath: String, rulesPath: String) -> Bool {
        guard let settings = try? String(contentsOfFile: settingsPath, encoding: .utf8),
              let rules = try? String(contentsOfFile: rulesPath, encoding: .utf8) else { return false }
        let updated = updatedRules(rules, settings: settings)
        guard updated != rules else { return false }
        return (try? updated.write(toFile: rulesPath, atomically: true, encoding: .utf8)) != nil
    }

    /// Looks at the settings file every two seconds for as long as the timer lives.
    public static func start(environment: [String: String]) -> DispatchSourceTimer? {
        guard let settings = environment["DXMT_OVERLAY_CONFIG"], settings.hasPrefix("/"),
              let rules = environment["WINE_COMPATDB_FILE"], rules.hasPrefix("/") else { return nil }
        func modified() -> Date? {
            (try? FileManager.default.attributesOfItem(atPath: settings))?[.modificationDate] as? Date
        }
        var seen = modified()
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "com.exevery.metal.game-settings", qos: .utility))
        timer.schedule(deadline: .now() + 2, repeating: 2, leeway: .milliseconds(500))
        timer.setEventHandler {
            let now = modified()
            guard now != seen else { return }
            seen = now
            sync(settingsPath: settings, rulesPath: rules)
        }
        timer.resume()
        return timer
    }
}
