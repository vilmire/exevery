-- Public identities must agree with the registration. Never use the display
-- name or a path as a public key.
local finish = [[(?![\s\S])]]
local appID = "([1-9][0-9]{0,9})"
return {
    helpers = {
        "steam.exe", "steamwebhelper.exe", "steamservice.exe",
        "steamerrorreporter.exe", "steamerrorreporter64.exe", "gameoverlayui.exe",
        "gameoverlayui64.exe", "battle.net.exe", "battle.net launcher.exe",
        "agent.exe", "blizzarderror.exe", "epicgameslauncher.exe",
        "epicgamesupdater.exe", "epicwebhelper.exe", "unrealcefsubp.exe",
        "chrome.exe", "chrome_proxy.exe", "chrome_pwa_launcher.exe",
        "elevation_service.exe", "software_reporter_tool.exe", "explorer.exe",
        "winecfg.exe", "regedit.exe", "cmd.exe",
        "taskmgr.exe", "services.exe", "winedevice.exe",
        "plugplay.exe", "svchost.exe", "rpcss.exe",
        "conhost.exe",
    },
    -- Only reviewed identifiers are eligible for opt-in reporting.
    skipProgramIcons = {"purplelauncher.exe"},
    reporting = {
        products = {
            {key="product:b8b16400c978435c8232fe203d4bb525", store="windows", id="dnf", title="던전앤파이터"},
            {key="product:627e2e1fe3219367eba30348f8d00ffc", store="windows", id="lost-ark", title="로스트아크"},
            {key="binary:22313dd9f8f4d0cf850c3d1b17c5ea7d", store="windows", id="black-desert", title="검은사막"},
            {key="product:75445a5c05b0937f08393c889ca1f671", store="battlenet", id="fen", title="디아블로 IV"},
            {key="product:b2b0a2faf4b2f365f2146599df2c590d", store="battlenet", id="pro", title="오버워치 2"},
        },
        stores = {
            {store="battlenet", slugs={"battlenet","battle.net"}, prefix="bnet-", installedCode=true},
            {store="epic", slugs={"epic-games","epic_games","epic"}, prefix="epic-", catalog=true},
            {store="gog", slugs={"gog","gog-galaxy"}, prefix="gog-",
                manifest={prefix="goggame-", suffix=".info", id="gameId", tasks="playTasks", primary="isPrimary", path="path"},
                uri="^goggalaxy://launch/"..appID.."/?$"},
            {store="ubisoft", slugs={"ubisoft","ubisoft-connect","uplay"}, prefix="ubisoft-",
                registry={marker="Ubisoft", roots={"software/ubisoft/launcher/installs/","software/wow6432node/ubisoft/launcher/installs/"},
                    folder="installdir"},
                uri="^uplay://launch/"..appID.."(?:/[0-9]+)?/?$"},
        },
    },
    identities = {
        {store = "steam", registration = "^steam-(?:app-)?" .. appID .. finish,
            uri = "^steam://(?:rungameid|run)/" .. appID .. "(?:[/?]|" .. finish .. ")"},
        {store = "epic", prefix = "epic-", fold = true, dash = true},
        {store = "battlenet", prefix = "bnet-", fold = true, lowercaseKey = true},
        {store = "gog", prefix = "gog-"},
        {store = "ea", prefix = "ea-"},
    },
    clientCache = {
        prefix = "steam-",
        macClient = "Library/Application Support/Steam",
        clients = {"Program Files (x86)/Steam", "Program Files/Steam"},
        cache = "appcache/librarycache",
        fields = {
            cover = {"library_600x900_2x.jpg", "library_600x900.jpg", "library_capsule_2x.jpg", "library_capsule.jpg"},
            hero = {"library_hero_2x.jpg", "library_hero.jpg"},
            logo = {"logo_2x.png", "logo.png"},
        },
    },
    artwork = {
        {
            prefix = "epic-",
            catalog = {
                legacyFile = "ProgramData/Epic/EpicGamesLauncher/Data/Catalog/catcache.bin",
                root = "AppData/Local/EpicGamesLauncher/Saved", channel = "webcache", cache = "Cache",
                host = "cdn1.epicgames.com",
                fields = {cover = "DieselGameBoxTall", hero = "DieselGameBox"},
            },
        },
        {
            prefix = "hoyoplay-",
            web = {
                channels = "AppData/Roaming/Cognosphere/HYP", root = "fedata",
                responses = "Service Worker/CacheStorage", cache = "Cache/Cache_Data",
                endpoint = "/getAllGameBasicInfo", list = "game_info_list",
                id = {"game", "biz"}, separator = "_", images = "backgrounds",
                fields = {hero = "background", video = "video"}, url = "url",
            },
        },
        {
            prefix = "gog-",
            folders = {
                root = "ProgramData/GOG.com/Galaxy/webcache", subfolder = "gog",
                fields = {cover = "_glx_vertical_cover", hero = "_glx_bg_"},
            },
        },
    },
}
