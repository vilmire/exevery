local library,profile_args = ...
local recipe = {
    client={id="hoyoplay", store="hoyoplay", prefix="hoyoplay-", scheme="hyp", programs={"launcher.exe"}},
    store="hoyoplay", windows={"hyp.exe"}, registration={protect_manual=true,selector=true},
}
recipe.view={
    artworkOrder=2,
    artwork={
        {
            prefix = "hoyoplay-",
            web = {
                channels = "AppData/Roaming/Cognosphere/HYP", root = "fedata",
                responses = "Service Worker/CacheStorage", cache = "Cache/Cache_Data",
                endpoint = "/getAllGameBasicInfo", list = "game_info_list",
                id = {"game", "biz"}, separator = "_", images = "backgrounds",
                fields = {hero = "background", video = "video"}, url = "url",
            },
        },
    },
}
return recipe
