#!/bin/sh
# Renders the promo film from src/film.html: frames through headless Chrome, a synthesised soundtrack,
# muxed into horin-on-your-terms.mp4 (1920x1080, 30 fps, H.264 + AAC). Needs Node 22+, Google Chrome and ffmpeg.
set -e
cd "$(dirname "$0")"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
node src/film-render.mjs "$WORK/frames"
node src/film-audio.mjs "$WORK/frames/cues.json" "$WORK/audio.wav"
ffmpeg -v error -y -framerate 30 -pattern_type glob -i "$WORK/frames/f*.jpg" -i "$WORK/audio.wav" \
  -c:v libx264 -preset slow -crf 16 -pix_fmt yuv420p -tune grain \
  -c:a aac -b:a 192k -shortest -movflags +faststart horin-on-your-terms.mp4
ls -lh horin-on-your-terms.mp4
