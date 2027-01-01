-- The standalone runner has no interpreter. Export immutable defaults for
-- bootstrap launches, installer monitoring and live process supervision.
local steam="steam.exe"
local root="drive_c/Program Files (x86)/Steam"
local agent="agent.exe"
local browser="steamwebhelper.exe"
local epic="epicgameslauncher.exe"
local battle="battle.net.exe"
local idle={"steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe","blizzarderror.exe"}
local hidden=table.clone(idle)
for _,exe in {agent,browser,"gameoverlayui.exe","gameoverlayui64.exe","epicwebhelper.exe","unrealcefsubp.exe"} do
    table.insert(hidden,exe)
end
return {
    clients={steam,battle,"battle.net launcher.exe",epic,"setup.exe"},
    contentDirectories={"/steamapps/common/","/games/"},
    background=idle, hidden=hidden, gameHelper=browser, delayedHelper=agent, throttleAfter=25,
    removeEnvironment={"SteamDeck","SteamOS"},
    filteredClient=epic, omitFlag="-opengl",
    keepClient=steam, libraryPrefix="steamapps/common/", libraryRoot="C:/Program Files (x86)/Steam/",
    shimRoot=root, shimDirectory="bin/cef/cef.win64", shimSource="compat/steam-cef/dwmapi.dll",
    restartClient=steam, updateLog=root.."/logs/bootstrap_log.txt",
    updateEnd="Shutdown", updateMarkers={"Committing NTFS transaction","Update complete","업데이트 완료","Found pending update"},
    handoffClient=battle, handoffPrefix="--exec=launch ",
    logFolder="AppData/Local/Battle.net/Logs", logPrefix="battle.net-", logSuffix=".log",
    readyMarker="GameController initialization complete", startedGroup="[GameLaunchController]",
    startedMarkers={"LaunchBinary:","Pre-existing game session detected"},
}
