#!/bin/sh
# Installs or updates TinyTalk: downloads the latest release and puts it in Applications.
set -eu
URL=${TINYTALK_DMG:-https://github.com/akash-wt/tinytalk/releases/latest/download/TinyTalk.dmg}
APPS=${TINYTALK_DIR:-/Applications}

fail() { echo "TinyTalk: $1" >&2; exit 1; }
[ "$(uname -s)" = Darwin ] || fail "this app is for Macs."
[ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] || fail "needs an Apple Silicon Mac (M1 or newer)."
[ "$(sw_vers -productVersion | cut -d. -f1)" -ge 13 ] || fail "needs macOS 13 or later."
if pgrep -qf "$APPS/TinyTalk.app/Contents/MacOS/"; then
  fail "it is running. Quit it from the menu bar, then try again."
fi

tmp=$(mktemp -d)
cleanup() { hdiutil detach -quiet "$tmp/disk" 2>/dev/null || true; rm -rf "$tmp/TinyTalk.dmg" "$tmp/old.app"; }
trap cleanup EXIT
echo "Downloading TinyTalk..."
curl -fL --progress-bar -o "$tmp/TinyTalk.dmg" "$URL" || fail "the download failed."
mkdir "$tmp/disk"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/disk" "$tmp/TinyTalk.dmg" 2>/dev/null || fail "the download is damaged."
codesign --verify --deep --strict "$tmp/disk/TinyTalk.app" || fail "the download is damaged."

new="$APPS/.TinyTalk-new.app"
rm -rf "$new"
ditto "$tmp/disk/TinyTalk.app" "$new"
[ ! -e "$APPS/TinyTalk.app" ] || mv "$APPS/TinyTalk.app" "$tmp/old.app"
mv "$new" "$APPS/TinyTalk.app"
echo "Installed in $APPS. Opening TinyTalk: allow the microphone, then follow its steps to allow typing."
[ -n "${TINYTALK_DIR:-}" ] || open "$APPS/TinyTalk.app"
