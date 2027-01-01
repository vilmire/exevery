on.install_check(function(event)
    if event.readyToFinish then
        install.request_finish()
    end
end)
