-- The host calls this rule after the installer exits. A matching program
-- can continue the installation for as long as it needs.
if event.raw then
    if event.crashObserved then return "fail" end
elseif event.useClient and event.clientsPresent and event.clientChanged then
    return "finish"
elseif event.matchingPrograms then
    return "wait"
end
return if event.hostExitCode == 0 then "finish" else "fail"
