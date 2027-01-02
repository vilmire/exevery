local library,profile_args = ...
local recipe = {
    client={id="steam", store="steam", prefix="steam-", scheme="steam", programs={"steam.exe"},
        registration="steam-launcher", clientLaunch=true, repair=true, deferred=true,
        folders={"Program Files (x86)/Steam/steamapps/common","Program Files (x86)/Steam"},
        paths={"Program Files (x86)/Steam/steam.exe"}},
    store="steam", aliases={"steam"}, priority=2, retinaPriority=1,
    retina={"steam.exe","steamwebhelper.exe"}, frame={"steam.exe","steamwebhelper.exe"},
    processes={"steam.exe","steamwebhelper.exe"}, crashReports={"steam"},
    logFolders={"Program Files (x86)/Steam/logs"},
    background={"steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe"},
    excludedInstances={"steam.default"}, bridges={"c:/windows/system32/steam.exe"},
    snapshot={reason="steam_library"},
}
function library.process_key(exe,id)
    if exe:lower()=="steam.exe" and id and id>0 then return "steam:"..id end
end
local common = "steamapps/common/"
local roots={"drive_c/Program Files (x86)/Steam","drive_c/Program Files/Steam"}
function library.directories(kind)
    if kind=="installed" then return {roots[1].."/"..common,roots[2].."/"..common} end
    if kind=="indexes" then
        return {roots[1].."/steamapps/libraryfolders.vdf",roots[1].."/config/libraryfolders.vdf",roots[2].."/steamapps/libraryfolders.vdf"}
    end
    if kind=="snapshot" then return {roots[2],roots[1],"drive_c/Steam"} end
    if kind=="payload" then return {"steamapps/common","steamapps/downloading"} end
    if kind=="nested" then return {common,"games/"..common,"Steam/"..common,"SteamLibrary/"..common} end
    return {"SteamLibrary/"..common,"Steam/"..common,"Steam/games/"..common,"games/"..common,
        "Games/"..common,"Games/Steam/"..common,common}
end
local switches = {["-applaunch"]=1, ["-no-cef-sandbox"]=0}
recipe.switches=switches
recipe.common=common
recipe.indexField="path"
function library.index_paths(data,content)
    local paths={}
    for line in data:gmatch("[^\r\n]+") do
        local value=line:match('^%s*"path"%s*(.-)%s*$')
        if value then
            value=value:gsub('^"+',''):gsub('"+$',''):gsub("\\\\","\\")
            if content then value=value:gsub("[\\/]+$","").."/steamapps" end
            table.insert(paths,value)
        end
    end
    return paths
end
function library.common_name(name)
    return name:lower()=="common"
end
function library.common_root(path)
    local _,last=path:lower():find("/"..common,1,true)
    if last then return path:sub(1,last-1) end
