local library,profile_args = ...
local recipe = {
    client={id="riot-client", store="riot", prefix="riot-", scheme="riotclient", programs={"riotclientservices.exe"}},

}
recipe.view={}
return recipe
