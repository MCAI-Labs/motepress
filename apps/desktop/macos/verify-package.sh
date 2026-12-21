#!/bin/bash
# Local RC gate for a trusted candidate. No profiles, live credentials or jobs.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../../.."
app="${1:?absolute path to a trusted MotePress.app}"
[[ "$app" = /* && "${app##*/}" == "MotePress.app" ]]
bash apps/desktop/macos/check-signature.sh "$app"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export HOME="$root/home"
mkdir "$HOME"
bin="$app/Contents/MacOS"
version=$(awk -F '"' '/^version = "/ {print $2;exit}' Cargo.toml)
test "$("$bin/motepress-desktop" --version)" = "motepress-desktop $version"
test "$("$bin/motepress" --version)" = "motepress $version"
python3 -I -B tools/verify/desktop_fixtures.py "$root/fixtures"
work="$root/work"
for i in 1 2 3; do
    "$bin/motepress" --workspace "$work" import "$root/fixtures/$i.md"
done
"$bin/motepress" --workspace "$work" schedule plan "$root/fixtures/1.md" --at '2099-01-06 20:00'
"$bin/motepress" --workspace "$work" verify schedule WX-001 --article "$root/fixtures/1.md" --after 5m
inventory() {
    (cd "$work" && find . -type f -exec shasum -a 256 {} \; | LC_ALL=C sort)
}
inventory > "$root/before"
python3 -I -B tools/verify/desktop_restart.py "$bin/motepress-desktop" "$work" "$work"
"$bin/motepress-desktop" --workspace "$work" --verify-ui "$root/ui"
for id in WX-001 WX-002 WX-003; do
    for theme in blue-lab paper-letter terminal-night jade-minimal comic-story wechat; do
        test -s "$root/ui/$id-$theme.html"
    done
done
inventory > "$root/after"
cmp "$root/before" "$root/after"
echo "Offline RC $version · original inventory unchanged"
