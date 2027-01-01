on.install_failed(function(event)
    if event.reason == "insufficient_disk_space" then
        notify("Free up space on the installation drive, then try again.")
    else
        notify("Check the installation error before retrying.")
    end
end)
on.install_cancelled(function(event)
    notify("Installation cancelled.")
end)
