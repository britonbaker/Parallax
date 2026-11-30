#!/usr/bin/env bash
# Rebuild Parallax's raster icons from their SVG masters.
#
# Needs: rsvg-convert (librsvg), magick (ImageMagick 7), oxipng.
#   Debian/Ubuntu: apt install librsvg2-bin imagemagick oxipng
#   Arch:          pacman -S librsvg imagemagick oxipng
#   macOS:         brew install librsvg imagemagick oxipng
#
# Not rebuilt here, because they are renders of Bead in 3D rather than drawings:
#   brand/avatar.png, brand/social-preview.png, client/app-macos-1024.png, client/app-macos.icns,
#   gateway/favicon.ico, gateway/favicon-32.png, gateway/favicon-180.png.
# They come from the WebGL Bead on the Parallax brand page and are stored as 256-colour PNGs (see README.md).
set -euo pipefail
cd "$(dirname "$0")"

png() { rsvg-convert -w "$3" -h "$3" "$1" -o "$2"; }            # master, output, size
ico() { local out=$1 src=$2; shift 2; local t=(); for s in "$@"; do png "$src" "/tmp/px-$s.png" "$s"; t+=("/tmp/px-$s.png"); done; magick "${t[@]}" "$out"; }

# gateway (web GUI)
png gateway/icon.svg gateway/icon-192.png 192
png gateway/icon.svg gateway/icon-512.png 512
png gateway/icon-maskable.svg gateway/icon-maskable-512.png 512
rsvg-convert -w 180 -h 180 -b '#161517' gateway/icon.svg -o gateway/apple-touch-icon.png

# desktop client app icon (the glow drawing)
png client/app-macos.svg client/app-macos-glow-1024.png 1024
for s in 16 22 24 32 48 64 128 256 512; do png client/app.svg "client/app-linux-$s.png" "$s"; done
ico client/app-windows.ico client/app.svg 16 20 24 32 40 48 64 256

# tray and menu bar
for st in connected connecting disconnected attention; do
  png "client/tray/tray-$st.svg" "client/tray/tray-$st-macos.png" 18
  png "client/tray/tray-$st.svg" "client/tray/tray-$st-macos@2x.png" 36
  for tone in dark light; do
    for s in 16 22 24 32 48; do png "client/tray/tray-$st-linux-$tone.svg" "client/tray/tray-$st-linux-$tone-$s.png" "$s"; done
    ico "client/tray/tray-$st-windows-$tone.ico" "client/tray/tray-$st-linux-$tone.svg" 16 20 24 32 40 48
  done
done

oxipng -o 4 --strip safe -r .
