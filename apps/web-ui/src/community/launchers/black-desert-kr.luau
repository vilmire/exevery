client("blackdesertlauncher.exe")
language("ko")
entry("play")

return {
    id = "black-desert-kr",
    setup = "space",
    name = "검은사막 한국",
    downloadPage = "https://www.kr.playblackdesert.com/ko-kr/Data/Down",
    locale = "ko_KR.UTF-8",
    installer = {
        filename = "BlackDesert_Installer_KR.exe",
    },
    publisher = "Pearl Abyss",
}
