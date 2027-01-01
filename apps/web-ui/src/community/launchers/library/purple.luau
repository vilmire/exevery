-- games: purple
-- appdata: Local/Purple/UserCache
-- appdata: Local/Purple/Icons
-- PURPLE's install records.
local uninstall="microsoft/windows/currentversion/uninstall"
local function path(value)
    return ((value or ""):gsub("\\","/"):gsub("/+$",""))
end
local function code(value,limit)
    return type(value)=="string" and #value<=limit and value:match("^[%w_-]+$")~=nil
end
local source={"CacheElement","Value","TypeName",
    "Formula.Services.Platform.Data.PurpleConsole.Response.GameResponse",
    "Formula.Services.Platform.Data.PurpleConsole.Response.GameResponse[]"}
local games,icons,dirs,products,groups={},{},{},{},{}
if not read.size(read.client) or (read.owner("nc-purple") or ""):lower()~=read.client:lower() then
    return publish("purple-",games)
end
for _,row in read.sections({"plaync",uninstall},true) do
    local f=row.fields
    for key,value in f do if value:find('"') then f[key]=nil end end
    if row.parent=="plaync" and code(row.name,64) and f.basedir then dirs[row.name:upper()]=path(f.basedir)
    elseif row.parent==uninstall then
        local id=row.name:match("^NC (.+)$")
        if code(id,64) then products[id:upper()]=f end
    end
end
for _,user in read.list("C:/users") do
    local cache="C:/users/"..user.."/AppData/Local/Purple/UserCache"
    for _,name in read.list(cache) do
        local file=cache.."/"..name
        if file:match("%.db%-wal$") then read.watch(file) end
        if not file:match("%.db$") then continue end
        read.watch(file)
        local rows=read.sqlite_bson_pairs(file,source,{"value","_builds","_metadata","update_game_id","app_group_code"})
        for _,pair in rows do
            if not code(pair[1],64) or not code(pair[2],64) then continue end
            local id=pair[1]:upper()
            if groups[id]==nil then groups[id]=pair[2]
            elseif groups[id]~=pair[2] then groups[id]=false end
        end
    end
end
for id,f in products do
    local dir=dirs[id]
    if not dir or path(f.installlocation):lower()~=dir:lower() or not dir:match("^[a-yA-Y]:/.+")
        or dir:find("//") or dir:sub(4):find(":") or (dir.."/"):find("/%.%.?/") then continue end
    if not groups[id] or not f.displayname or not read.size(dir) or not read.primary(dir) then continue end
    local game={id="purple-"..string.lower(id),label=f.displayname,path=read.client,store="purple",store_app_id=id,
        launch_uri="nc-purple://?active=true&appGroupCode="..groups[id],install_dir=dir}
    local icon=path(f.displayicon)
    if icon~="" then icons[game.id]=icon end
    table.insert(games,game)
end
table.sort(games,function(a,b) return a.id<b.id end)
publish("purple-",games,icons)
