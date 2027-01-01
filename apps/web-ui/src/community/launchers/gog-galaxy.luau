client("galaxyclient.exe")
loopback("127.0.0.238")

return {
    id = "gog-galaxy",
    setup = "gog",
    name = "GOG GALAXY",
    downloadPage = "https://www.gog.com/galaxy",
    installer = {
        filename = "GOG_Galaxy_Setup.exe",
    },
    publisher = "GOG",
}
