-- Only the bundled library can request readers. Each reader is bound to the
-- current environment and validates installed files before returning records.
local library = {}
local profile_args = ...
local battlePath = "C:/Program Files (x86)/Battle.net/Battle.net.exe"
local aliases = {steam=true, battlenet=true, ["battle.net"]=true, epic=true, ["epic-games"]=true,
    epic_games=true, gog=true, ["gog-galaxy"]=true, ea=true, ["ea-app"]=true, origin=true,
    ubisoft=true, ["ubisoft-connect"]=true, uplay=true}
function library.store_identifiers()
    return table.clone(aliases)
end

function library.store_identifier(id)
    return aliases[id] == true
end

function library.processes(kind)
    if kind=="retina" then
        return {"steam.exe","steamwebhelper.exe","Battle.net.exe","Battle.net Launcher.exe","BlizzardError.exe","EpicGamesLauncher.exe"}
    elseif kind=="frame" then
        return {"Battle.net.exe","Battle.net Launcher.exe","steam.exe","steamwebhelper.exe","EpicGamesLauncher.exe"}
    end
    return {"Battle.net.exe","Battle.net Launcher.exe","Agent.exe","steam.exe","steamwebhelper.exe","EpicGamesLauncher.exe","EpicWebHelper.exe"}
end

function library.process_key(exe,id)
    if exe:lower()=="steam.exe" and id and id>0 then return "steam:"..id end
end

function library.start_first(program)
    return program=="battle.net.exe" or program=="battle.net launcher.exe" or program=="steam.exe" or program=="epicgameslauncher.exe"
end

local stores={"steam","epic","battlenet","ea","gog","purple","hoyoplay","stove","nexon"}
function library.reserved_store(id)
    return table.find(stores,id)~=nil
