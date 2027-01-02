client("nexonplug.exe")
language("ko")
entry("web")

return {
    id = "nexon-plug",
    setup = "nexon",
    name = "Nexon Plug",
    downloadPage = "https://platform.nexon.com/nexonplug/html/pop_plug_agreement.html",
    locale = "ko_KR.UTF-8",
    startsFromWebsite = true,
    appVcruntimePrograms = {"NexonPlug.exe"},
    installer = {
        filename = "NexonPlug.exe",
    },
    publisher = "NEXON",
    detect = {
        launcherExe = "NexonPlug.exe",
        store = "nexon",
        id = "nexon-{code}",
        hive = "system",
        key = "Software\\Wow6432Node\\Nexon",
        folder = "RootPath",
        exe = "Executable",
        uninstallClient = "NeopleLauncher.exe",
        code = {
            uninstallArgument = "-game:",
        },
        launch = "openLauncher",
        storeAppId = true,
    },
}
