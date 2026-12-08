#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# iatop — created by Elías Molins · https://github.com/eliasmolins/iatop
#
# Renders iatop in a real terminal (alacritty inside a virtual X display) and saves a PNG, to check the design
# exactly as it looks. Needs xvfb-run, alacritty, xdotool and ImageMagick's `import`.
#
#   scripts/capture.sh out.png [columns rows] [iatop args…]
#   scripts/capture.sh docs/screenshot.png 160 48 --muestras
# IATOP_CAPTURE_WAIT=30 waits longer before the shot (more history in the graphs).
S=$(readlink -f "${1:-capture.png}"); C=${2:-160}; F=${3:-48}; shift 3 2>/dev/null
D=$(dirname "$(dirname "$(readlink -f "$0")")")
xvfb-run -a -s "-screen 0 2400x1400x24" bash -c '
  LIBGL_ALWAYS_SOFTWARE=1 alacritty --title iatop-capture -o "window.dimensions.columns='"$C"'" -o "window.dimensions.lines='"$F"'" \
    -o "font.normal.family=\"DejaVu Sans Mono\"" -o font.size=10 -e "$0" "$@" &
  P=$!; sleep ${IATOP_CAPTURE_WAIT:-6}; xdotool mousemove 2399 1399
  import -window "$(xdotool search --name iatop-capture | head -1)" "'"$S"'"; kill $P' "$D/target/release/iatop" "$@"
echo "$S"
