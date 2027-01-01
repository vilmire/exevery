return {
    summaries = {
        ["en"] = "Blizzard Battle.net desktop app.",
        ["ko"] = "Blizzard 게임 실행을 위한 데스크톱 앱입니다.",
        ["ja"] = "Blizzard Battle.net デスクトップアプリ。",
        ["zh-Hans"] = "暴雪战网桌面客户端。",
        ["zh-Hant"] = "暴雪 Battle.net 桌面應用程式。",
        ["de"] = "Blizzard Battle.net Desktop-App.",
        ["fr"] = "Application de bureau Blizzard Battle.net.",
        ["es"] = "Aplicación de escritorio de Blizzard Battle.net.",
        ["pt-BR"] = "Aplicativo para desktop Blizzard Battle.net.",
        ["ru"] = "Настольное приложение Blizzard Battle.net.",
    },
    name = "Battle.net",
    steps = {
        {"installer_window", "autoUpdate", false},
        {"installed", "clientReady", false},
        {"launcher_first_run", "login", false},
    },
    openAfterSetup = true,
    aliases = {"blizzard"},
    certificate = {hostname = "localbattle.net", port = 22885},
}
