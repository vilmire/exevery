#!/usr/bin/env bash
# Stage the pinned Apple Silicon release, or verify the same archive supplied offline.
set -euo pipefail
contents="${1:?expected bundle Contents directory}"
digest=e63335d335973f3651f8aeea5192a97dcc1199bbb035f0d87b5173badebdf44d
work="$(mktemp -d "${TMPDIR:-/tmp}/exevery-macmon.XXXXXXXX")"
trap 'rm -r "$work"' EXIT
if [ -n "${EXEVERY_MACMON_ARCHIVE:-}" ]; then
  cp "$EXEVERY_MACMON_ARCHIVE" "$work/release.tar.gz"
else
  curl --disable --fail --silent --show-error --location --retry 2 --proto '=https' --max-filesize 16000000 \
    -o "$work/release.tar.gz" \
    https://github.com/vladkens/macmon/releases/download/v0.13.0/macmon-v0.13.0-aarch64-apple-darwin.tar.gz
fi
if [ "$(shasum -a 256 "$work/release.tar.gz" | cut -d ' ' -f1)" != "$digest" ]; then
  echo "error: expected the macmon 0.13.0 arm64 release" >&2
  exit 2
fi
tar -xzf "$work/release.tar.gz" -C "$work" macmon LICENSE
lipo "$work/macmon" -verify_arch arm64
mkdir -p "$contents/Helpers" "$contents/Resources"
install -m 644 "$work/LICENSE" "$contents/Resources/macmon-LICENSE"
install -m 755 "$work/macmon" "$contents/Helpers/macmon"
