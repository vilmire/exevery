client("ubisoftconnect.exe")
client("upc.exe")
client("uplay.exe")

return {
    id = "ubisoft-connect",
    setup = "ubi",
    name = "Ubisoft Connect",
    downloadPage = "https://www.ubisoft.com/en-us/ubisoft-connect",
    installer = {
        filename = "UbisoftConnectInstaller.exe",
    },
    publisher = "Ubisoft",
}
