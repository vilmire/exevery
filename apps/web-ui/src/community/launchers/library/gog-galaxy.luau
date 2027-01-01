-- games: gog
-- GOG Galaxy's install records.
read.watch("C:/ProgramData/GOG.com/Galaxy/storage/galaxy-2.0.db")
local function path(value)
    return ((value or ""):gsub("\\","/"):gsub("/+$",""))
end
local games={}
if not read.size(read.client) then return publish("gog-",games) end
for _,row in read.sections({"gog.com/games"}) do
    local id,f=row.name,row.fields
    if not id:match("^[1-9]%d*$") or tonumber(id)>4294967295 or id~=f.gameid or (f.dependson or "")~="" then continue end
    local dir,exe=path(f.path),path(f.exe)
    local label=(f.gamename or ""):match("^%s*(.-)%s*$")
    if label=="" or label:find("%c") or dir:find('"') or not exe:lower():match("%.exe$")
        or exe:sub(1,#dir+1):lower()~=dir:lower().."/" then continue end
    if (read.size(exe) or 0)==0 or not read.inside(dir,exe) then continue end
    table.insert(games,{id=read.previous("gog-",exe,id) or "gog-"..id,label=label,path=read.client,store="gog",store_app_id=id,install_dir=dir,
        args={"/command=runGame","/gameId="..id,"/path="..string.gsub(dir,"/","\\")}})
end
publish("gog-",games)
