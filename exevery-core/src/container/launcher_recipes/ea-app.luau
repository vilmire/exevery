local library,profile_args = ...
local recipe = {
    client={id="ea-app", store="ea", prefix="ea-", scheme="origin2", programs={"ealauncher.exe","eadesktop.exe"}},
    store="ea", aliases={"ea","ea-app","origin"}, windows={"ealauncher.exe","eadesktop.exe"},
    registration={protect_manual=true},
}
recipe.view={
    identityOrder=5,
    identity={
        {store = "ea", prefix = "ea-"},
    },
}
return recipe
