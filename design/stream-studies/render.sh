#!/bin/bash
# Generate offline comparisons from the native Mac renderer.
set -euo pipefail
cd "$(dirname "$0")/../.."
study=design/stream-studies
out=dist/streams
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$out"

ignored=(--ignored)
if command -v cargo-nextest >/dev/null; then
    ignored=(--run-ignored only)
fi
unset HEX_HUD_TUNING HEX_HUD_DUMP HEX_HUD_BACKGROUND HEX_HUD_EARS
unset CANTRIP_HUD_SCALE CANTRIP_STREAM_STILLS HEX_HUD_REDUCE_MOTION HEX_HUD_THEME
for name in a b c; do
    HEX_HUD_FRAMES="$scratch/$name" CANTRIP_STREAM_STUDY="$name" \
        scripts/check "${ignored[@]}" rune_hud_frames
done

bash "$study/encode.sh" "$scratch" "$scratch/streams.mp4"
python3 "$study/package.py" "$scratch/streams.mp4" "$out/Cantrip-streams.html"
swift "$study/reel.swift" "$scratch/streams.mp4" "$out/Cantrip-comparison.mp4"
echo "$out/Cantrip-comparison.mp4"
