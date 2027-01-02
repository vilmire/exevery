-- Only reviewed identifiers are eligible for opt-in reporting.
local recipes = ...
local function selectRules(field,values)
    values=values or {}
    local sorted=table.clone(recipes)
    table.sort(sorted,function(a,b) return (a.view[field.."Order"] or 100)<(b.view[field.."Order"] or 100) end)
    for _,recipe in sorted do
        for _,v in recipe.view[field] or {} do table.insert(values,v) end
    end
    return values
end
local cache
for _,recipe in recipes do cache=recipe.view.clientCache or cache end
local helpers=selectRules("helpers")
for _,v in {
        "chrome.exe", "chrome_proxy.exe", "chrome_pwa_launcher.exe",
        "elevation_service.exe", "software_reporter_tool.exe", "explorer.exe",
        "winecfg.exe", "regedit.exe", "cmd.exe",
        "taskmgr.exe", "services.exe", "winedevice.exe",
        "plugplay.exe", "svchost.exe", "rpcss.exe",
        "conhost.exe",
} do table.insert(helpers,v) end
return {
    helpers=helpers, clientCache=cache,
    identities=selectRules("identity"), artwork=selectRules("artwork"),
    publisherArtwork=selectRules("publisherArtwork"),
    skipProgramIcons=selectRules("skipProgramIcons"),
    reporting={stores=selectRules("reports"),products=selectRules("products",{
            {key="product:b8b16400c978435c8232fe203d4bb525", store="windows", id="dnf", title="던전앤파이터"},
            {key="product:627e2e1fe3219367eba30348f8d00ffc", store="windows", id="lost-ark", title="로스트아크"},
            {key="binary:22313dd9f8f4d0cf850c3d1b17c5ea7d", store="windows", id="black-desert", title="검은사막"},
    })},
}
