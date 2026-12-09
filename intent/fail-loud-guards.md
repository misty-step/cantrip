---
surface: cli:cantrip
covers: [DESIGN.md, specs/cantrip_tape.qnt, crates/app/src/ui, crates/app/src/platform, crates/app/src/net.rs, crates/core/src/speech.rs]
checks:
  - npx --yes @informalsystems/quint test specs/cantrip_tape.qnt
---
# Fail-loud guards

## Journey

Speak and see the waveform move and provisional words appear in the HUD.
Mute or disconnect the selected microphone. At 1.5 seconds the HUD sounds an
alarm and turns crimson. If a recognizer returns nonsense, the banner names
the failure and shows the next provider or the take's Re-Transcribe action.

## Contracts

- A flat, muted, disconnected or silent wrong input raises the Dead-Mic Alarm
  at 1,500 ms, including when callbacks cease. The HUD identifies the bound
  microphone so the speaker can spot a wrong device that still carries signal.
- Live streaming words show what recognition hears while the user is speaking.
  Provisional words never trigger insertion into the destination.
- More than 30 seconds of active speech yielding fewer than five words, a
  Whisper repetition loop, an empty reply or a provider failure rejects the
  candidate. The original WAV and accepted chunks stay on disk.
- Rejection is visible. Cantrip retries the chunk across available Deepgram
  Nova-3, OpenRouter and ElevenLabs STT providers. Exhaustion raises a crimson
  Loud-Error pill naming the failure. The pill is loud but never sticky: it
  fades after 10 seconds, or at once on its `×`, a click or Escape. The take
  keeps its one-click Re-Transcribe in the popover's recovery row, and a
  relaunch never raises a pill for an earlier failure.
