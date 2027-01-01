#!/bin/sh
# Refresh the vendored SDL_GameControllerDB "Mac OS X" mappings that
# exevery-core writes into every prefix's winebus\Map key.
#
#   scripts/refresh-sdl-gamecontrollerdb.sh [<commit-sha>]
#
# With no argument the current tip of master is pinned. The commit is recorded in
# the output file's header; update it in THIRD_PARTY_NOTICES.md by hand. Upstream
# is zlib-licensed; its LICENSE is copied next to the data.
set -eu

REPO="mdqinc/SDL_GameControllerDB"
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DEST="$ROOT/exevery-core/resources/sdl-gamecontrollerdb"

COMMIT=${1:-}
if [ -z "$COMMIT" ]; then
  COMMIT=$(curl -fsSL -H "Accept: application/vnd.github.sha" \
    "https://api.github.com/repos/$REPO/commits/master")
fi
case "$COMMIT" in
  *[!0-9a-f]* | "") echo "refusing commit id: $COMMIT" >&2; exit 1 ;;
esac
[ ${#COMMIT} -eq 40 ] || { echo "need a full 40-character sha, got $COMMIT" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
RAW="https://raw.githubusercontent.com/$REPO/$COMMIT"
curl -fsSL -o "$TMP/gamecontrollerdb.txt" "$RAW/gamecontrollerdb.txt"
curl -fsSL -o "$TMP/LICENSE" "$RAW/LICENSE"

{
  echo "# SDL_GameControllerDB, \"Mac OS X\" platform lines only."
  echo "# Source: https://github.com/$REPO"
  echo "# Commit: $COMMIT"
  echo "# License: zlib (see LICENSE in this directory)"
  echo "# Regenerate with scripts/refresh-sdl-gamecontrollerdb.sh; do not edit by hand."
  grep ',platform:Mac OS X,' "$TMP/gamecontrollerdb.txt" | tr -d '\r' | LC_ALL=C sort
} > "$TMP/gamecontrollerdb-macos.txt"

COUNT=$(grep -vc '^#' "$TMP/gamecontrollerdb-macos.txt")
[ "$COUNT" -gt 0 ] || { echo "no Mac OS X lines found" >&2; exit 1; }
# Each line becomes a quoted REG_SZ value; refuse anything that would need escaping.
if grep -v '^#' "$TMP/gamecontrollerdb-macos.txt" | grep -q '["\\]'; then
  echo "a mapping line contains a quote or backslash" >&2; exit 1
fi

mkdir -p "$DEST"
cp "$TMP/gamecontrollerdb-macos.txt" "$DEST/gamecontrollerdb-macos.txt"
cp "$TMP/LICENSE" "$DEST/LICENSE"
echo "pinned $REPO@$COMMIT: $COUNT Mac OS X mappings -> $DEST"
echo "update the commit in THIRD_PARTY_NOTICES.md to match."
