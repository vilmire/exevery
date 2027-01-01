#!/bin/sh
# Microsoft .NET Framework 4.8 into a prefix, in place of Wine Mono.
#
# Run by exevery-core (`dotnet::install_into`) through the runner's owned
# install (`exevery-metal-runner --owned-install-script`), which has booted the
# prefix and started its wineserver, and sets EXEVERY_WINE_CMD and WINEPREFIX.
# The downloads come pinned and verified by exevery-core:
#   EXEVERY_DOTNET_NDP48  Microsoft's offline installer, NDP48-x86-x64-AllOS-ENU.exe
#   EXEVERY_DOTNET_FX40   dotNetFx40_Full_x86_x64.exe (only its mscoree.dll is taken)
# The steps are those of winetricks' dotnet48:
#   1. Wine Mono out: its support package and the .NET registration it writes
#      (with NDP\v4\Full present, Microsoft's installer says 4.8 is installed).
#   2. Windows 7 while the installer runs: on Windows 10 build 19045 (what the
#      prefix reports) .NET 4.8 is part of Windows and the installer refuses.
#   3. Microsoft's mscoree.dll: from 4.5 on it belongs to Windows, so 4.8 does
#      not install it and Wine's builtin (which hands programs to Wine Mono)
#      would stay; it comes from the 4.0 package.
# Prints EXEVERY_DOTNET_INSTALL_OK when Microsoft's CLR is in place.
set -u

W="${EXEVERY_WINE_CMD:?EXEVERY_WINE_CMD is not set}"
P="${WINEPREFIX:?WINEPREFIX is not set}"
NDP48="${EXEVERY_DOTNET_NDP48:?EXEVERY_DOTNET_NDP48 is not set}"
FX40="${EXEVERY_DOTNET_FX40:?EXEVERY_DOTNET_FX40 is not set}"
WORK="${EXEVERY_TMP_DIR:-$P/drive_c/windows/temp}/dotnet48"

# Microsoft's installer unpacks on the drive with the most free space. On an
# external one it would stop behind the macOS question about removable volumes,
# so only C: and Z: (where the downloads are) stay while this runs.
DRIVES="$P/.exevery-drives-aside"
drives_back() {
  [ -d "$DRIVES" ] || return 0
  for link in "$DRIVES"/*; do
    [ -L "$link" ] || continue
    if [ -L "$P/dosdevices/${link##*/}" ]; then rm -f "$link"; else mv "$link" "$P/dosdevices/"; fi
  done
  rmdir "$DRIVES" 2>/dev/null
  return 0
}
mkdir -p "$DRIVES"
trap drives_back EXIT
for link in "$P/dosdevices"/[d-y]:*; do
  [ -L "$link" ] && mv "$link" "$DRIVES/"
done

# A Mac path as Wine sees it (Z: is /).
winpath() { printf 'Z:%s' "$1" | sed 's#/#\\#g'; }

echo "EXEVERY_DOTNET stage=remove_mono"
"$W" uninstaller --list 2>/dev/null | grep -i 'Wine Mono' | sed 's/|||.*//' | while read -r guid; do
  [ -n "$guid" ] && "$W" uninstaller --remove "$guid" >/dev/null 2>&1
done
for view in 64 32; do
  "$W" reg delete 'HKLM\SOFTWARE\Microsoft\NET Framework Setup\NDP\v4' /f "/reg:$view" >/dev/null 2>&1
done

echo "EXEVERY_DOTNET stage=install"
"$W" winecfg -v win7 >/dev/null 2>&1
WINEDLLOVERRIDES="mscoree=n;mshtml=" "$W" "$(winpath "$NDP48")" /q /norestart
echo "EXEVERY_DOTNET installer_exit=$?"

echo "EXEVERY_DOTNET stage=mscoree"
rm -rf "$WORK"
mkdir -p "$WORK/x" "$WORK/core"
"$W" "$(winpath "$FX40")" "/x:$(winpath "$WORK/x")" /q >/dev/null 2>&1
"$W" extrac32 /Y /E /L "$(winpath "$WORK/core")" "$(winpath "$WORK/x/netfx_Core.mzz")" >/dev/null 2>&1
ok=1
for pair in "_003_mscoree_dll_x86:syswow64" "_003_mscoree_dll_amd64:system32"; do
  src="$WORK/core/${pair%%:*}"
  dst="$P/drive_c/windows/${pair##*:}/mscoree.dll"
  if [ -f "$src" ]; then cp -f "$src" "$dst"; else ok=0; fi
done
rm -rf "$WORK"

"$W" winecfg -v win10 >/dev/null 2>&1

if [ "$ok" = 1 ] && [ -f "$P/drive_c/windows/Microsoft.NET/Framework/v4.0.30319/clr.dll" ]; then
  echo "EXEVERY_DOTNET_INSTALL_OK"
  exit 0
fi
echo "EXEVERY_DOTNET_INSTALL_FAILED mscoree=$ok"
exit 1
