#!/bin/sh
# Downloads the files that ship inside the app (English pack + speech detector), checked against known hashes.
set -eu
cd "$(dirname "$0")/../src-tauri/resources"
BASE=https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models
get() {
  [ -f "$1" ] && return 0
  curl -fL --progress-bar -o "$1.gz" "$BASE/$1.gz"
  echo "$2  $1.gz" | shasum -a 256 -c -
  gunzip -f "$1.gz"
}
get en-ru-uk.tzf 5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53
get tinylid.bin 40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876
get silero_vad.onnx 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13
