-- games: hoyoplay
-- appdata: Roaming/Cognosphere/HYP
-- appdata: Roaming/Microsoft/Windows/Start Menu/Programs/HoYoPlay
-- HoYoPlay's own list of installed games.
local function path(value)
    return ((value or ""):gsub("\\","/"):gsub("/+$",""))
end
local function code(value,limit)
    return type(value)=="string" and #value<=limit and value:match("^[%w_-]+$")~=nil
end
local function component(value)
    return type(value)=="string" and value~="" and value~="." and value~=".." and not value:find("[/\\:%c]")
end
local function channel(read)
    local base=read.client:match("^(.+)/")
    if not base or not read.size(read.client) then return end
    local config=base.."/config.ini"
    read.watch(config)
    local active,values=false,{}
    for line in (read.text(config,262144) or ""):gmatch("[^\r\n]+") do
        if not active then active=line:match("^%s*%[hyp%]%s*$")~=nil
        elseif line:sub(1,1)=="[" then break
        else
            local k,v=line:match("^([%w_]+)=(.*)$")
            if k and not values[k] then values[k]=v end
        end
    end
    for _,k in {"channel","sub_channel"} do
        if not values[k] or #values[k]>8 or not values[k]:match("^%d+$") then return end
    end
    return values.channel.."_"..values.sub_channel
end
-- A moved Unity game can leave only its default path in the catalog.
local function moved(folder,exe)
    local match
    for _,drive in read.drives do
        if drive=="C:" then continue end
        local dir=drive.."/Exevery Games/"..folder
        local file=dir.."/"..exe
        local data=dir.."/"..exe:sub(1,-5).."_Data/"
        local function present(p)
            return (read.size(p) or 0)>0 and read.inside(dir,p)
        end
        if present(file) and present(dir.."/UnityPlayer.dll") and present(data.."globalgamemanagers")
            and present(data.."StreamingAssets/res_versions.json") then
            if match then return end
            match=file
        end
    end
    return match
end
local function locate(read,game,key)
    local exe=game.gameInstallStatus.gameExeName
    local dir=path(game.installPath)
    local folder=dir:match("([^/]+)$")
    if not component(folder) or not component(exe) or not exe:lower():match("%.exe$") or not component(game.gameShortcutName) then return end
    local file=dir.."/"..exe
    -- A linked game can have no version. During a new download keep its working copy.
    if game.downloading==true and (not game.version or game.version=="") then
        local previous=read.known("hoyoplay-"..key)
        if not previous or previous:lower()==file:lower() or previous:match("([^/]+)$")~=exe then return end
        file=previous
        dir=file:match("^(.+)/")
    end
    -- The catalog lists default paths even for games never installed.
    if not read.size(file) and game.downloading~=true and dir:lower():match("^c:/") then
        return moved(folder,exe),true
    end
    if (read.size(file) or 0)==0 or not read.inside(dir,file) then return end
    return file
end
for _,user in read.list("C:/users") do
    local base="C:/users/"..user.."/AppData/Roaming/"
    for _,name in read.list(base.."Cognosphere/HYP") do
        read.watch(base.."Cognosphere/HYP/"..name.."/data/gamedata.dat")
        read.watch(base.."Microsoft/Windows/Start Menu/Programs/HoYoPlay")
    end
end
local id=channel(read)
if not id then return end
local base,file
for _,user in read.list("C:/users") do
    local roaming="C:/users/"..user.."/AppData/Roaming"
    local candidate=roaming.."/Cognosphere/HYP/"..id.."/data/gamedata.dat"
    read.watch(candidate)
    if read.size(candidate) then
        if base then return end
        base,file=roaming,candidate
    end
end
if not file then return end
local records=read.mmkv_json(file)
if not records then return end
local games={}
for key,game in records do
    if type(game)~="table" or not code(key,96) or not code(game.gameBiz,96)
        or (game.packageName~=nil and type(game.packageName)~="string") or key~=game.gameBiz..(game.packageName or "")
        or type(game.installPath)~="string" or type(game.gameShortcutName)~="string"
        or type(game.gameInstallStatus)~="table" or type(game.gameInstallStatus.gameExeName)~="string" then return end
    local exe,relocated=locate(read,game,key)
    if not exe then continue end
    local selector="--game="..game.gameBiz
    local label=game.gameShortcutName
    local link=base.."/Microsoft/Windows/Start Menu/Programs/HoYoPlay/"..label..".lnk"
    local verified=not relocated and read.shortcut_matches(link,read.client,selector)
    table.insert(games,{id="hoyoplay-"..key,label=label,path=if verified then read.client else exe,
        args=if verified then {selector} else nil,install_dir=exe:match("^(.+)/"),store="hoyoplay"})
end
table.sort(games,function(a,b) return a.id<b.id end)
publish("hoyoplay-",games)
