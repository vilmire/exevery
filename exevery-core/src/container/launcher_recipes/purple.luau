local library,profile_args = ...
local recipe = {
    client={id="purple", store="purple", prefix="purple-", scheme="nc-purple", programs={"purplelauncher.exe","purple.exe"}},
    store="purple", windows={"purplelauncher.exe","purple.exe"},
    registration={protect_manual=true,prefer_link=true,refresh_uri="nc-purple://?active=true&appGroupCode="},
}
function recipe.artwork(read,id,icon,art)
    if icon and icon:find("/AppData/Local/Purple/Icons/",1,true) then art.icon=icon end
end
recipe.view={
    skipProgramIcons = {"purplelauncher.exe"},
}
recipe.view.publisherArtwork = {
    {
        registration="purple-l1rmst_kor",
        url="https://assets.playnccdn.com/lineage/v1/img/meta/lineage_fb.jpg",
        sha256="f05c9838201a44dbde8c1a65a4590e3f89c4dd1fa8c51ac3d1c40fec483ff43d",
    },
}
return recipe
