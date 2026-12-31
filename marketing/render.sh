#!/bin/bash
# Renders video.mp4. To rename the app, change "name" in script.json and run this again.
#   ./render.sh              the whole video
#   ./render.sh 2.5,10,30    only stills at those seconds, for checking
# Needs uv, Node 22+, ffmpeg and Google Chrome. The first run downloads the voice model and PyTorch (about 1 GB).
set -euo pipefail
cd "$(dirname "$0")"
CACHE="${VIDEO_CACHE:-$HOME/Library/Caches/dictation-video}"
BUILD="$CACHE/build"; PY="$CACHE/venv/bin/python"; FF="${FFMPEG:-/opt/homebrew/bin/ffmpeg}"
export HF_HOME="$CACHE/hf" PYTHONWARNINGS=ignore PYTHONDONTWRITEBYTECODE=1
mkdir -p "$BUILD"
if [ ! -f "$CACHE/ready" ]; then
  uv venv --python 3.12 --allow-existing "$CACHE/venv"
  uv pip install --python "$PY" "kokoro==0.9.4" "torch==2.7.1" soundfile scipy \
    "https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl"
  touch "$CACHE/ready"
fi

"$PY" voice.py script.json "$BUILD"
node -e 'const fs=require("fs"),b=process.argv[1];eval(fs.readFileSync("cues.js","utf8"));fs.writeFileSync(b+"/cues.json",JSON.stringify(makeCues(JSON.parse(fs.readFileSync(b+"/timeline.json"))),null,1))' "$BUILD"
"$PY" sound.py "$BUILD"
node render.mjs "$BUILD" ${1:+"$1"}
if [ -n "${1:-}" ]; then echo "Stills are in $BUILD/stills"; exit; fi

# Loudness: measure, then apply one fixed gain with a peak limit.
I=$("$FF" -hide_banner -i "$BUILD/mix.wav" -af loudnorm=print_format=json -f null - 2>&1 | sed -n 's/.*"input_i" : "\(.*\)".*/\1/p')
GAIN=$(awk "BEGIN{print -13.8 - ($I)}")
"$FF" -hide_banner -loglevel error -y -framerate 30 -i "$BUILD/frames/%05d.jpg" -i "$BUILD/mix.wav" \
  -vf "scale=1920:1080:flags=lanczos+accurate_rnd+full_chroma_int+full_chroma_inp,format=gbrp,scale=out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p" \
  -af "volume=${GAIN}dB,aresample=192000,alimiter=limit=0.8:level=false:attack=4:release=60,aresample=48000" \
  -c:v libx264 -preset slow -crf 16 -profile:v high -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
  -c:a aac -b:a 256k -movflags +faststart -shortest video.mp4
echo "Wrote $PWD/video.mp4"
