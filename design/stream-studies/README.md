# Cantrip stream studies

**A is the selected desktop treatment**, especially for editing. B and C remain available for comparison.

![The same moment of editing in A, B and C](preview.png)

All three studies use the Mac indicator renderer, the same repeating microphone level fixture and the same clock. There is no recording or network request. Every active stage carries particles from the left tip to the right. The name and clock appear below the tips, leaving the particles at full width. Delivery sends a warm glint through the stream and lets the particles disperse.

| Study | Listening | Transcribing | Editing |
| --- | --- | --- | --- |
| A | Three loose threads move over and under one another. | Blue strands pass through a moving pinch point. | Amber and pearl highlights travel along overlapping waves. |
| B | The stroke thickens and thins as a pulse passes. | The pulse separates into fine parallel lines. | Short glints ride a tighter red wave. |
| C | Grains gather into a drifting plume. | Blue light moves through the fine spray. | A warm front of bright grains passes through the plume. |

## Watch

Run `design/stream-studies/render.sh` at the repository root on a Mac with the Cantrip build dependencies, Python 3, Swift and FFmpeg with libx264. It writes two files to `dist/streams/`.

- Open **Cantrip-streams.html** in a browser. The movie, fonts and controls work offline. Click a row or press A, B or C to isolate it. Press Escape to compare again. Use the arrows to step a frame and Repeat to loop a chapter. Actual size shows the native layout in points at 100% browser zoom on a Mac. With Reduce Motion the page starts paused.
- **Cantrip-comparison.mp4** plays the same sequence at 60 fps with a header identifying the mode and stage.

The first take switches between Audio (amber and red), Raw (loose blue and red), Clean (fine pearl and blue) and Elevate (all three colors) every three seconds. Check whether each stays recognizable when its name fades. Transcription starts at 12 seconds, editing at 16 and delivery at 20. A second take starts at 21 and saves a WAV at 23. During processing the colors identify the task. The mode in the comparison header is a viewing aid.

## Implementation

The ignored `rune_hud_frames` fixture renders A with [the production shader](../../src/rune_hud/wisp.wgsl). It substitutes [the comparison paths](current.wgsl) for B and C at test time. The [timeline](../../src/rune_hud/tests/streams.rs) supplies a synthetic meter and normal mode and stage events. No preference or listener changes are required.

To inspect a single study, run the following from the repository root. Use `--ignored` in place of `--run-ignored only` if cargo-nextest is absent.

```sh
CANTRIP_STREAM_STUDY=b CANTRIP_STREAM_STILLS=1 \
  HEX_HUD_THEME=light HEX_HUD_REDUCE_MOTION=1 CANTRIP_HUD_SCALE=1 \
  HEX_HUD_FRAMES="$PWD/dist/streams/light-b" \
  scripts/check --run-ignored only rune_hud_frames
```

The sampled stills retain their original frame numbers. They exercise the native reduced-motion behavior separately from the gallery's playback controls. The preview above is the comparison movie at 18.4 seconds.
