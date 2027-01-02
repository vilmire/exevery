-- games: epic-games
-- appdata: Local/Epic Games/Launcher
-- appdata: Local/com.epicgames.eglv2
-- The Epic Games Launcher's own records of installed games.
local function text(v)
    return if type(v)=="string" then (v:match("^%s*(.-)%s*$")) else ""
end
local function path(v)
    return (text(v):gsub("\\","/"):gsub("/+$",""))
end
local function key(name)
    return (name:lower():gsub("[^%w]","-"))
end
-- Epic names cached hero images with the SHA-1 of the image URL.
local function heroKey(url)
    local band,bxor,rol=bit32.band,bit32.bxor,bit32.lrotate
    local h={0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0}
    local data=url.."\128"..string.rep("\0",(55-#url)%64)..string.pack(">I4I4",0,#url*8)
    for start=1,#data,64 do
        local w={}
        for i=0,15 do w[i]=string.unpack(">I4",data,start+i*4) end
        local a,b,c,d,e=h[1],h[2],h[3],h[4],h[5]
        for i=0,79 do
            if i>=16 then w[i]=rol(bxor(w[i-3],w[i-8],w[i-14],w[i-16]),1) end
            local f,k
            if i<20 then f,k=bxor(d,band(b,bxor(c,d))),0x5a827999
            elseif i<40 then f,k=bxor(b,c,d),0x6ed9eba1
            elseif i<60 then f,k=bxor(band(b,c),band(b,d),band(c,d)),0x8f1bbcdc
            else f,k=bxor(b,c,d),0xca62c1d6 end
            a,b,c,d,e=band(rol(a,5)+f+e+k+w[i],0xffffffff),a,rol(b,30),c,d
        end
        for i,v in {a,b,c,d,e} do h[i]=band(h[i]+v,0xffffffff) end
    end
    return string.format("%08x%08x%08x%08x%08x",table.unpack(h))
end
local function pictures(data,item)
    local art={}
    if type(item)~="table" or type(item.keyImages)~="table" then return art end
    for _,image in item.keyImages do
        if type(image)~="table" then continue end
        local id,url=text(image.md5),text(image.url)
        if image.type=="DieselGameBoxTall" and #id==32 and id:match("^%x+$") then
            art.cover=data.."images/"..id:lower()..".jpg"
        elseif image.type=="DieselGameBox" and url:match("^https://") and #url<=1024 then
            art.hero=data.."heroes/"..heroKey(url)..".jpg"
        end
    end
    return art
end
local function add(app,title,dir,exe,item,art)
    if not app:match("^[%w%._%-]+$") or title=="" or dir=="" or not exe:lower():match("%.exe$") then return end
    local file=dir.."/"..exe
    -- The core checks protected installs against .egstore.
    if table.find(read.drives,file:sub(1,2):upper()) and not file:lower():match("^c:/users/")
        and ((read.size(file) or 0)==0 or not read.inside(dir,file)) then return end
    local catalog=if #item==32 and item:match("^%x+$") then item:lower() else nil
    local game={id="epic-"..key(app),label=title,path=file,store="epic-games",store_app_id=app,
        epic_catalog_id=catalog,artwork=art,launch_uri="com.epicgames.launcher://apps/"..app.."?action=launch&silent=true"}
    register(game)
end
for _,user in read.list("C:/users") do
    local base="C:/users/"..user.."/AppData/Local/"
    local launcher=base.."Epic Games/Launcher/EpicGamesLauncher.exe"
    if not read.exists(launcher) or (read.owner("com.epicgames.launcher") or ""):lower()~=launcher:lower() then continue end
    local data=base.."com.epicgames.eglv2/"
    local items={}
    local catalog=read.json(data.."cache/prod/catalog-cache.json")
    if type(catalog)=="table" and type(catalog.items)=="table" then
        for id,row in catalog.items do if type(row)=="table" then items[id]=row.item end end
    end
    local latest={}
    local header=true
    for line in (read.text(data.."installations.jsonl") or ""):gmatch("[^\r\n]+") do
        local row=read.decode(line)
        if header then
            if type(row)~="table" or row.version~=1 then break end
            header=false
        elseif type(row)=="table" and text(row.installationId)~="" then latest[row.installationId]=row end
    end
    for _,row in latest do
        if row.complete~=true or row.platform~="Windows" or type(row.itemId)~="string" then continue end
        local dir=path(row.dir)
        local item=items[row.itemId]
        local title=text(type(item)=="table" and item.title)
        add(text(row.artifactId),if title~="" then title else dir:match("[^/]+$") or "",dir,path(row.launchExecutable),row.itemId,pictures(data,item))
    end
end
local manifests="C:/ProgramData/Epic/EpicGamesLauncher/Data/Manifests"
do
    for _,file in read.list(manifests) do
        if not file:match("%.item$") then continue end
        local m=read.json(manifests.."/"..file)
        if type(m)=="table" and m.bIsIncompleteInstall~=true then
            add(text(m.AppName),text(m.DisplayName),path(m.InstallLocation),path(m.LaunchExecutable),text(m.CatalogItemId))
        end
    end
end
