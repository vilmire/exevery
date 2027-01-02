local library,profile_args = ...
local recipe = {
    store="stove", programs={"stove.exe","stovelauncher.exe","stoveclient.exe"},
    registration={protect_manual=true,prefer_link=true,legacy_prefix="stove-",current_prefix="stove-sgup-"},
}
recipe.view={}
recipe.view.publisherArtwork = {
    {
        registration="stove-sgup-45",
        url="https://newsroom.smilegate.com/s3/multi/artwork_110_%EC%B5%9C%ED%9B%84%EC%9D%98%EB%82%A0_01.jpg",
        sha256="ecf22e631c901d3ac91769f6444419b282249ed48f25aadb34b3c0df12e0bade",
    },
    {
        registration="stove-sgup-stove_epic7",
        url="https://static-pubcomm.onstove.com/live/epic7/brand/images/ko/ogtag_1200.jpg",
        sha256="967da38b24ac0799179b1ac27e96860fc78ac47e6b3ea6151bb9935e151a7206",
    },
}
return recipe