end
function library.reserved_prefix(id)
    if id:sub(1,5)=="bnet-" then return true end
    for _,store in stores do
        if id:sub(1,#store+1)==store.."-" then return true end
    end
    return false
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
-- Trusted host declarations. The native shell and web UI use a build-time
-- projection of these same rules. A saved scan can only select a namespace.
local clients = {
    {id="steam", store="steam", prefix="steam-", scheme="steam", programs={"steam.exe"},
        registration="steam-launcher", clientLaunch=true, repair=true, deferred=true,
        folders={"Program Files (x86)/Steam/steamapps/common","Program Files (x86)/Steam"},
        paths={"Program Files (x86)/Steam/steam.exe"}},
    {id="epic-games", store="epic-games", prefix="epic-", scheme="com.epicgames.launcher",
        programs={"epicgameslauncher.exe"}, registration="epic-launcher", directChoice=true,
        folders={"Program Files/Epic Games","Program Files (x86)/Epic Games"}},
    {id="battlenet", store="battlenet", prefix="bnet-", scheme="battlenet",
        programs={"battle.net.exe","battle.net launcher.exe"}, registration="battlenet-launcher",
        folders={"Program Files (x86)"},
        paths={"Program Files (x86)/Battle.net/Battle.net.exe","Program Files (x86)/Battle.net/Battle.net Launcher.exe"}},
    {id="ea-app", store="ea", prefix="ea-", scheme="origin2", programs={"ealauncher.exe","eadesktop.exe"}},
    {id="gog-galaxy", store="gog", prefix="gog-", scheme="goggalaxy", programs={"galaxyclient.exe"}},
    {id="purple", store="purple", prefix="purple-", scheme="nc-purple", programs={"purplelauncher.exe","purple.exe"}},
    {id="hoyoplay", store="hoyoplay", prefix="hoyoplay-", scheme="hyp", programs={"launcher.exe"}},
    {id="ubisoft-connect", store="ubisoft", prefix="ubisoft-", scheme="uplay", programs={"ubisoftconnect.exe","upc.exe","uplay.exe"}},
    {id="riot-client", store="riot", prefix="riot-", scheme="riotclient", programs={"riotclientservices.exe"}},
}

local switches = {["-applaunch"]=1, ["-no-cef-sandbox"]=0}
function library.host_policy()
    return {
        clients=clients,
        windows={"msedgewebview2.exe","ealauncher.exe","eadesktop.exe","galaxyclient.exe",
            "galaxyclient helper.exe","purplelauncher.exe","purple.exe","hyp.exe"},
        dpiUnaware={"NexonPlug.exe"},
        crashReports={"Battle.net","steam"},
        accountFolders={"AppData/Local/Battle.net/Account","AppData/Local/Battle.net/BrowserCaches"},
        logFolders={
            "users/*/AppData/Local/Battle.net/Logs",
            "ProgramData/Battle.net/Agent/Logs",
            "ProgramData/Battle.net/Agent/*/Logs",
            "ProgramData/Battle.net/Setup/*/Logs",
            "Program Files (x86)/Steam/logs",
            "users/*/AppData/Local/EpicGamesLauncher/Saved/Logs",
        },
        reservedSchemes={"epicgames"},
    }
end

function library.shell_policy()
    local repairs={}
    for _,client in clients do
        if client.repair then
            local preset=library.preset(client.id)
            repairs[preset.id]={path=preset.path, args=preset.args, program=client.programs[1]}
        end
    end
    return {
        clients=clients, repairs=repairs, switches=switches, ownsArgs={"battle.net.exe"},
        siblings={["battle.net launcher.exe"]="Battle.net.exe"},
        background={"steamservice.exe","steamerrorreporter.exe","steamerrorreporter64.exe",
            "epicwebhelper.exe","crashreportclient.exe","blizzarderror.exe"},
        excludedInstances={"steam.default","battlenet.default"},
        bridges={"c:/windows/system32/steam.exe"},
        common=common, installed=library.directories("installed"), indexes=library.directories("indexes"),
        search=library.directories("external"), indexField="path",
        reservedSchemes=library.host_policy().reservedSchemes,
    }
end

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
function library.snapshot_rules()
    return {reason="steam_library", marker=".build.info", marker_reason="blizzard_game",
        folder="Epic Games", skip="Launcher", submarker=".egstore", subreason="epic_game"}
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

function library.artwork(read,store,id,folder,icon)
    local art={}
    if store=="purple" and icon and icon:find("/AppData/Local/Purple/Icons/",1,true) then
        art.icon=icon
    elseif store=="gog" and id and id:match("^%d+$") then
        for _,user in read.list("C:/ProgramData/GOG.com/Galaxy/webcache") do
            for _,file in read.list(user.."/gog/"..id) do
                if file:find("_glx_vertical_cover",1,true) then art.cover=file
                elseif file:find("_glx_bg_",1,true) then art.hero=file end
            end
        end
    end
    if folder and not art.icon then
        local single
        for _,file in read.list(folder) do
            if not file:lower():match("%.ico$") then continue end
            if single then single=nil break end
            single=file
        end
        art.icon=single
    end
    return art
end

function library.installed_client(read,id,uri)
    if not library.uses_client(id,uri) then return end
    for _,folder in {"Program Files (x86)","Program Files"} do
        local path="C:/"..folder.."/Steam/steam.exe"
        if read.file(path) then return path end
    end
end

-- Interpret local declarative rules as data. Commands from a registry
-- record supply identifiers only, never arguments for an executable.
local function first_program(command)
    local text=command:gsub('^%s*"?','')
    local _,last=text:lower():find(".exe",1,true)
    if last and (last==#text or text:sub(last+1,last+1):match('[ "]')) then
        return text:sub(1,last)
    end
end

function library.registry_games(read,rule,client)
    local template=type(rule.launch)=="table" and rule.launch.uri
    local function launcher(path)
        return path and path:match("[^/\\]+$") and path:match("[^/\\]+$"):lower()==rule.launcherExe:lower()
    end
    if template then client=read.owner(template:match("^([^:]+):")) end
    if not launcher(client) or not read.size(client) then return {} end
    local lookup={}
    local argument=type(rule.code)=="table" and rule.code.uninstallArgument
    if argument then
        for _,entry in read.rows("system",{
            [[Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall]],
            [[Software\Microsoft\Windows\CurrentVersion\Uninstall]]
        },{command="UninstallString",title="DisplayName"}) do
            lookup[entry.name:lower()]=entry
        end
    end
    local fields={folder=rule.folder,exe=rule.exe}
    if type(rule.label)=="string" then fields.title=rule.label end
    local games,seen={},{}
    for _,row in read.rows(rule.hive,{rule.key},fields) do
        if not row.folder or not row.exe then continue end
        local entry=lookup[row.name:lower()]
        local code=row.name
        if argument then
            local command=entry and entry.command
            if not command then continue end
            local _,last=command:lower():find(" "..argument:lower(),1,true)
            code=last and command:sub(last+1):match("^[%w_%-]+")
        end
        if not code or #code>96 or not code:match("^[%w_%-]+$") then continue end
        local title=row.title
        if not fields.title then title=(entry and entry.title) or row.name end
        if not title then continue end
        local folder=row.folder:gsub("\\","/"):gsub("/+$","")
        local path=row.exe:gsub("\\","/")
        if rule.exeInFolder then
            local exe=first_program(path)
            if not exe then continue end
            path=folder.."/"..exe
        end
        if launcher(path) or (read.size(path) or 0)==0 then continue end
        local id=rule.id:gsub("{codeLower}",code:lower()):gsub("{code}",code)
        if seen[id] then continue end
        seen[id]=true
        table.insert(games,{id=id,label=title,store=rule.store,install_dir=folder,
            path=if template then path else client,
            launch_uri=if template then template:gsub("{code}",code) else nil,
            store_app_id=if rule.storeAppId then code else nil})
    end
    return games
end

-- A registration may name only the client. Include the executable folders
-- recorded by the launcher when choosing per-game driver settings.
function library.extra_game_folders(read)
    local data=read.bytes("C:/ProgramData/Battle.net/Agent/product.db")
    local folders={}
    if not data then return folders end
    local fields=read.fields
    for _,entry in fields(data,1) do
        local uid=fields(entry,1)[1]
        local code=fields(entry,2)[1]
        local settings=fields(entry,3)[1]
        local dir=settings and fields(settings,1)[1]
        if not uid or not dir or not code or code=="" or not utf8.len(dir) then continue end
        uid=uid:lower()
        if uid~="agent" and uid~="battle.net" and uid~="bts" then table.insert(folders,dir) end
    end
    return folders
end

local programs = {pro="Pro", hsb="WTCG", wtcg="WTCG", fen="Fen", fenris="Fen", hero="Hero", wow="WoW"}
function library.program(code)
    return programs[string.lower(code)] or string.upper(code)
end
function library.folder_argument(store,folder)
    if store=="gog" then return "/path="..folder:gsub("/","\\") end
end
function library.matches(id,uri,store)
    if store=="steam" then
        return id~="steam-launcher" and (id:sub(1,6)=="steam-" or uri:sub(1,8)=="steam://")
    elseif store=="epic" then
        return id~="epic-launcher" and (id:sub(1,5)=="epic-" or uri:find("com.epicgames.launcher://",1,true)==1)
    end
    return false
end
function library.route(id,uri,prefer,exists,client)
    if library.matches(id,uri,"steam") then
        if client then return "client" end
    elseif library.matches(id,uri,"epic") then
        if prefer then return "direct" end
    elseif prefer or (prefer==nil and exists) then return "direct" end
    return "uri"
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
function library.store_game(id,uri)
    return library.uses_client(id,uri) or library.matches(id,uri,"epic")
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
function library.is_client(id,path)
    return id=="epic-launcher" or path:match("epicgameslauncher%.exe$")~=nil
end
function library.identity(uri)
    local lower=uri:lower()
    local app=lower:match("^steam://rungameid/(%d+)[/?]") or lower:match("^steam://rungameid/(%d+)$")
        or lower:match("^steam://run/(%d+)[/?]") or lower:match("^steam://run/(%d+)$")
    if app and #app<=10 then return app,"steam:"..app end
    return nil,uri
end
function library.is_preset(id)
    for _,client in clients do
        if client.registration and client.registration==id then return true end
    end
    return false
end
function library.repair(id,path)
    if id~="steam-launcher" then return nil end
    if path:find("/shared/primary-asset/",1,true) or not path:lower():match("steam%.exe$") then
        local preset=library.preset("steam")
        return preset.path,preset.args
    end
end

-- Applied only to the named programs. Preserve an explicit user version.
function library.registry(read)
    -- Only the per-user client needs the older WebView2 compositor.
    -- Keep an explicit Wine version and leave an unreadable hive alone.
    local webview=library.user_client(read) and
        read.user_value_present([[Software\Wine\AppDefaults\msedgewebview2.exe]],"Version")==false
    local entries=[=[
[HKEY_CURRENT_USER\Software\Wine\AppDefaults\Battle.net.exe]
"LargeAddressAware"=dword:00000001

[HKEY_CURRENT_USER\Software\Valve\Steam]
"GPUAccelWebViewsV3"=dword:00000001
"SmoothScrollWebViews"=dword:00000000

[HKEY_CURRENT_USER\Software\Wine\DllOverrides]
"*vulkandriverquery.exe"=""
"*vulkandriverquery64.exe"=""
"gameoverlayrenderer"=-
"gameoverlayrenderer64"=-
"EOSOVH-Win32-Shipping"=-
"EOSOVH-Win64-Shipping"=-

[HKEY_LOCAL_MACHINE\Software\Epic Games\EOS]
"OverlayPath"=""

[HKEY_LOCAL_MACHINE\Software\Wow6432Node\Epic Games\EOS]
"OverlayPath"=""

[HKEY_CURRENT_USER\Software\Wine\AppDefaults\steam.exe\DllOverrides]
"gameoverlayrenderer"=-
"gameoverlayrenderer64"=-
"*vulkandriverquery.exe"=""
"*vulkandriverquery64.exe"=""

[HKEY_CURRENT_USER\Software\Wine\AppDefaults\steamwebhelper.exe\DllOverrides]
"dwrite"="b"
"vulkan-1"="n,b"

]=]
    if webview then entries..=[=[
[HKEY_CURRENT_USER\Software\Wine\AppDefaults\msedgewebview2.exe]
"Version"="win7"

]=] end
    return (entries:gsub("\n","\r\n"))
end
function library.protected(id)
    return id=="steam-launcher"
end
function library.registration(store, registry, link)
    return {
        protect_manual = store=="library" or registry or store=="stove" or store=="purple" or store=="ea" or store=="gog" or store=="hoyoplay",
        prefer_link = store=="library" or link or store=="stove" or store=="purple",
        selector = store=="gog" or store=="hoyoplay",
        replace_args = store=="battlenet" or store=="library",
        obsolete_uri = if store=="battlenet" then "battlenet://" else nil,
        refresh_uri = if store=="purple" then "nc-purple://?active=true&appGroupCode=" else nil,
        legacy_prefix = if store=="stove" then "stove-" else nil,
        current_prefix = if store=="stove" then "stove-sgup-" else nil,
    }
end
function library.merge(store,registry,link,manual,changed,hasArgs,uri)
    local rule=library.registration(store,registry,link)
    if manual and rule.protect_manual then return "skip" end
    local args=rule.replace_args or (rule.selector and (changed or hasArgs))
    local refresh=not uri or store=="library"
        or (rule.obsolete_uri and uri:find(rule.obsolete_uri,1,true)==1)
        or (rule.refresh_uri and uri:find(rule.refresh_uri,1,true)==1)
    return "update",args,refresh==true
end
function library.preset(id, epicPath, launching)
    if id=="steam" then
        return {id="steam-launcher",label="Steam",path="C:/Program Files (x86)/Steam/steam.exe",args={"-no-cef-sandbox"}}
    elseif id=="battlenet" then
        if launching then return {id="battlenet-launcher",label="Battle.net",path="C:/Program Files (x86)/Battle.net/Battle.net Launcher.exe"} end
        return {id="battlenet-launcher",label="Battle.net",path=battlePath,args=profile_args("battlenet")}
    elseif id=="epic-games" then
        return {id="epic-launcher",label="Epic Games Launcher",path=epicPath,args=library.portal_defaults(epicPath)}
    end
end
function library.client_command(client, id)
    return {client, "-no-cef-sandbox", "-applaunch", id}
end
function library.keep_steam(arg)
    return arg~="-cef-disable-gpu" and arg~="-noreactlogin"
end
function library.epic_portal(path)
    return not string.find(path, "/appdata/local/", 1, true)
end
function library.keep_epic(arg, portal, portalFlag)
    return arg~="-opengl" and (portal or not portalFlag)
end
function library.battle_software(arg)
    return arg=="--disable-gpu-compositing" or arg=="--use-gl=angle" or arg=="--use-angle=swiftshader"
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
local function contains(args,flag)
    for _,arg in args do
        if arg:lower()==flag then return true end
    end
    return false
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
function library.direct_target(read,id,path,active)
    local key=path:lower()
    if key:match("battle%.net launcher%.exe$") then
        if read.file(battlePath) then return battlePath end
    elseif library.is_client(id,key) then return active end
    return path
end
function library.bridge(path)
    local p=path:lower():gsub("\\","/")
    return p:match("/windows/system32/steam%.exe$")~=nil or p:match("/windows/syswow64/steam%.exe$")~=nil
end
function library.product_arg(arg)
    local code=arg:match("^%-%-exec=launch %s*(.-)%s*$")
    if code and code~="" then return "--exec=launch "..library.program(code) end
    return arg
end
function library.drop_arg(arg,cross)
    arg=arg:lower()
    return library.battle_software(arg) or (cross and arg=="--in-process-gpu")
end
function library.forward_arguments(path,args)
    if path:lower():match("battle%.net%.exe$") then
        for i,arg in args do args[i]=library.product_arg(arg) end
    end
    return args
end
function library.direct_arguments(id,path,args,cross)
    local key=path:lower()
    local steam=id=="steam-launcher" or (key:match("steam%.exe$") and not library.bridge(key))
    local epic=library.is_client(id,key)
    local battle=id=="battlenet-launcher" or key:match("battle%.net%.exe$")
    if battle and #args==0 then args=profile_args("battlenet") end
    local defaults=if epic then profile_args("epic-games") else {}
    local portal=epic and library.epic_portal(key)
    local result={}
    for _,arg in args do
        local flag=arg:lower()
        if battle and library.drop_arg(flag,cross) then continue end
        if steam and not library.keep_steam(flag) then continue end
        if epic and not library.keep_epic(flag,portal,contains(defaults,flag)) then continue end
        table.insert(result,if battle then library.product_arg(arg) else arg)
    end
    local required=if steam then {"-no-cef-sandbox"} elseif portal then defaults else {}
    for _,arg in required do
        if not contains(result,arg:lower()) then table.insert(result,arg) end
    end
    return result
end
return library
