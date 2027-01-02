-- games: nexon
-- Older hosts use their registry rule.
if not read.catalog then return end
-- The registry names the game, never the program or arguments to launch.
local function path(s)
    return ((s or ""):gsub("\\","/"):gsub("/+$",""))
end
if not client or not client:lower():match("/nexonplug%.exe$") or not read.file(client) then return end
local games,ids,dirs={},{},{}
local function add(code,label,folder,exe)
    if not code or #code>96 or not code:match("^[%w_%-]+$") then return end
    if not label or #label==0 or #label>256 then return end
    local id="nexon-"..code:lower()
    if ids[id] or dirs[folder:lower()] or exe:lower()==client:lower() then return end
    if not read.file(exe) or not read.inside(folder,exe) then return end
    ids[id],dirs[folder:lower()]=true,true
    table.insert(games,{id=id,label=label,path=client,store="nexon",store_app_id=code,install_dir=folder})
end
local uninstall="microsoft/windows/currentversion/uninstall"
local entries={}
for _,row in read.sections({uninstall}) do
    entries[row.name:lower()]=row.fields
end
for _,row in read.catalog() do
    local item=entries[row.name:lower()]
    if not item then continue end
    local code=(item.uninstallstring or ""):lower():match("%s%-game:([%w_%-]+)")
    add(code,item.displayname or row.name,path(row.folder),path(row.exe))
end
-- Some games have only an uninstall entry. The client, folder, key and code must agree.
for key,item in entries do
    local folder=path(item.path)
    local command=(item.uninstallstring or ""):gsub("\\","/")
    local program,code=command:match('^"?([^"]+)"? %-uninstall%?([%w_%-]+)$')
    if not code or code:lower()~=key or #code>96 then continue end
    if program:lower()~=folder:lower().."/neoplelauncher.exe" or not read.file(program) then continue end
    add(code,item.displayname,folder,folder.."/"..code..".exe")
end
table.sort(games,function(a,b) return a.id<b.id end)
publish("nexon-",games)
