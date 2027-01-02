local library,profile_args = ...
local recipe = {
    client={id="epic-games", store="epic-games", prefix="epic-", scheme="com.epicgames.launcher",
        programs={"epicgameslauncher.exe"}, registration="epic-launcher", directChoice=true,
        folders={"Program Files/Epic Games","Program Files (x86)/Epic Games"}},
    store="epic", aliases={"epic","epic-games","epic_games"}, priority=3,
    retina={"EpicGamesLauncher.exe"}, frame={"EpicGamesLauncher.exe"},
    processes={"EpicGamesLauncher.exe","EpicWebHelper.exe"},
    logFolders={"users/*/AppData/Local/EpicGamesLauncher/Saved/Logs"}, reservedSchemes={"epicgames"},
    background={"epicwebhelper.exe","crashreportclient.exe"},
    snapshot={folder="Epic Games", skip="Launcher", submarker=".egstore", subreason="epic_game"},
}
function recipe.matches(id,uri)
        return id~="epic-launcher" and (id:sub(1,5)=="epic-" or uri:find("com.epicgames.launcher://",1,true)==1)
end
function recipe.route(prefer,client)
    return if prefer then "direct" else "uri"
end
function library.is_client(id,path)
    return id=="epic-launcher" or path:match("epicgameslauncher%.exe$")~=nil
end
function library.epic_portal(path)
    return not string.find(path, "/appdata/local/", 1, true)
end
function library.keep_epic(arg, portal, portalFlag)
    return arg~="-opengl" and (portal or not portalFlag)
end
function library.user_client(read)
    return read.user_handler("com.epicgames.launcher","AppData/Local/Epic Games/Launcher/EpicGamesLauncher.exe")
end
function library.user_game_root(read,store)
    if store~="epic-games" then return end
    local client=library.user_client(read)
    local home=client and client:match("^(C:/users/[^/]+/)AppData/")
    if home then return home.."Epic Games/" end
end

-- Protected storage is never a scan root. Only the host may check a game's
-- installation marker, after the recipe has submitted the executable.
function library.install_marker(store,path,userRoot)
    if store~="epic-games" then return end
    if path:sub(1,2):lower()=="c:" then
        if not userRoot then return end
        local folder=path:sub(#userRoot+1):match("^([^/]+)/")
        if folder then return userRoot..folder.."/.egstore" end
    else
        local folder=path:match("^(%a:/Epic/[^/]+)/")
        if folder then return folder.."/.egstore","manifest" end
    end
end

function library.resolve_client(read)
    local active=library.user_client(read)
    if active then return active end
    local function portal(folder)
        local root="C:/"..folder.."/Epic Games/Launcher/"
        return root.."Portal/Binaries/Win64/EpicGamesLauncher.exe",read.directory(root.."Engine/Content/Internationalization")
    end
    local main,complete=portal("Program Files")
    local other,otherComplete=portal("Program Files (x86)")
    if read.file(main) and (complete or not otherComplete) then
        if complete and not otherComplete and read.file(other) then read.remove_incomplete(other) end
        return main
    end
    return if read.file(other) then other else main
end

function library.portal_defaults(path)
    return if library.epic_portal(path:lower()) then profile_args("epic-games") else {}
end
function library.uri_command(uri,path,available)
    if available and uri:lower():find("com.epicgames.launcher://",1,true)==1 then
        local command={path}
        for _,arg in library.portal_defaults(path) do table.insert(command,arg) end
        table.insert(command,uri)
        return command
    end
    return {"start",uri}
end
function recipe.preset(epicPath)
        return {id="epic-launcher",label="Epic Games Launcher",path=epicPath,args=library.portal_defaults(epicPath)}
end
recipe.registry={[3]=[=[
"EOSOVH-Win32-Shipping"=-
"EOSOVH-Win64-Shipping"=-

[HKEY_LOCAL_MACHINE\Software\Epic Games\EOS]
"OverlayPath"=""

[HKEY_LOCAL_MACHINE\Software\Wow6432Node\Epic Games\EOS]
"OverlayPath"=""

]=]}
function recipe.registryExtra(read)
    -- Only the per-user client needs the older WebView2 compositor.
    -- Keep an explicit Wine version and leave an unreadable hive alone.
    local webview=library.user_client(read) and
        read.user_value_present([[Software\Wine\AppDefaults\msedgewebview2.exe]],"Version")==false
    local entries=""
    if webview then entries..=[=[
[HKEY_CURRENT_USER\Software\Wine\AppDefaults\msedgewebview2.exe]
"Version"="win7"

]=] end
    return entries
end
function recipe.target(read,id,key,active)
    if library.is_client(id,key) then return active end
end
function recipe.arguments(id,key,args,cross)
    if not library.is_client(id,key) then return end
    local defaults=profile_args("epic-games")
    local portal=library.epic_portal(key)
    local result={}
    for _,arg in args do
        local flag=arg:lower()
        if library.keep_epic(flag,portal,library.contains(defaults,flag)) then table.insert(result,arg) end
    end
    return result,if portal then defaults else {}
end
recipe.view={
    artworkOrder=1,
    reportsOrder=2,
    identityOrder=2,
    helpersOrder=3,
    helpers={"epicgameslauncher.exe","epicgamesupdater.exe","epicwebhelper.exe","unrealcefsubp.exe"},
    identity={
        {store = "epic", prefix = "epic-", fold = true, dash = true},
    }, reports={
            {store="epic", slugs={"epic-games","epic_games","epic"}, prefix="epic-", catalog=true},
    }, artwork={
        {
            prefix = "epic-",
            catalog = {
                legacyFile = "ProgramData/Epic/EpicGamesLauncher/Data/Catalog/catcache.bin",
                root = "AppData/Local/EpicGamesLauncher/Saved", channel = "webcache", cache = "Cache",
                host = "cdn1.epicgames.com",
                fields = {cover = "DieselGameBoxTall", hero = "DieselGameBox"},
            },
        },
    },
}
local epic="epicgameslauncher.exe"
recipe.runner={
    clients={epic},hidden={"epicwebhelper.exe","unrealcefsubp.exe"},
    filteredClient=epic, omitFlag="-opengl",
}
return recipe
