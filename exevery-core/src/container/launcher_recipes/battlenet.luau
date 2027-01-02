local library,profile_args = ...
local recipe = {
    client={id="battlenet", store="battlenet", prefix="bnet-", scheme="battlenet",
        programs={"battle.net.exe","battle.net launcher.exe"}, registration="battlenet-launcher",
        folders={"Program Files (x86)"},
        paths={"Program Files (x86)/Battle.net/Battle.net.exe","Program Files (x86)/Battle.net/Battle.net Launcher.exe"}},
    store="battlenet", aliases={"battlenet","battle.net"}, prefix="bnet-", priority=1, retinaPriority=2,
    retina={"Battle.net.exe","Battle.net Launcher.exe","BlizzardError.exe"},
    frame={"Battle.net.exe","Battle.net Launcher.exe"},
    processes={"Battle.net.exe","Battle.net Launcher.exe","Agent.exe"}, crashReports={"Battle.net"},
    accountFolders={"AppData/Local/Battle.net/Account","AppData/Local/Battle.net/BrowserCaches"},
    logFolders={
            "users/*/AppData/Local/Battle.net/Logs",
            "ProgramData/Battle.net/Agent/Logs",
            "ProgramData/Battle.net/Agent/*/Logs",
            "ProgramData/Battle.net/Setup/*/Logs",
    },
    ownsArgs={"battle.net.exe"}, siblings={["battle.net launcher.exe"]="Battle.net.exe"},
    background={"blizzarderror.exe"}, excludedInstances={"battlenet.default"},
    snapshot={marker=".build.info", marker_reason="blizzard_game"},
    registration={replace_args=true, obsolete_uri="battlenet://"},
}
local battlePath = "C:/Program Files (x86)/Battle.net/Battle.net.exe"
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
function library.battle_software(arg)
    return arg=="--disable-gpu-compositing" or arg=="--use-gl=angle" or arg=="--use-angle=swiftshader"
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
function recipe.preset(path,launching)
        if launching then return {id="battlenet-launcher",label="Battle.net",path="C:/Program Files (x86)/Battle.net/Battle.net Launcher.exe"} end
        return {id="battlenet-launcher",label="Battle.net",path=battlePath,args=profile_args("battlenet")}
end
recipe.registry={[1]=[=[
[HKEY_CURRENT_USER\Software\Wine\AppDefaults\Battle.net.exe]
"LargeAddressAware"=dword:00000001

]=]}
function recipe.target(read,id,key,active)
    if key:match("battle%.net launcher%.exe$") then
        if read.file(battlePath) then return battlePath end
    end
end
function recipe.arguments(id,key,args,cross)
    local battle=id=="battlenet-launcher" or key:match("battle%.net%.exe$")
    if not battle then return end
    if #args==0 then args=profile_args("battlenet") end
    local result={}
    for _,arg in args do
        if not library.drop_arg(arg,cross) then table.insert(result,library.product_arg(arg)) end
    end
    return result,{}
end
recipe.view={
    reportsOrder=1,
    identityOrder=3,
    helpersOrder=2,
    helpers={"battle.net.exe","battle.net launcher.exe","agent.exe","blizzarderror.exe"},
    identity={
        {store = "battlenet", prefix = "bnet-", fold = true, lowercaseKey = true},
    }, products={
            {key="product:75445a5c05b0937f08393c889ca1f671", store="battlenet", id="fen", title="디아블로 IV"},
            {key="product:b2b0a2faf4b2f365f2146599df2c590d", store="battlenet", id="pro", title="오버워치 2"},
    }, reports={
            {store="battlenet", slugs={"battlenet","battle.net"}, prefix="bnet-", installedCode=true},
    },
}
local agent="agent.exe"
local battle="battle.net.exe"
recipe.runner={
    clients={battle,"battle.net launcher.exe"},background={"blizzarderror.exe"},
    hidden={agent},delayedHelper=agent,throttleAfter=25,
    handoffClient=battle, handoffPrefix="--exec=launch ",
    logFolder="AppData/Local/Battle.net/Logs", logPrefix="battle.net-", logSuffix=".log",
    readyMarker="GameController initialization complete", startedGroup="[GameLaunchController]",
    startedMarkers={"LaunchBinary:","Pre-existing game session detected"},
}
function recipe.artwork(read,id,icon,art,folder)
    if not folder or (id or ""):lower()~="s1" then return end
    for _,arch in {"x86_64","x86"} do
        for _,file in read.list(folder.."/"..arch) do
            if file:lower()==(folder.."/"..arch.."/starcraft.exe"):lower() then
                art.icon=file
                return
            end
        end
    end
end
recipe.view.publisherArtwork = {
    {
        registration="bnet-s1",
        url="https://blz-contentstack-images.akamaized.net/v3/assets/blt9c12f249ac15c7ec/blta6e7f3522c877e4a/6966ba926da530214d07b5da/og_image_scr.webp",
        sha256="476c0e29f943e242c5387b293ee4343a9080643e1dd23ce5216e25126d6159bf",
    },
}
return recipe
