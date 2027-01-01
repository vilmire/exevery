// Generated from runner_policy.luau with cargo run --example runner-policy.
enum RunnerPolicy {
    static let background = ["steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe","blizzarderror.exe"]
    static let clients = ["steam.exe","battle.net.exe","battle.net launcher.exe","epicgameslauncher.exe","setup.exe"]
    static let contentDirectories = ["/steamapps/common/","/games/"]
    static let delayedHelper = "agent.exe"
    static let filteredClient = "epicgameslauncher.exe"
    static let gameHelper = "steamwebhelper.exe"
    static let handoffClient = "battle.net.exe"
    static let handoffPrefix = "--exec=launch "
    static let hidden = ["steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe","blizzarderror.exe","agent.exe","steamwebhelper.exe","gameoverlayui.exe","gameoverlayui64.exe","epicwebhelper.exe","unrealcefsubp.exe"]
    static let keepClient = "steam.exe"
    static let libraryPrefix = "steamapps/common/"
    static let libraryRoot = "C:/Program Files (x86)/Steam/"
    static let logFolder = "AppData/Local/Battle.net/Logs"
    static let logPrefix = "battle.net-"
    static let logSuffix = ".log"
    static let omitFlag = "-opengl"
    static let readyMarker = "GameController initialization complete"
    static let removeEnvironment = ["SteamDeck","SteamOS"]
    static let restartClient = "steam.exe"
    static let shimDirectory = "bin/cef/cef.win64"
    static let shimRoot = "drive_c/Program Files (x86)/Steam"
    static let shimSource = "compat/steam-cef/dwmapi.dll"
    static let startedGroup = "[GameLaunchController]"
    static let startedMarkers = ["LaunchBinary:","Pre-existing game session detected"]
    static let throttleAfter = 25
    static let updateEnd = "Shutdown"
    static let updateLog = "drive_c/Program Files (x86)/Steam/logs/bootstrap_log.txt"
    static let updateMarkers = ["Committing NTFS transaction","Update complete","업데이트 완료","Found pending update"]
}
