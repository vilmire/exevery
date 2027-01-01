-- Bundled defaults for the two import methods and launcher recipes.
-- A launcher can declare its own steps without changing the host.
return function(kind, recipe)
    local steps = {}
    local callbacks = {"result", "workflow"}
    if kind ~= "folder" then
        table.insert(callbacks, "check")
        table.insert(steps, {"installer_window", recipe.setup or "setup", not recipe.automatic})
        if not recipe.automatic then
            table.insert(steps, {"install_ready", recipe.finish or "finish", recipe.finishAction ~= false})
        end
        table.insert(steps, {"installed", "registered", false})
    end
    if kind == "launcher" then
        table.insert(callbacks, "download")
        table.insert(steps, {"launcher_first_run", "login", false})
    end
    return {steps = recipe.steps or steps, callbacks = recipe.callbacks or callbacks}
end
