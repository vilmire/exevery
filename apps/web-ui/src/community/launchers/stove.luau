client("stove.exe")
client("stoveclient.exe")

return {
    id = "stove",
    setup = "stove",
    finish = "webview",
    name = "STOVE",
    downloadPage = "https://store.onstove.com/download",
    installer = {
        filename = "STOVESetup.exe",
    },
    publisher = "Smilegate",
    detect = {
        launcherExe = "STOVE.exe",
        store = "stove",
        id = "stove-sgup-{codeLower}",
        hive = "user",
        key = "Software\\SGUP\\apps",
        label = "GameTitle",
        folder = "GamePath",
        exe = "ExeName",
        exeInFolder = true,
        code = "key",
        launch = {
            uri = "sgup://run/{code}",
        },
    },
}
