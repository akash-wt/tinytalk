#!/bin/bash
# Renders tinytalk-vertical.mp4 (1080x1920) and tinytalk-wide.mp4 (1920x1080).
# The app's name is "name" in script.json, shared with render.sh. The lines are in tinytalk.json.
#   ./tinytalk.sh                       both
#   ./tinytalk.sh vertical              one of them (or: wide)
#   ./tinytalk.sh vertical 0,1.2,5      only stills at those seconds, for checking
# Needs the same tools as render.sh; the voice setup is shared with it, so run ./render.sh 1 once first.
set -euo pipefail
cd "$(dirname "$0")"
CACHE="${VIDEO_CACHE:-$HOME/Library/Caches/dictation-video}"
BUILD="$CACHE/tinytalk"; PY="$CACHE/venv/bin/python"; FF="${FFMPEG:-/opt/homebrew/bin/ffmpeg}"
export HF_HOME="$CACHE/hf" PYTHONWARNINGS=ignore PYTHONDONTWRITEBYTECODE=1
[ -f "$CACHE/ready" ] || ./render.sh 1
mkdir -p "$BUILD"
"$PY" voice.py tinytalk.json "$BUILD"
node -e 'const fs=require("fs"),b=process.argv[1];eval(fs.readFileSync("tinytalk_cues.js","utf8"));fs.writeFileSync(b+"/cues.json",JSON.stringify(makeCues(JSON.parse(fs.readFileSync(b+"/timeline.json"))),null,1))' "$BUILD"
"$PY" tinytalk_sound.py "$BUILD"
I=$("$FF" -hide_banner -i "$BUILD/mix.wav" -af loudnorm=print_format=json -f null - 2>&1 | sed -n 's/.*"input_i" : "\(.*\)".*/\1/p')
GAIN=$(awk "BEGIN{print -13.6 - ($I)}")

for kind in ${1:-vertical wide}; do
  if [ "$kind" = vertical ]; then export WIDTH=1080 HEIGHT=1920; else export WIDTH=1920 HEIGHT=1080; fi
  export PAGE=tinytalk.html SCALE=1 BLUR=12 WORKERS="${WORKERS:-4}"
  node render.mjs "$BUILD" ${2:+"$2"}
  if [ -n "${2:-}" ]; then echo "Stills are in $BUILD/stills"; exit; fi
  # Twelve moments are averaged into each frame: that is the motion blur.
  "$FF" -hide_banner -loglevel error -y -framerate 360 -i "$BUILD/frames/%05d.jpg" -i "$BUILD/mix.wav" \
    -vf "scale=flags=lanczos+accurate_rnd+full_chroma_int+full_chroma_inp,format=gbrp,tmix=frames=12,select='eq(mod(n,12),11)',setpts=N/30/TB,scale=out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p" -r 30 \
    -af "volume=${GAIN}dB,aresample=192000,alimiter=limit=0.76:level=false:attack=3:release=50,aresample=48000" \
    -threads 4 -c:v libx264 -preset slow -crf 17 -profile:v high -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
    -c:a aac -b:a 256k -movflags +faststart -shortest "tinytalk-$kind.mp4"
  rm -rf "$BUILD/frames"
  echo "Wrote $PWD/tinytalk-$kind.mp4"
done
