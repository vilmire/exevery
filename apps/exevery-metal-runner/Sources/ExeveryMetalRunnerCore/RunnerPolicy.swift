// Generated from runner_policy.luau with cargo run --example runner-policy.
import Foundation

enum RunnerPolicy {
    private static let selected: Data? = ProcessInfo.processInfo.environment["EXEVERY_LAUNCHER_RULES"]?.data(using: .utf8)

    private static func rule<T>(_ name: String, _ fallback: T) -> T {
        guard let selected, selected.count < 65536,
              let rules = try? JSONSerialization.jsonObject(with: selected) as? [String: Any],
              let value = rules[name] as? T else { return fallback }
        return value
    }
    static let background = rule("background", ["steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe","blizzarderror.exe"])
    static let clients = rule("clients", ["steam.exe","battle.net.exe","battle.net launcher.exe","epicgameslauncher.exe","setup.exe"])
    static let contentDirectories = rule("contentDirectories", ["/steamapps/common/","/games/"])
    static let delayedHelper = rule("delayedHelper", "agent.exe")
    static let filteredClient = rule("filteredClient", "epicgameslauncher.exe")
    static let gameHelper = rule("gameHelper", "steamwebhelper.exe")
    static let handoffClient = rule("handoffClient", "battle.net.exe")
    static let handoffPrefix = rule("handoffPrefix", "--exec=launch ")
    static let hidden = rule("hidden", ["steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe","blizzarderror.exe","agent.exe","steamwebhelper.exe","gameoverlayui.exe","gameoverlayui64.exe","epicwebhelper.exe","unrealcefsubp.exe"])
    static let keepClient = rule("keepClient", "steam.exe")
    static let libraryPrefix = rule("libraryPrefix", "steamapps/common/")
    static let libraryRoot = rule("libraryRoot", "C:/Program Files (x86)/Steam/")
    static let logFolder = rule("logFolder", "AppData/Local/Battle.net/Logs")
    static let logPrefix = rule("logPrefix", "battle.net-")
    static let logSuffix = rule("logSuffix", ".log")
    static let omitFlag = rule("omitFlag", "-opengl")
    static let readyMarker = rule("readyMarker", "GameController initialization complete")
    static let removeEnvironment = rule("removeEnvironment", ["SteamDeck","SteamOS"])
    static let restartClient = rule("restartClient", "steam.exe")
    static let shimDirectory = rule("shimDirectory", "bin/cef/cef.win64")
    static let shimRoot = rule("shimRoot", "drive_c/Program Files (x86)/Steam")
    static let shimSource = rule("shimSource", "compat/steam-cef/dwmapi.dll")
    static let startedGroup = rule("startedGroup", "[GameLaunchController]")
    static let startedMarkers = rule("startedMarkers", ["LaunchBinary:","Pre-existing game session detected"])
    static let throttleAfter = rule("throttleAfter", 25)
    static let updateEnd = rule("updateEnd", "Shutdown")
    static let updateLog = rule("updateLog", "drive_c/Program Files (x86)/Steam/logs/bootstrap_log.txt")
    static let updateMarkers = rule("updateMarkers", ["Committing NTFS transaction","Update complete","업데이트 완료","Found pending update"])
}
