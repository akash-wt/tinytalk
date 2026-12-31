#!/bin/bash
# Renders docs/open.gif, which shows how to open the app the first time. Needs Node 22+, ffmpeg and Google Chrome.
#   ./open.sh          the GIF
#   ./open.sh 1,5      only stills at those seconds, for checking
set -euo pipefail
cd "$(dirname "$0")"
BUILD="${VIDEO_CACHE:-$HOME/Library/Caches/dictation-video}/open"; FF="${FFMPEG:-ffmpeg}"
mkdir -p "$BUILD"
echo '{"duration":13.6}' > "$BUILD/timeline.json"; echo '[]' > "$BUILD/levels.json"
PAGE=open.html WIDTH=960 HEIGHT=720 SCALE=1 node render.mjs "$BUILD" ${1:+"$1"}
if [ -n "${1:-}" ]; then echo "Stills are in $BUILD/stills"; exit; fi
"$FF" -loglevel error -y -framerate 30 -i "$BUILD/frames/%05d.jpg" \
  -vf "fps=15,split[a][b];[a]palettegen=max_colors=96:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" ../docs/open.gif
"$FF" -loglevel error -y -framerate 30 -i "$BUILD/frames/%05d.jpg" -c:v libx264 -crf 18 -vf format=yuv420p -movflags +faststart "$BUILD/open.mp4"
rm -rf "$BUILD/frames"
echo "Wrote docs/open.gif and $BUILD/open.mp4"
