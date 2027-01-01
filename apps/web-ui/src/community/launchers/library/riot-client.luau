-- games: riot
-- Riot Client's record of each installed product.
local base="C:/ProgramData/Riot Games/Metadata"
if not read.size(read.client) then return publish("riot-",{}) end
local games={}
for _,name in read.list(base) do
    local product,patchline=name:match("^([%w_]+)%.([%w_]+)$")
    if not product or product=="riot_client" then continue end
    local data=read.text(base.."/"..name.."/"..name..".product_settings.yaml",262144) or ""
    local dir=(data:match('product_install_full_path:%s*"([^"\r\n]+)"') or ""):gsub("\\","/"):gsub("/+$","")
    if not read.size(dir) or not read.primary(dir) then continue end
    local label=data:match('shortcut_name:%s*"([^"\r\n]+)%.lnk"') or product
    table.insert(games,{id="riot-"..product:gsub("_","-")..(if patchline=="live" then "" else "-"..patchline),label=label,path=read.client,store="riot",
        args={"--launch-product="..product,"--launch-patchline="..patchline},install_dir=dir})
end
publish("riot-",games)
