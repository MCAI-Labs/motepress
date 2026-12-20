#!/bin/bash
# Build locally, without shipping any workspace data.
set -euo pipefail
umask 077
mkdir -p "$1"
dest="$(cd "$1" && pwd)"
test ! -e "$dest/MotePress.app"
cd "$(dirname "$0")/../../.."
cargo build --locked --release -p motepress-desktop -p motepress
exe="$(cargo metadata --locked --no-deps --format-version=1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')/release/motepress-desktop"
version=$("$exe" --version | cut -d' ' -f2)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
icons="$tmp/MotePress.iconset"
app="$tmp/MotePress.app"
mkdir -p "$icons" "$app/Contents/MacOS" "$app/Contents/Resources"
cp tools/verify/audit.mjs "$app/Contents/Resources/"
mkdir "$tmp/runtime"
cp tools/verify/package*.json "$tmp/runtime/"
(cd "$tmp/runtime" && npm ci --ignore-scripts --no-audit --no-fund)
mkdir "$app/Contents/Resources/node_modules"
cp -R "$tmp/runtime/node_modules/playwright-core" "$app/Contents/Resources/node_modules/"
swift apps/desktop/macos/render.swift "$PWD/apps/desktop/icon.svg" "$tmp/source.png"
for size in 16 32 128 256 512; do
    name="$icons/icon_${size}x${size}"
    sips -Z "$size" "$tmp/source.png" --out "$name.png" >/dev/null
    sips -Z "$((size*2))" "$tmp/source.png" --out "$name@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/MotePress.icns"
cp "$exe" "$app/Contents/MacOS/"
cp "$(dirname "$exe")/motepress" "$app/Contents/MacOS/"
codesign --force --sign - "$app/Contents/MacOS/motepress"
swiftc -O apps/desktop/macos/images.swift -o "$app/Contents/MacOS/MotePressImages"
codesign --force --sign - "$app/Contents/MacOS/MotePressImages"
swiftc -O apps/desktop/macos/preview.swift -o "$app/Contents/MacOS/MotePressPreview"
codesign --force --sign - "$app/Contents/MacOS/MotePressPreview"
python3 - "$app/Contents/Info.plist" "$version" <<'PY'
import plistlib, sys
with open(sys.argv[1], 'wb') as out:
    plistlib.dump(dict(CFBundleExecutable="motepress-desktop",
        CFBundleName="MotePress", CFBundleDisplayName="MotePress Desktop",
        CFBundleIdentifier="org.mcai-labs.motepress.desktop",
        CFBundleVersion=sys.argv[2], CFBundleShortVersionString=sys.argv[2],
        CFBundleIconFile="MotePress.icns", CFBundlePackageType="APPL",
        NSHighResolutionCapable=True), out)
PY
codesign --force --sign - "$app"
codesign --verify --strict "$app"
mv -n "$app" "$dest/"
