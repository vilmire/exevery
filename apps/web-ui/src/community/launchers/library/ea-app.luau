-- games: ea
-- appdata: Local/Electronic Arts/EA Desktop/SplashArtwork
-- The EA app's install records.
read.watch("C:/ProgramData/EA Desktop/InstallData")
local uninstall="microsoft/windows/currentversion/uninstall"
local function path(value)
    return ((value or ""):gsub("\\","/"):gsub("/+$",""))
end
local function guid(value)
    local id=value:match("^%{(%x%x%x%x%x%x%x%x%-%x%x%x%x%-%x%x%x%x%-%x%x%x%x%-%x+)%}$")
    if id and #id==36 then return id end
end
local products,removals={},{}
if not read.size(read.client) then return publish("ea-",{}) end
for _,row in read.sections({"ea games",uninstall}) do
    if row.parent==uninstall then removals[row.name:lower()]=row.fields
    else table.insert(products,row) end
end
local caches={}
if read.cache_alias then
    for _,user in read.list("C:/users") do
        local folder="C:/users/"..user.."/AppData/Local/Electronic Arts/EA Desktop/SplashArtwork"
        if read.size(folder) then table.insert(caches,folder) end
    end
end
local function artwork(dir)
    if #caches==0 or not read.size(dir) then return end
    local xml=read.text(dir.."/__Installer/installerdata.xml",524288)
    if not xml then return end
    for id in xml:gmatch("<contentID>%s*(%d+)%s*</contentID>") do
        for _,folder in caches do
            local key=read.cache_alias(folder,id)
            if key then
                local hero=folder.."/"..key.."-hero.jpg"
                local size=read.size(hero)
                if size and size>0 and size<=8388608 then return {hero=hero} end
            end
        end
    end
end
local games={}
for _,product in products do
    local f=product.fields
    local key=(f["product guid"] or ""):lower()
    local id,removal=guid(key),removals[key]
    local dir=path(f["install dir"])
    if not id or not removal or not f.displayname or dir=="" or path(removal.installlocation):lower()~=dir:lower() then continue end
    local icon=(removal.displayicon or ""):gsub(",%s*%-?%d+$","")
    local exe=path(icon:match('^"(.*)"$') or icon)
    if exe:find('"') or not exe:lower():match("%.exe$") or exe:sub(1,#dir+1):lower()~=dir:lower().."/" then continue end
    if (read.size(exe) or 0)==0 or not read.inside(dir,exe) then continue end
    table.insert(games,{id=read.previous("ea-",exe) or "ea-"..id,label=f.displayname,path=exe,store="ea",install_dir=dir,artwork=artwork(dir)})
end
publish("ea-",games)
