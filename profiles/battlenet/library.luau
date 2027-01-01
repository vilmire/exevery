-- games: battlenet
-- Battle.net's own product list.
local function text(v)
    return if type(v)=="string" then (v:match("^%s*(.-)%s*$")) else ""
end
local function path(v)
    return (text(v):gsub("\\","/"):gsub("/+$",""))
end
local products={}
for _,entry in read.fields(read.text("C:/ProgramData/Battle.net/Agent/product.db") or "",1) do
    local uid=read.fields(entry,1)[1]
    local settings=read.fields(entry,3)[1]
    local dir=settings and read.fields(settings,1)[1]
    if uid and dir then table.insert(products,{uid=uid,product_code=read.fields(entry,2)[1] or "",install_path=dir}) end
end
local titles={pro="Overwatch 2",fen="Diablo IV",osi="Diablo II: Resurrected",d3="Diablo III",
    s1="StarCraft: Remastered",s2="StarCraft II",wtcg="Hearthstone",hero="Heroes of the Storm",wow="World of Warcraft"}
local programs={pro="Pro",hsb="WTCG",wtcg="WTCG",fen="Fen",fenris="Fen",hero="Hero",wow="WoW"}
local launchArgs=presetArgs("battlenet")
if #products==0 then return end
local clientPath="C:/Program Files (x86)/Battle.net/Battle.net.exe"
local ids={}
for _,p in products do
    if p.uid:lower()=="battle.net" then clientPath=path(p.install_path).."/Battle.net.exe" end
end
if not read.exists(clientPath) then return end
for _,p in products do
    local dir=path(p.install_path)
    local uid,code=p.uid:lower(),p.product_code:lower()
    if code~="" and uid~="agent" and uid~="battle.net" and uid~="bts" then
        table.insert(ids,"bnet-"..code)
        if not read.size(dir) then continue end
        if (read.size(dir.."/.build.info") or 0)==0 and not read.primary(dir) then continue end
        local args=table.clone(launchArgs)
        table.insert(args,"--exec=launch "..(programs[code] or code:upper()))
        local game={id="bnet-"..code,label=titles[code] or dir:match("[^/]+$") or p.product_code,path=clientPath,
            store="battlenet",store_app_id=p.product_code,args=args,install_dir=dir}
        register(game)
    end
end
listed("bnet-",ids)
