local library,profile_args = ...
local recipe = {
    store="nexon", dpiUnaware={"NexonPlug.exe"}, programs={"nexonplug.exe"},
}
function recipe.artwork(read,id,icon,art,folder)
    local filenames={["106566"]="fcpc.ico",dnf="dnf.exe"}
    local name=filenames[(id or ""):lower()]
    if not folder or not name then return end
    local expected=(folder.."/"..name):lower()
    for _,file in read.list(folder) do
        if file:lower()==expected then
            art.icon=file
            return
        end
    end
end
recipe.view={}
recipe.view.publisherArtwork = {
    {
        registration="nexon-106566",
        url="https://fco.vod.nexoncdn.co.kr/event/250515_no7_x8cvusnn56_cdn/screenshot/bg_screenshot_pc1.jpg",
        sha256="1827e0073a641f5806be50241f079f283b726a7020472fd41b3beb1c46a9ecbd",
    },
    {
        registration="nexon-dnf",
        url="https://bbscdn.df.nexon.com/data6/commu/202611/a4cb45bb-41a0-d5bc-ceda-1a857036566e.jpg",
        sha256="7173a4928fb20a54c4e913326025f13fdeb19d3dc70418d8c1ae3d5af06b5664",
    },
}
return recipe
