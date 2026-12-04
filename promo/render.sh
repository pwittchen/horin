#!/bin/sh
# Renders the X.com promo graphics from src/index.html with headless Chrome (2x, retina-sharp).
set -e
cd "$(dirname "$0")"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
render() { # name slide width height
  "$CHROME" --headless=new --disable-gpu --hide-scrollbars --allow-file-access-from-files \
    --force-device-scale-factor=2 --window-size="$3,$4" --virtual-time-budget=2000 \
    --screenshot="$PWD/$1.png" "file://$PWD/src/index.html?s=$2" >/dev/null 2>&1
}
render 01-hero hero 1600 900
render 02-mcp mcp 1600 900
render 03-menubar menubar 1600 900
render 04-keyboard keyboard 1600 900
render 05-themes themes 1600 900
render x-header header 1500 500
ls -lh ./*.png
