#!/bin/bash
# Packs the app into TinyTalk.dmg, together with the steps for opening it the first time.
#   ./scripts/make-dmg.sh TinyTalk.app bundle_dmg.sh TinyTalk.dmg
# bundle_dmg.sh is written to target/release/bundle/dmg/ by "cargo tauri build".
# The background is a picture of design/dmg/background.html, and the video comes from marketing/open.sh.
set -euo pipefail
art="$(cd "$(dirname "$0")/../design/dmg" && pwd)"
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
ditto "$1" "$stage/TinyTalk.app"
bash "$2" --volname TinyTalk --background "$art/background.tiff" --window-size 680 528 --icon-size 100 --text-size 13 \
  --icon TinyTalk.app 170 150 --hide-extension TinyTalk.app --app-drop-link 510 150 \
  --add-file "How to open.mp4" "$art/how-to-open.mp4" 560 365 \
  "$3" "$stage"
