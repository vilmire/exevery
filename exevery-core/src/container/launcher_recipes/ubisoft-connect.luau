local library,profile_args = ...
local recipe = {
    client={id="ubisoft-connect", store="ubisoft", prefix="ubisoft-", scheme="uplay", programs={"ubisoftconnect.exe","upc.exe","uplay.exe"}},
    aliases={"ubisoft","ubisoft-connect","uplay"},
}
local appID = "([1-9][0-9]{0,9})"
recipe.view={
    reportsOrder=4,
    reports={
            {store="ubisoft", slugs={"ubisoft","ubisoft-connect","uplay"}, prefix="ubisoft-",
                registry={marker="Ubisoft", roots={"software/ubisoft/launcher/installs/","software/wow6432node/ubisoft/launcher/installs/"},
                    folder="installdir"},
                uri="^uplay://launch/"..appID.."(?:/[0-9]+)?/?$"},
    },
}
return recipe
