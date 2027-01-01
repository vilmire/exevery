on.download_completed(function(event)
    if event.bytes and event.bytes > 0 then
        notify("Installer downloaded.")
    end
end)
