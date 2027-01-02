-- Compose verified recipe modules without exposing their readers to saved scans.
local library,recipes = ...
local clients,stores,aliases = {},{},{}
for _,recipe in recipes do
    if recipe.client then table.insert(clients,recipe.client) end
    if recipe.store then stores[recipe.store]=recipe end
    for _,alias in recipe.aliases or {} do aliases[alias]=true end
end
local function collect(field,result,rank)
    result=result or {}
    local ordered=table.clone(recipes)
    if rank then
        table.sort(ordered,function(a,b)
            return (a[rank] or a.priority or 100)<(b[rank] or b.priority or 100)
        end)
    end
    for _,recipe in ordered do
        for _,v in recipe[field] or {} do table.insert(result,v) end
    end
    return result
end
local function combine(field)
    local values={}
    for _,recipe in recipes do
        for k,v in recipe[field] or {} do values[k]=v end
    end
    return values
end
function library.store_identifiers()
    return table.clone(aliases)
end

function library.store_identifier(id)
    return aliases[id] == true
end

function library.processes(kind)
    if kind=="retina" then return collect(kind,nil,"retinaPriority") end
    return collect(if kind=="frame" then kind else "processes",nil,"priority")
end
function library.start_first(program)
    for _,client in clients do
        if client.registration and table.find(client.programs,program) then return true end
    end
    return false
end
function library.reserved_store(id)
    return stores[id]~=nil
