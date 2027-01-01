client("launcherpatcher.exe")
entry("service")

return {
    id = "rockstar",
    setup = "rockstar",
    name = "Rockstar Games Launcher",
    downloadPage = "https://support.rockstargames.com/articles/4extB4aITvMKdDEZzsFAwE/rockstar-games-launcher-download",
    installer = {
        filename = "Rockstar-Games-Launcher.exe",
    },
    publisher = "Rockstar Games",
}
