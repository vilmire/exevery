-- Merge the launchers' declarations for the standalone runner.
local recipes=...
local out={clients={},background={},contentDirectories={},hidden={}}
local function append(items,more)
    for _,v in more do table.insert(items,v) end
end
local ordered=table.clone(recipes)
table.sort(ordered,function(a,b) return (a.view.helpersOrder or 100)<(b.view.helpersOrder or 100) end)
for _,recipe in ordered do
    for key,value in recipe.runner or {} do
        if key=="hidden" then continue end
        if out[key] then append(out[key],value) else out[key]=value end
    end
end
table.insert(out.clients,"setup.exe")
table.insert(out.contentDirectories,"/games/")
append(out.hidden,out.background)
table.sort(ordered,function(a,b) return (a.priority or 100)<(b.priority or 100) end)
for _,recipe in ordered do
    if recipe.runner and recipe.runner.hidden then append(out.hidden,recipe.runner.hidden) end
end
return out
