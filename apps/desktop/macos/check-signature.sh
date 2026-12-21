#!/bin/bash
# Inspect the signed artifacts, not just the input plist.
set -euo pipefail
app="${1:?path to MotePress.app}"
codesign --verify --deep --strict "$app"
python3 - "$app" <<'PY'
from pathlib import Path
import plistlib
import subprocess
import sys

app = Path(sys.argv[1])
info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
if info["CFBundleIdentifier"] != "org.mcai-labs.motepress.desktop" or info["CFBundleExecutable"] != "motepress-desktop":
    sys.exit("unexpected desktop identity")
if "Chrome" not in info.get("NSAppleEventsUsageDescription", ""):
    sys.exit("missing Chrome usage description")
for name in [info["CFBundleExecutable"], "motepress", "MotePressImages", "MotePressPreview"]:
    path = app / "Contents/MacOS" / name
    result = subprocess.run(["codesign", "-d", "--verbose=2", "--entitlements", "-", "--xml", str(path)],
                            capture_output=True, check=True)
    if b"runtime" not in result.stderr:
        sys.exit(f"{name}: hardened runtime missing")
    expected = {"motepress": "cli", "motepress-desktop": "desktop"}.get(name)
    if expected and ("Identifier=org.mcai-labs.motepress."+expected).encode() not in result.stderr.splitlines():
        sys.exit(f"{name}: identifier mismatch")
    rights = plistlib.loads(result.stdout) if result.stdout else {}
    allowed = name in (info["CFBundleExecutable"], "motepress")
    if rights.get("com.apple.security.automation.apple-events", False) is not allowed:
        sys.exit(f"{name}: unexpected Apple Events entitlement")
PY
