-- games: ubisoft
local uninstall="microsoft/windows/currentversion/uninstall"
local installs,entries={},{}
if not read.size(read.client) then return publish("ubisoft-",{}) end
for _,row in read.sections({"ubisoft/launcher/installs",uninstall}) do
    if row.parent==uninstall then
        local id=row.name:lower():match("^uplay install (%d+)$")
        if id then entries[id]=row.fields end
    else table.insert(installs,row) end
end

-- The registry is written before download. Connect moves the manifest to
-- the game root at completion. Older installs can have just the executable.
local function installed(dir,id)
    if not read.exists(dir) then return false end
    if (read.size(dir.."/uplay_install.manifest") or 0)>0 then return true end
    if read.exists(dir.."/uplay_download/"..id) then return false end
    return read.primary(dir)~=nil
end

-- Cache filenames are opaque. Never pick a different game's newest picture.
local assets={
    ["720"]={hero="d4cb571aee87654441fb46624a99b3c5.jpg",logo="59bbabde8aff65589071ef743a051206.png"},
    ["61715"]={hero="e523e7cf00175b1561ac7565a96bac1a.png"},
}
local function artwork(id,entry)
    local art={}
    local icon=(entry.displayicon or ""):gsub("\\","/"):gsub(",%s*%-?%d+$",""):gsub('^"(.*)"$',"%1")
    local root=read.client:match("^(.+/)")
    if root and icon:sub(1,#root):lower()==root:lower() and icon:sub(#root+1):lower():match("^data/[%w_-]+%.ico$") then
        art.icon=icon
    end
    for kind,name in assets[id] or {} do
        art[kind]="C:/ProgramData/Ubisoft/Ubisoft Game Launcher/cache/assets/"..name
    end
    return art
end

local games={}
for _,row in installs do
    local id=row.name
    local dir=((row.fields.installdir or ""):gsub("\\","/"):gsub("/+$",""))
    if not id:match("^%d+$") or #id>10 or not dir:match("^[A-Za-z]:/[^/]+") or dir:find(":",3,true)
        or dir:find("//",1,true) or (dir.."/"):find("/%.%.?/") or not installed(dir,id) then continue end
    local entry=entries[id] or {}
    table.insert(games,{id="ubisoft-"..id,label=entry.displayname or dir:match("[^/]+$"),path=read.client,store="ubisoft",store_app_id=id,
        launch_uri="uplay://launch/"..id.."/0",install_dir=dir,artwork=artwork(id,entry)})
end
table.sort(games,function(a,b) return a.id<b.id end)
publish("ubisoft-",games)
