-- Battle.net. The rules are explained in exevery-core/src/install_recipe.rs.
-- Register the Start menu entry. The updater starts the versioned client.
client("Battle.net Launcher.exe")
format("exe")
place("Program Files (x86)/Battle.net")
remove("Program Files (x86)/Battle.net")
install.download_page("Battle.net-Setup.exe", "https://download.battle.net/desktop")

-- No search for a proxy, which delays its first connection, and no crash dialog.
on.install_started(function()
    local internet = "HKCU/Software/Microsoft/Windows/CurrentVersion/Internet Settings"
    registry_value(internet, "AutoDetect", "REG_DWORD", "0")
    registry_value(internet .. "/Connections", "DefaultConnectionSettings", "REG_BINARY", "460000000100000001000000000000000000000000000000000000000000000000000000")
    local debugger = "HKLM/Software/Microsoft/Windows NT/CurrentVersion/AeDebug"
    registry_value(debugger, "Auto", "REG_SZ", "1")
    registry_value(debugger, "Debugger", "REG_SZ", "false")
end)

on.installer_selected("exe", function()
    arguments("--installpath={place}")
    locale_argument("--lang={locale}")
    locale("en-GB", "enGB")
    locale("en", "enUS")
    locale("es-ES", "esES")
    locale("es", "esMX")
    locale("pt", "ptBR")
    locale("de", "deDE")
    locale("fr", "frFR")
    locale("it", "itIT")
    locale("pl", "plPL")
    locale("ru", "ruRU")
    locale("ko", "koKR")
    locale("ja", "jaJP")
    locale("zh-TW", "zhTW")
    locale("zh-HK", "zhTW")
    locale("zh-Hant", "zhTW")
    locale("zh", "zhCN")
end)

-- Setup can hand off to Agent. Decide only after setup exits. An exit
-- code alone cannot establish that the launcher is present.
complete("client")
waits_for("Battle.net-Setup*.exe")
waits_for("ProgramData/Battle.net/**Agent.exe")
outcome("if event.clientsPresent and (event.clientChanged or event.hostExitCode == 0) then return 'finish' end if event.matchingPrograms then return 'wait' end return 'fail'")
end_session("true")

on.before_launch(function()
    launch("--disable-gpu-compositing", "--from-launcher", "--in-process-gpu", "--use-gl=angle", "--use-angle=swiftshader")
    link("battlenet://", "--exec=launch {rest}")
end)
