#!/usr/bin/env bash
# Run in the source root. Writes large masters for tools/pack-hud.py.
set -eu
# The static Open Sans files, not the variable font.
fonts=${OPEN_SANS_DIR:-/usr/share/fonts/truetype/open-sans}
draw_type() {
    local text=$1 name=$2 w=$3 h=$4 font=$5 size=$6
    magick -size "$((w*8))x$((h*8))" xc:none -font "$fonts/OpenSans-$font.ttf" \
      -fill white -pointsize "$((size*8))" -gravity center -annotate +0+0 "$text" \
      -trim +repage -background none -gravity center -extent "$((w*8))x$((h*8))" \
      -filter Lanczos -resize "$((w*4))x$((h*4))!" -channel RGB -evaluate set 100% +channel \
      -strip "PNG32:assets/race/$name.png"
}
for digit in {0..9}; do draw_type "$digit" "$digit" 71 107 Semibold 80; done
draw_type mph center-mph 130 31 Regular 21
draw_type km/h center-kmh 130 31 Regular 21
