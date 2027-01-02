-- games: stove
-- Older hosts use their registry rule.
if not read.catalog then return end
local function path(s)
    return ((s or ""):gsub("\\","/"):gsub("/+$",""))
end
local function program(s)
    local command=(s or ""):gsub('^%s*"', '')
    local _,last=command:lower():find(".exe",1,true)
    if last and (last==#command or command:sub(last+1,last+1):match('[ "]')) then
        return path(command:sub(1,last))
    end
end
local owner=path(read.owner("sgup"))
if not client or client:lower()~=owner:lower() or not read.file(client) then return end
local games,seen={},{}
for _,row in read.catalog() do
    local code,dir,exe=row.name,path(row.folder),program(row.exe)
    if not code:match("^[%w_%-]+$") or #code>96 or not exe then continue end
    if type(row.label)~="string" or #row.label==0 or #row.label>256 then continue end
    local id="stove-sgup-"..code:lower()
    local file=dir.."/"..exe
    if seen[id] or file:lower()==owner:lower() or not read.file(file) then continue end
    if dir:len()>2 and not read.inside(dir,file) then continue end
    seen[id]=true
    table.insert(games,{id=id,label=row.label,store="stove",path=file,install_dir=if #dir>2 then dir else nil,
        launch_uri="sgup://run/"..code})
end
publish("stove-",games)