end
function library.reserved_prefix(id)
    for store,recipe in stores do
        if recipe.prefix and id:sub(1,#recipe.prefix)==recipe.prefix then return true end
        if id:sub(1,#store+1)==store.."-" then return true end
    end
    return false
end
function library.host_policy()
    return {
        clients=clients,windows=collect("windows",{"msedgewebview2.exe"}),
        dpiUnaware=collect("dpiUnaware"),crashReports=collect("crashReports",nil,"priority"),
        accountFolders=collect("accountFolders"),logFolders=collect("logFolders",nil,"priority"),
        reservedSchemes=collect("reservedSchemes"),
    }
end
function library.snapshot_rules()
    return combine("snapshot")
end
function library.shell_policy()
    local repairs={}
    for _,client in clients do
        if client.repair then
            local preset=library.preset(client.id)
            repairs[preset.id]={path=preset.path, args=preset.args, program=client.programs[1]}
        end
    end
    local common,indexField
    for _,recipe in recipes do
        common=recipe.common or common
        indexField=recipe.indexField or indexField
    end
    return {
        clients=clients, repairs=repairs, switches=combine("switches"), ownsArgs=collect("ownsArgs"),
        siblings=combine("siblings"),background=collect("background"),
        excludedInstances=collect("excludedInstances"),bridges=collect("bridges"),
        common=common, installed=library.directories("installed"), indexes=library.directories("indexes"),
        search=library.directories("external"), indexField=indexField,
        reservedSchemes=library.host_policy().reservedSchemes,
    }
end
function library.artwork(read,store,id,folder,icon)
    local art={}
    local recipe=stores[store]
    if recipe and recipe.artwork then recipe.artwork(read,id,icon,art,folder) end
    if folder and not art.icon then
        local single
        for _,file in read.list(folder) do
            if not file:lower():match("%.ico$") then continue end
            if single then single=nil break end
            single=file
        end
        art.icon=single
    end
    return art
end
-- Interpret local declarative rules as data. Commands from a registry
-- record supply identifiers only, never arguments for an executable.
local function first_program(command)
    local text=command:gsub('^%s*"?','')
    local _,last=text:lower():find(".exe",1,true)
    if last and (last==#text or text:sub(last+1,last+1):match('[ "]')) then
        return text:sub(1,last)
    end
end

function library.registry_games(read,rule,client)
    local template=type(rule.launch)=="table" and rule.launch.uri
    local function launcher(path)
        return path and path:match("[^/\\]+$") and path:match("[^/\\]+$"):lower()==rule.launcherExe:lower()
    end
    if template then client=read.owner(template:match("^([^:]+):")) end
    if not launcher(client) or not read.size(client) then return {} end
    local lookup={}
    local argument=type(rule.code)=="table" and rule.code.uninstallArgument
    if argument then
        for _,entry in read.rows("system",{
            [[Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall]],
            [[Software\Microsoft\Windows\CurrentVersion\Uninstall]]
        },{command="UninstallString",title="DisplayName"}) do
            lookup[entry.name:lower()]=entry
        end
    end
    local fields={folder=rule.folder,exe=rule.exe}
    if type(rule.label)=="string" then fields.title=rule.label end
    local games,seen={},{}
    for _,row in read.rows(rule.hive,{rule.key},fields) do
        if not row.folder or not row.exe then continue end
        local entry=lookup[row.name:lower()]
        local code=row.name
        if argument then
            local command=entry and entry.command
            if not command then continue end
            local _,last=command:lower():find(" "..argument:lower(),1,true)
            code=last and command:sub(last+1):match("^[%w_%-]+")
        end
        if not code or #code>96 or not code:match("^[%w_%-]+$") then continue end
        local title=row.title
        if not fields.title then title=(entry and entry.title) or row.name end
        if not title then continue end
        local folder=row.folder:gsub("\\","/"):gsub("/+$","")
        local path=row.exe:gsub("\\","/")
        if rule.exeInFolder then
            local exe=first_program(path)
            if not exe then continue end
            path=folder.."/"..exe
        end
        if launcher(path) or (read.size(path) or 0)==0 then continue end
        local id=rule.id:gsub("{codeLower}",code:lower()):gsub("{code}",code)
        if seen[id] then continue end
        seen[id]=true
        table.insert(games,{id=id,label=title,store=rule.store,install_dir=folder,
            path=if template then path else client,
            launch_uri=if template then template:gsub("{code}",code) else nil,
            store_app_id=if rule.storeAppId then code else nil})
    end
    return games
end
function library.matches(id,uri,store)
    local recipe=stores[store]
    return recipe~=nil and recipe.matches~=nil and recipe.matches(id,uri)
end
function library.store_game(id,uri)
    for _,recipe in recipes do
        if recipe.matches and recipe.matches(id,uri) then return true end
    end
    return false
end
function library.route(id,uri,prefer,exists,client)
    for _,recipe in recipes do
        if recipe.matches and recipe.matches(id,uri) then return recipe.route(prefer,client) end
    end
    return if prefer or (prefer==nil and exists) then "direct" else "uri"
end
function library.is_preset(id)
    for _,client in clients do
        if client.registration and client.registration==id then return true end
    end
    return false
end
function library.registry(read)
    local sections=combine("registry")
    for _,recipe in recipes do
        if recipe.registryExtra then table.insert(sections,recipe.registryExtra(read)) end
    end
    local entries=table.concat(sections)
    return (entries:gsub("\n","\r\n"))
end
function library.registration(store, registry, link)
    local recipe=stores[store]
    local rule=table.clone((recipe and recipe.registration) or {})
    rule.protect_manual=store=="library" or registry or rule.protect_manual==true
    rule.prefer_link=store=="library" or link or rule.prefer_link==true
    rule.selector=rule.selector==true
    rule.replace_args=store=="library" or rule.replace_args==true
    return rule
end
function library.merge(store,registry,link,manual,changed,hasArgs,uri)
    local rule=library.registration(store,registry,link)
    if manual and rule.protect_manual then return "skip" end
    local args=rule.replace_args or (rule.selector and (changed or hasArgs))
    local refresh=not uri or store=="library"
        or (rule.obsolete_uri and uri:find(rule.obsolete_uri,1,true)==1)
        or (rule.refresh_uri and uri:find(rule.refresh_uri,1,true)==1)
    return "update",args,refresh==true
end
function library.preset(id,path,launching)
    for _,recipe in recipes do
        if recipe.client and recipe.client.id==id and recipe.preset then return recipe.preset(path,launching) end
    end
end
function library.contains(args,flag)
    for _,arg in args do
        if arg:lower()==flag then return true end
    end
    return false
end
function library.direct_target(read,id,path,active)
    for _,recipe in recipes do
        if recipe.target then
            local target=recipe.target(read,id,path:lower(),active)
            if target then return target end
        end
    end
    return path
end
function library.direct_arguments(id,path,args,cross)
    for _,recipe in recipes do
        if not recipe.arguments then continue end
        local result,required=recipe.arguments(id,path:lower(),args,cross)
        if not result then continue end
        for _,arg in required do
            if not library.contains(result,arg:lower()) then table.insert(result,arg) end
        end
        return result
    end
    return args
end
return library
