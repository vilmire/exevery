-- Public and bundled recipes use the same interpreter. User text never becomes code.
local clients, games, locale, entry, format, phase, arg, protected = ...
local rows = {select(9, ...)}
local names = string.split(clients,"|")
local titles = string.split(games,"|")
if phase == "source" then
  return "slot", locale, entry
elseif phase == "install" then
  if (arg ~= "exe" and arg ~= "msi") or (format ~= "both" and format ~= arg) then return "replace" end
  return "install", "semi-automatic"
elseif phase == "bind" then
  -- A recipe names the program to open first. The same name twice is a question.
  local pick, best, tied = 0, math.huge, false
  for i,rank in rows do
    if rank then
      if rank < best then
        pick, best, tied = i, rank, false
      elseif rank == best then
        tied = true
      end
    end
  end
  if pick == 0 or tied then return "review" end
  return "register",pick
elseif phase == "open" then
  if arg=="running" then return "discover" end
  if arg=="idle" then return "open" end
  return "wait"
elseif phase == "discover" then
  local flags = {}
  local reserved = string.split(protected, "|")
  local utilities = {"crashreporter.exe", "crashpad_handler.exe", "uninstall.exe", "unins000.exe",
    "redist.exe", "helper.exe", "updater.exe", "service.exe", "setup.exe"}
  for i=1,#rows,3 do
    local kind, name = rows[i],string.lower(rows[i+1])
    local eligible = kind=="product"
    if kind=="direct" or kind=="candidate" then
      eligible = string.match(name,"%.exe$") ~= nil and not table.find(names,name) and not table.find(reserved,name)
    end
    if games~="" then
      eligible = eligible and table.find(titles,name) ~= nil and not table.find(reserved,name)
    elseif kind=="candidate" and rows[i+2] == string.gsub(name,"%.exe$","patcher.exe") then
      -- The client beside its registered patcher is part of the launcher.
      eligible = false
    elseif kind=="candidate" and (table.find(utilities,name) or name=="dxsetup.exe" or name=="installchainer.exe"
        or string.match(name,"installer%.exe$") or string.match(name,"updater%.exe$") or string.match(name,"webhelper%.exe$")
        or string.find(name,"crashreport") or string.find(name,"overlayrenderer")) then
      eligible = false
    end
    table.insert(flags,if eligible then "1" else "0")
  end
  return "games",table.concat(flags)
elseif phase == "play" then
  if arg=="candidate" then return "add" end
  if arg=="direct" or arg=="product" then return "launch" end
  return "manual"
elseif phase == "observe" then
  if arg=="matched" then return "running" end
  if arg=="expired" then return "unconfirmed" end
  return "wait"
end
error("unknown phase")
