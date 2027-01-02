local library,profile_args = ...
local recipe = {
    client={id="gog-galaxy", store="gog", prefix="gog-", scheme="goggalaxy", programs={"galaxyclient.exe"}},
    store="gog", aliases={"gog","gog-galaxy"}, windows={"galaxyclient.exe","galaxyclient helper.exe"},
    registration={protect_manual=true,selector=true},
}
function library.folder_argument(store,folder)
    if store=="gog" then return "/path="..folder:gsub("/","\\") end
end
function recipe.artwork(read,id,icon,art)
    if id and id:match("^%d+$") then
        for _,user in read.list("C:/ProgramData/GOG.com/Galaxy/webcache") do
            for _,file in read.list(user.."/gog/"..id) do
                if file:find("_glx_vertical_cover",1,true) then art.cover=file
                elseif file:find("_glx_bg_",1,true) then art.hero=file end
            end
        end
    end
end
local appID = "([1-9][0-9]{0,9})"
recipe.view={
    artworkOrder=3,
    reportsOrder=3,
    identityOrder=4,
    identity={
        {store = "gog", prefix = "gog-"},
    }, reports={
            {store="gog", slugs={"gog","gog-galaxy"}, prefix="gog-",
                manifest={prefix="goggame-", suffix=".info", id="gameId", tasks="playTasks", primary="isPrimary", path="path"},
                uri="^goggalaxy://launch/"..appID.."/?$"},
    }, artwork={
        {
            prefix = "gog-",
            folders = {
                root = "ProgramData/GOG.com/Galaxy/webcache", subfolder = "gog",
                fields = {cover = "_glx_vertical_cover", hero = "_glx_bg_"},
            },
        },
    },
}
return recipe
