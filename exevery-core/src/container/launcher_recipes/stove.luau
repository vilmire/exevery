local library,profile_args = ...
local recipe = {
    store="stove", programs={"stove.exe","stovelauncher.exe","stoveclient.exe"},
    registration={protect_manual=true,prefer_link=true,legacy_prefix="stove-",current_prefix="stove-sgup-"},
}
recipe.view={}
return recipe
