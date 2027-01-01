#!/usr/bin/env bash
# Builds Exevery Community from this checkout and signs it for this Mac only.
#
#   scripts/build-app.sh [folder to put the app in]     default: ./build
#
# Needs Xcode's command-line tools, MinGW-w64, Rust, Node and pnpm. No Apple developer
# account: the signature is ad hoc, which macOS accepts on the Mac that built it.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${1:-$root/build}"
app="$out/Exevery Community.app"
res="$app/Contents/Resources"
runtime=runtimes/exevery-macos-arm64-fex-wine-v1/runtime-manifest.example.json

cd "$root"
bash scripts/fetch-classic-runtime-assets.sh
(cd apps/web-ui && pnpm install --frozen-lockfile && pnpm build)
cargo build --release --locked -p exevery-core
(cd apps/macos-shell && swift build -c release --product ExeveryMacShell)
(cd apps/exevery-metal-runner && swift build -c release --product exevery-metal-runner \
  && swift build -c release --product exevery-dxmt-pipeline)

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$res/bin" "$res/web-ui" "$res/$(dirname "$runtime")"
cp apps/macos-shell/Info.plist "$app/Contents/Info.plist"
python3 scripts/launcher-plist.py "$app/Contents/Info.plist"
cp apps/macos-shell/.build/release/ExeveryMacShell "$app/Contents/MacOS/ExeveryCommunity"
"$app/Contents/MacOS/ExeveryCommunity" --write-icon "$res/AppIcon.icns"
cp "${CARGO_TARGET_DIR:-$root/target}/release/exevery-core" \
  apps/exevery-metal-runner/.build/release/exevery-metal-runner \
  apps/exevery-metal-runner/.build/release/exevery-dxmt-pipeline "$res/bin/"
cp -R profiles "$res/profiles"
cp "$runtime" "$res/$runtime"
cp -R apps/web-ui/dist "$res/web-ui/dist"
cp THIRD_PARTY_NOTICES.md "$res/"

bash scripts/stage-macmon.sh "$app/Contents"
for program in "$res"/bin/* "$app/Contents/Helpers/macmon"; do codesign --force --sign - "$program"; done
bash apps/exevery-metal-runner/tasks/build.sh "$res/bin/exevery-tasks.exe"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "Built $app"