end
function library.relative_game(path)
    if path:lower():sub(1,#common)==common then return path:sub(#common+1) end
end
function library.install_folder(id,path)
    if not id:match("^steam%-%d+$") then return end
    local _,last=path:lower():find("/"..common,1,true)
    local slash=last and path:find("/",last+1,true)
    if slash then return path:sub(1,slash-1) end
end
function library.installed_client(read,id,uri)
    if not library.uses_client(id,uri) then return end
    for _,folder in {"Program Files (x86)","Program Files"} do
        local path="C:/"..folder.."/Steam/steam.exe"
        if read.file(path) then return path end
    end
end
function recipe.matches(id,uri)
        return id~="steam-launcher" and (id:sub(1,6)=="steam-" or uri:sub(1,8)=="steam://")
end
function recipe.route(prefer,client)
    return if client then "client" else "uri"
end
function library.client_arguments(args)
    local result={}
    local skip=false
    for _,arg in args do
        local flag=arg:match("^%s*(.-)%s*$"):lower()
        if flag=="" then continue end
        if skip then skip=false
        elseif switches[flag]==1 then skip=true
        elseif switches[flag]==nil then table.insert(result,arg) end
    end
    return result
end
function library.uses_client(id,uri)
    return library.matches(id,uri,"steam")
end
function library.game_id(id,uri,app)
    if not library.uses_client(id,uri) then return nil end
    local function numeric(s)
        if s then return s:match("^%s*(%d+)%s*$") end
    end
    return numeric(app) or numeric(uri:match("^steam://rungameid/([^/?]+)"))
        or numeric(uri:match("^steam://run/([^/?]+)")) or numeric(id:match("^steam%-(.+)$")) or nil
end
function library.game_environment(reg,uri,id)
    if not library.uses_client(reg,uri) then return {} end
    return {SteamAppId=id,SteamGameId=id}
end
function library.identity(uri)
    local lower=uri:lower()
    local app=lower:match("^steam://rungameid/(%d+)[/?]") or lower:match("^steam://rungameid/(%d+)$")
        or lower:match("^steam://run/(%d+)[/?]") or lower:match("^steam://run/(%d+)$")
    if app and #app<=10 then return app,"steam:"..app end
    return nil,uri
end
function library.repair(id,path)
    if id~="steam-launcher" then return nil end
    if path:find("/shared/primary-asset/",1,true) or not path:lower():match("steam%.exe$") then
        local preset=library.preset("steam")
        return preset.path,preset.args
    end
end
function library.protected(id)
    return id=="steam-launcher"
end
function recipe.preset()
        return {id="steam-launcher",label="Steam",path="C:/Program Files (x86)/Steam/steam.exe",args={"-no-cef-sandbox"}}
end
function library.client_command(client, id)
    return {client, "-no-cef-sandbox", "-applaunch", id}
end
function library.keep_steam(arg)
    return arg~="-cef-disable-gpu" and arg~="-noreactlogin"
end
function library.bridge(path)
    local p=path:lower():gsub("\\","/")
    return p:match("/windows/system32/steam%.exe$")~=nil or p:match("/windows/syswow64/steam%.exe$")~=nil
end
recipe.registry={
    [2]=[=[
[HKEY_CURRENT_USER\Software\Valve\Steam]
"GPUAccelWebViewsV3"=dword:00000001
"SmoothScrollWebViews"=dword:00000000

[HKEY_CURRENT_USER\Software\Wine\DllOverrides]
"*vulkandriverquery.exe"=""
"*vulkandriverquery64.exe"=""
"gameoverlayrenderer"=-
"gameoverlayrenderer64"=-
]=],
    [4]=[=[
[HKEY_CURRENT_USER\Software\Wine\AppDefaults\steam.exe\DllOverrides]
"gameoverlayrenderer"=-
"gameoverlayrenderer64"=-
"*vulkandriverquery.exe"=""
"*vulkandriverquery64.exe"=""

[HKEY_CURRENT_USER\Software\Wine\AppDefaults\steamwebhelper.exe\DllOverrides]
"dwrite"="b"
"vulkan-1"="n,b"

]=],
}
function recipe.arguments(id,key,args,cross)
    local steam=id=="steam-launcher" or (key:match("steam%.exe$") and not library.bridge(key))
    if not steam then return end
    local result={}
    for _,arg in args do
        if library.keep_steam(arg:lower()) then table.insert(result,arg) end
    end
    return result,{"-no-cef-sandbox"}
end
local finish = [[(?![\s\S])]]
local appID = "([1-9][0-9]{0,9})"
recipe.view={
    identityOrder=1,
    helpersOrder=1,
    helpers={
        "steam.exe", "steamwebhelper.exe", "steamservice.exe",
        "steamerrorreporter.exe", "steamerrorreporter64.exe", "gameoverlayui.exe",
        "gameoverlayui64.exe",
    },
    identity={
        {store = "steam", registration = "^steam-(?:app-)?" .. appID .. finish,
            uri = "^steam://(?:rungameid|run)/" .. appID .. "(?:[/?]|" .. finish .. ")"},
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
}
local steam="steam.exe"
local root="drive_c/Program Files (x86)/Steam"
local browser="steamwebhelper.exe"
recipe.runner={
    clients={steam},background={"steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe"},
    hidden={browser,"gameoverlayui.exe","gameoverlayui64.exe"},gameHelper=browser,
    contentDirectories={"/steamapps/common/"},
    removeEnvironment={"SteamDeck","SteamOS"},
    keepClient=steam, libraryPrefix="steamapps/common/", libraryRoot="C:/Program Files (x86)/Steam/",
    shimRoot=root, shimDirectory="bin/cef/cef.win64", shimSource="compat/steam-cef/dwmapi.dll",
    restartClient=steam, updateLog=root.."/logs/bootstrap_log.txt",
    updateEnd="Shutdown", updateMarkers={"Committing NTFS transaction","Update complete","업데이트 완료","Found pending update"},
}
return recipe
