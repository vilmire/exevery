"""Use the same bundled launcher schemes as the native shell before signing."""
import json
from pathlib import Path
import plistlib
import sys

source = Path(__file__).resolve().parents[1] / "apps/macos-shell/Sources/ExeveryMacShellCore/launcherSettings.json"
rows = json.loads(source.read_text())
schemes = [scheme for row in rows for scheme in row["schemes"]]
target = Path(sys.argv[1])
plist = plistlib.loads(target.read_bytes())
plist["CFBundleURLTypes"] = [{
    "CFBundleURLName": "Windows game launcher links",
    "CFBundleTypeRole": "Viewer",
    "CFBundleURLSchemes": schemes,
}]
target.write_bytes(plistlib.dumps(plist, sort_keys=False))
