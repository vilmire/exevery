#!/usr/bin/env bash
# Fetches cnc-ddraw, which 32-bit DirectDraw games use, into profiles/common/ddraw.
# The archive and the extracted files are checked against the SHA-256 digests below.
#
#   scripts/fetch-classic-runtime-assets.sh [--force] [--verify-only]

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DDRAW_DIR="$REPO_ROOT/profiles/common/ddraw"
FORCE=0
VERIFY_ONLY=0

usage() {
  cat <<'EOF'
Usage: bash scripts/fetch-classic-runtime-assets.sh [--force] [--verify-only]

Options:
  --force        Download and extract again even if the files pass SHA-256 verification
  --verify-only  Verify the files in profiles/common/ddraw without downloading
  -h, --help     Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --force) FORCE=1; shift ;;
    --verify-only) VERIFY_ONLY=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

python3 - "$DDRAW_DIR" "$FORCE" "$VERIFY_ONLY" <<'PY'
import hashlib
import io
import os
import sys
import urllib.request
import zipfile

ddraw_dir = sys.argv[1]
force = sys.argv[2] == "1"
verify_only = sys.argv[3] == "1"

# cnc-ddraw (MIT)
CNC_DDRAW_VERSION = "v7.1.0.0"
CNC_DDRAW_LICENSE = "MIT"
CNC_DDRAW_URL = "https://github.com/FunkyFr3sh/cnc-ddraw/releases/download/v7.1.0.0/cnc-ddraw.zip"
CNC_DDRAW_ZIP_SHA256 = "0b13ab89a64c9918189b1dadd449ef6ed3cb3b7b19cabd96d8adbd95505bb908"
CNC_DDRAW_DLL_SHA256 = "85e0f7d530dfda134793a57cb3e76b0287dcc96892ee57162dd68f47283b03a9"
# Screen-filter shaders, taken from the same verified zip. Each keeps its own
# license header: fsr (MIT), xbr-lv2-noblend (MIT, Hyllian), crt-lottes
# (Unlicense / public domain).
CNC_DDRAW_SHADERS = {
    "Shaders/interpolation/fsr.glsl": "5e4f814de1f7cb5b1ddae857e325fcfcc1868798a03ea782cf06106503ef2c7e",
    "Shaders/interpolation/fsr.glsl.pass1": "714aefb863d42e21d876dde55b8c2c6748773426ffe6393e36a25b6d6c6e0de8",
    "Shaders/xbr/xbr-lv2-noblend.glsl": "ee799699fa96cf8e517cf563be58ef726f805095c3d5460d59b3f696a8dc09a9",
    "Shaders/crt/crt-lottes-fast-no-warp-bilinear.glsl": "b3321c84272230ec9d143b9995687ea8940881202dc74ca352bd05ebc5e39009",
}


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1024 * 1024):
            h.update(chunk)
    return h.hexdigest()


def verify_ddraw() -> bool:
    dll_path = os.path.join(ddraw_dir, "ddraw.dll")
    if not os.path.isfile(dll_path):
        return False
    if sha256_file(dll_path) != CNC_DDRAW_DLL_SHA256:
        return False
    for rel, expected in CNC_DDRAW_SHADERS.items():
        path = os.path.join(ddraw_dir, rel)
        if not os.path.isfile(path) or sha256_file(path) != expected:
            return False
    return True


if verify_only:
    if not verify_ddraw():
        sys.exit(f"error: ddraw.dll missing or SHA-256 mismatch in {ddraw_dir}")
    print(f"[OK] Verified cnc-ddraw ({CNC_DDRAW_VERSION}, {CNC_DDRAW_LICENSE}).")
    sys.exit(0)

if not force and verify_ddraw():
    print(f"[OK] profiles/common/ddraw/ddraw.dll already verified ({CNC_DDRAW_VERSION}, sha256={CNC_DDRAW_DLL_SHA256[:16]}...)")
else:
    print(f"==> Fetching cnc-ddraw {CNC_DDRAW_VERSION} ({CNC_DDRAW_LICENSE}) from {CNC_DDRAW_URL} ...")
    os.makedirs(ddraw_dir, exist_ok=True)
    zdata = urllib.request.urlopen(CNC_DDRAW_URL, timeout=60).read()
    actual_zip_sha = hashlib.sha256(zdata).hexdigest()
    if actual_zip_sha != CNC_DDRAW_ZIP_SHA256:
        sys.exit(f"error: cnc-ddraw.zip SHA-256 mismatch: expected {CNC_DDRAW_ZIP_SHA256}, got {actual_zip_sha}")
    zf = zipfile.ZipFile(io.BytesIO(zdata))
    dll_bytes = zf.read("ddraw.dll")
    actual_dll_sha = hashlib.sha256(dll_bytes).hexdigest()
    if actual_dll_sha != CNC_DDRAW_DLL_SHA256:
        sys.exit(f"error: extracted ddraw.dll SHA-256 mismatch: expected {CNC_DDRAW_DLL_SHA256}, got {actual_dll_sha}")
    dll_path = os.path.join(ddraw_dir, "ddraw.dll")
    with open(dll_path, "wb") as f:
        f.write(dll_bytes)
    print(f"[OK] Installed profiles/common/ddraw/ddraw.dll ({len(dll_bytes)} bytes, sha256={actual_dll_sha[:16]}...)")
    for rel, expected in CNC_DDRAW_SHADERS.items():
        data = zf.read(rel)
        actual = hashlib.sha256(data).hexdigest()
        if actual != expected:
            sys.exit(f"error: extracted {rel} SHA-256 mismatch: expected {expected}, got {actual}")
        dest = os.path.join(ddraw_dir, rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        with open(dest, "wb") as f:
            f.write(data)
    print(f"[OK] Installed {len(CNC_DDRAW_SHADERS)} screen-filter shaders under profiles/common/ddraw/Shaders")
PY
