-- games: steam
-- Steam's own list of installed games, on every drive of the environment.
local function text(v)
    return if type(v)=="string" then (v:match("^%s*(.-)%s*$")) else ""
end
local function path(v)
    return (text(v):gsub("\\","/"):gsub("/+$",""))
end
local function fields(data,visit)
    for line in (data or ""):gmatch("[^\r\n]+") do
        local k,v=line:match('^%s*"([^"]+)"%s*"([^"]*)"%s*$')
        if k then visit(k,v) end
    end
end

local caches={}
local clients={"Program Files (x86)/Steam/steam.exe","Program Files/Steam/steam.exe"}
local function steamArt(id)
    local names={hero={"library_hero_2x.jpg","library_hero.jpg"},cover={"library_600x900_2x.jpg","library_600x900.jpg","library_capsule.jpg"},
        logo={"logo_2x.png","logo.png"},icon={"icon.jpg","icon.png"}}
    local result={}
    for _,exe in clients do
        local base="C:/"..exe:match("^(.+/)").."appcache/librarycache"
        local root=base.."/"..id
        if not caches[base] then
            caches[base]={}
            for _,entry in read.list(base) do caches[base][entry]=true end
        end
        local files=if caches[base][id] then read.list(root) else {}
        local dirs={}
        for _,file in files do
            if file:match("^%x+$") then table.insert(dirs,root.."/"..file.."/") end
        end

        for kind,choices in names do
            for _,name in choices do
                if result[kind] then break end
                if table.find(files,name) then result[kind]=root.."/"..name break end
                for _,dir in dirs do
                    if read.exists(dir..name) then result[kind]=dir..name break end
                end
                if not result[kind] and caches[base][id.."_"..name] then
                    result[kind]=base.."/"..id.."_"..name
                end
            end
        end
    end
    return result
end

local function steam()
    local directories={}
    local installed=false
    for _,exe in clients do
        if read.exists("C:/"..exe) then
            installed=true
            install_link("steam","C:/"..exe,"steam-")
        end
    end
    if not installed then exclude("^steam-[0-9]+$") return end
    -- Steam's own folder and the libraries it lists.
    for _,dir in {"Program Files (x86)/Steam/steamapps","Program Files/Steam/steamapps"} do
        directories["C:/"..dir]=true
    end
    for _,dir in {"Program Files (x86)/Steam/steamapps","Program Files (x86)/Steam/config","Program Files/Steam/steamapps"} do
        fields(read.text("C:/"..dir.."/libraryfolders.vdf"),function(k,v)
            if k~="path" then return end
            local root=path(v):gsub("/+","/")
            if root:sub(-10)~="/steamapps" then root..="/steamapps" end
            directories[root]=true
        end)
    end
    local ordered={}
    for dir in directories do table.insert(ordered,dir) end
    table.sort(ordered)
    for _,dir in ordered do
        for _,file in read.list(dir) do
            if not file:match("^appmanifest_.*%.acf$") then continue end
            local m={}
            fields(read.text(dir.."/"..file),function(k,v) if not m[k] then m[k]=v end end)
            -- An app manifest exists while Steam is still allocating or downloading.
            local state=tonumber(m.StateFlags or 4)
            local ready=state~=nil and state>=0 and state<=4294967295 and bit32.band(state,4)~=0
            if not ready or not (m.appid and m.appid:match("^%d+$") and m.name and m.installdir) then continue end
            local folder=dir.."/common/"..m.installdir
            -- Steam records no program, so the folder is looked through once.
            local exe=read.known("steam-"..m.appid)
            if not read.size(folder) then continue end
            if not exe or (read.size(exe) or 0)==0 or not read.inside(folder,exe) then
                local primary=read.primary(folder)
                if not primary then continue end
                exe=folder.."/"..primary
                if (read.size(exe) or 0)==0 or not read.inside(folder,exe) then continue end
            end
            local build=tonumber(m.buildid)
            if build and (build<1 or build>4294967295 or build%1~=0) then build=nil end
            if m.appid~="228980" and not m.name:find("Steamworks Common",1,true) then
                register({id="steam-"..m.appid,label=m.name,path=exe,store="steam",store_app_id=m.appid,
                    steam_build_id=build,launch_uri="steam://rungameid/"..m.appid,artwork=steamArt(m.appid)})
            end
        end
    end
end

steam()
