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
return recipe
