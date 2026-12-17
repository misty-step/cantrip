#!/bin/bash
# Render the same region of the three 2x Mac windows, synchronized to the frame.
set -euo pipefail
input="${1:?Directory with a, b and c frame folders}"
output="${2:?Path of the output MP4}"
args=()
for name in a b c; do
    for ((n = 0; n < 1620; n++)); do
        printf -v frame '%04d.png' "$n"
        if [[ ! -s "$input/$name/$frame" ]]; then
            echo "Missing frame $name/$frame" >&2
            exit 1
        fi
    done
    args+=(-framerate 60 -start_number 0 -i "$input/$name/%04d.png")
done
ffmpeg -v error -y "${args[@]}" \
    -filter_complex '[0:v]crop=640:144:0:56[a];[1:v]crop=640:144:0:56[b];[2:v]crop=640:144:0:56[c];[a][b][c]vstack=inputs=3[v]' \
    -map '[v]' -frames:v 1620 -an -c:v libx264 -threads 4 -crf 15 -preset medium -g 30 \
    -pix_fmt yuv420p -movflags +faststart "$output"
