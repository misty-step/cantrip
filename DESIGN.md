# Cantrip visual language

Cantrip is the voice of the Misty Step family. Start with Manaburn’s Currents. Use a sweep of ink to describe a voice. Exclude paper cutouts and collage. The window should feel quiet at rest and unmistakably alive when the microphone is open. The characteristic image is sound drawn in fine, dithered filaments of light. Render the recording signal with Stipple, the scattered ink treatment chosen in Current studio. Keep the text side clear. Preserve sharp dots at native and high pixel density. Use the motif sparingly in the overview and empty states. Reading a long transcript must be as comfortable as reading plain text.

## Mark

The Cantrip C is drawn from three tapered currents. Use the same silhouette in the app, the menu bar and the website. Use vermilion for the signature. The app tile puts it on dark slate. At menu bar sizes use one ink and keep a separate recording indicator. The website SVG is the master drawing.

Regenerate the app tile and menu templates from [the master mark](site/cantrip/mark.svg) with `swift scripts/generate-cantrip-icons.swift` on macOS.

## Shared assets

[Manaburn roles](site/cantrip/manaburn/roles.json) specify color, font faces, fallback families, timing and easing for the revision in [the site guide](site/README.md). When advancing the kit, copy its corresponding native faces from `src/native` into `assets/fonts`. Rune supplies Plex Mono and the Inter fallback on desktop. The iPhone app bundles its own mono face. Keep the accompanying OFL notices. Rebuild the HUD glyph strip with `swift scripts/generate-readout.swift`. Check both appearances with `scripts/check manaburn_palette manaburn_fonts`.

## Composition

Use the Manaburn desktop layout in [dark](tests/golden/rune-cantrip-settings-dark.png) and [light](tests/golden/rune-cantrip-settings-light.png) appearances. A serif Cantrip signature beside the mark shares the masthead with General, History and Meetings. Underline the selected label in vermilion. Leave 12 points of horizontal breathing room inside the hover surface on both sides of each destination and More settings. Keep the same bounds for hover, press and keyboard focus. Align the horizontal rules, artwork and controls with the same outer margins. At 860 × 560 the shortcut, privacy choices, style and backup status fit in a working setup. Compress the print if a missing key needs immediate attention. Allow vertical scrolling for extra controls and alerts.

In More settings, put Prompts and reasoning beside the editing choices. Use a wide sheet with Clean and Elevate tabs, a generous plain text area, a quiet reset action and one Save button. Label reasoning choices with their actual model names. Keep the draft open if a save fails. Show the instructions the model receives before vocabulary is appended.

Setup shares the voice print with General. Let the circular download meter give way to the C in the permissions guide and on completion. Keep the disclosure centered near the foot of the current window, including when setup is replayed at a different size.

General gives API keys a plainly named entry alongside model choices. Show Gemini and OpenRouter separately and explain how to get and save a key without exposing it. A saved key and a verified provider are different states.

General pairs the listening status and clickable shortcut with a print of the same filaments as the live indicator. Keep the masthead clear of native window controls and align the padded shortcut with the status text. Give the visible Ready strands a slow ripple. Keep the text still. Use short fades for hover and page entry, a light press response on actions, and immediate list selection. Honor Reduce Motion throughout. Let the ink draw together during recording and spread out into legible strands during processing. Omit healthy credentials and pipeline diagrams. Show only incomplete setup the chosen route actually needs. An unassigned shortcut gets a visible Set shortcut action.

Under Cloud access, pair transcription and editing switches with plain descriptions of the data each can send. Group vocabulary and the output style under Dictation. Show the effective route, including local processing when cloud access is withheld. Keep optional model overrides one disclosure away. Visualize only activity available in retained History. Empty or unavailable data stays quiet.

Two equal columns share a fine vertical rule between permissions. Pair Vocabulary with Raw, Clean or Elevate. More settings reveals the model pickers, microphone, shortcut behavior, language, archive and a setup prompt to copy for an agent. Surface the model pickers immediately if a required key is missing. Put providers under model names. The footer reports what is saved and whether offline processing is ready. The seven marks below it count minutes recorded in retained History, with today at the right.

[Speech](tests/golden/rune-cantrip-cloud-picker-light.png) and [Cleanup](tests/golden/rune-cantrip-cleanup-picker-dark.png) share a single search sheet. Keep the search and provider filters above scrolling results, and local readiness below. Each result shows a human name, an unambiguous model ID and its provider. Pin the active choice first when available and mark it in words and ink. Pair each source with its own count or problem. Keep one responsive when the other is loading.

History uses search above a time-ordered list and a wider reading column. Use typographic hierarchy for the result, original, prior versions and provenance. Keep Copy close to the result. Destructive actions require confirmation and must be distinguishable from Copy. Meetings favor readable prose and timestamps linked to the source. When cloud transcription can receive a call, say so in the setup hint and a quiet line above the recordings or meeting settings. A saved recording without transcript text offers Reveal files in the detail toolbar.

## Materials

Use Manaburn’s tokens. Paper pairs #ECE7DB and #F3EFE5 with #1B1A16 ink, #5E5A4F secondary text and #BB381B small accent text. Slate pairs #0E1115 and #13171C with #ECE8DE ink, #9AA2AB secondary text and #E85B3A vermilion. Use Instrument Serif for display and page titles, IBM Plex Sans for ordinary reading and controls, and IBM Plex Mono for measurements. Keep the display face out of dense rows. Use ink pills for primary actions, flat sheets with hairline rules, 12–16 point corners, a four-point rhythm, and tactile feedback. Pair color with text for every state.

## One Stipple signal

The listening print on iPhone, in desktop settings, in the desktop indicator and on the site comes from [one particle definition](scripts/stipple.py). Regenerate with `python3 scripts/stipple.py` and check drift with `python3 scripts/stipple.py --check`. Scale the 288 × 46 composition to the surface. Use scattered round grains of three inks, with the same seeds, trajectories and taper. A static cover is full signal. Live input controls the crests. Silence collapses to a dotted rule and a readable warning. Reduce Motion fixes the positions while intensity carries the level. No solid ribbons or centerpiece.

On iPhone keep Record one tap away. Put cloud choices behind a single settings button. Show the destination beside each explicit transfer, separate storage from inference and keep local defaults visible. Use ordinary platform controls with the Cantrip paper and slate palettes.

## Dictation in motion

Set the selected mode or current stage in Instrument Serif italic at the leading edge of the signal. Keep the clock on the opposite side, in tabular Plex Mono. Place both captions beneath the tapered ends. Leave room for hours on the clock. Keep labels clear of moving grains, with contrasting edges over paper and ink. A complete backup edit can end with the ordinary delivery gesture. Keep the provider switch in History. Reserve interrupting notices for results that need attention.

The [native indicator](design/cantrip-gallery/cantrip-hud.mp4) floats over the current document. Three uneven filaments of vermilion, gold and slate blue cross freely. A syllable lifts the crests and leaves a short trail of light. Round dots scatter along each crest and taper off at the edges. Keep the space between strands transparent. There is no plate, background grid, border or recording lamp. Dark edges follow individual dots and characters on light surfaces.

Reserve 288 × 62 points, with the full height clear of the camera when applicable. Use the full dynamic range of the shared listening field. Leave the signal alone during speech. Fade the mode and elapsed time into the open space under the ends after hands-free start or a change of mode. Keep the stream at a fixed width and position whether the captions are visible or hidden. On Mac, hovering the field reveals the readout again. Held dictation stays copy-free until hover. Hosts without hover support keep the long-take clock after five seconds. Without microphone input, flatten the signal and keep “No audio” and the live clock visible.

Keep a continuous stippled stream through listening, transcription, editing and WAV delivery. Grains travel from a point at the left to a point at the right, passing above and below one another. Preserve the loose rhythm of live speech and the cooler transcription ink. Change the spacing, motion and color of the traveling light for editing and saving. Avoid orbits, closed loops and infinity shapes. Use [study A](design/stream-studies/README.md) for its three loose filaments and interwoven editing highlights. Audio glows amber and red. Raw scatters red through blue. Clean gathers pearl and blue into fine threads. Elevate uses all three signature inks. Always keep the explicit mode label available. On success send a final warm glint down the same filaments and let the grains disperse without drawing a symbol. Reserve the cross and broken vermilion trails for failure. Continue the same particle movement through stage changes. Keep short jobs pictorial. For longer jobs identify the stage after two seconds and show elapsed wait after five. Keep internal chunk counts and ranges out of every indicator style. With Reduce Motion show the processing label immediately, hold each stream still and use a stationary gold finish. Explicit Glass and Classic preferences retain their own shapes.

## Meetings

Keep the in-call indicator steady through silence and automatic model changes. Reserve dictation notices for personal takes. Report actual transcript gaps in Meetings.

Use the same Stipple and Manaburn typography from the first recording offer through review. Keep the source and consent choices obvious. During a call, keep the compact recording state recognizable even at a glance, with a steady clock and distinct controls for stopping and discarding. Use the system template mark and tabular digits in the Mac menu bar. A recording warning should stay legible over a busy shared screen. Reserve motion for real input or a change of state. After the call, let the title and transcript lead. Keep speaker names distinct and timestamps easy to scan. Never lay artwork behind the words.

## Output shortcuts

Group Audio file, Raw transcript, Clean and Elevate in More settings. Use the same shortcut recorder and conflict feedback as the ordinary dictation key. Distinguish them from Paste last. Beneath the Mac bindings, explain how to start, switch and finish. If the main key is either Option, explain that tapping both Option keys together opens the picker at idle and cycles during a hands-free take. Offer one native menu with Audio file, Raw transcript, Clean and Elevate, in that order. Show a check beside the selected mode and separate Finish. Make the mode label beside the Mac particles clickable when revealed. Keep the clock, signal and surrounding area click-through and leave focus in the destination app. Explain that Audio file bypasses transcription and requires a destination that accepts WAV attachments. Keep unassigned shortcuts quiet and optional.

## Acceptance

Render light and dark, smallest supported width and normal desktop size. Inspect idle, listening, missing access, unavailable provider, active processing, partial recovery, empty History, long transcript, search miss and meeting setup. Check keyboard traversal, accessible labels, high contrast, reduced motion, long translated labels and display scaling. Keep reference images free of account names, local paths, window titles and real speech.

## iPhone

Use the shared Stipple particle field in the [capture panel](ios/Cantrip/Tests/CapturePanel.png). Before a take, let a low, slow current drift below the headline. Pause it off screen. During setup, use a quiet field and name the operation. Give live audio more space, with a serif status, a steady clock, and a clearly identified source. Carry the current through pairing, keeping the camera unobstructed. While recording, show elapsed time in Plex Mono, the actual microphone level in the waveform and a single Stop action. Let the display clock move the grains between meter samples. A syllable lifts and accelerates the signal. A pause lets it settle. Hold the field still when the input falls to zero, and name sustained silence. Under Reduce Motion vary intensity only. Keep the clock, controls and notebook independent of the animation. Keep the keyboard compact. Use the mark to identify Cantrip and give insertion priority over decoration.

Below the iPhone capture panel, lead with the note title and a quiet line of time, length and status. Use the same voice for queue, silence and save failures. Keep the archive searchable. Give an open note one reading surface with selectable versions, explicit copy, audio playback and sharing. Keep recording controls visible during search or navigation. The Live Activity shows recording state and elapsed time without transcript excerpts. Its small print changes with the recording state. Use brief transitions on updates and the system clock for elapsed time. Never simulate a live meter on the Lock Screen.

## Motion studies

[Current studio](design/current-studio/README.md) compares four print techniques, three caption treatments, recovery flows and the native screens. Stipple, Serif and 100% signal are the chosen defaults. Keep the other studies available for comparison.

## Website

Use Manaburn’s paper and slate, Instrument Serif display type, IBM Plex Sans body text, tabular Plex Mono time, ink pill actions and System, Light and Dark preferences. The heading “Say it once.” ends in vermilion italic. Pair the mark with an Instrument Serif wordmark. Make an interactive stippled Currents field the illustration. Let free dithered filaments cross the width of the paper, without a fixed star at their intersection. Echo them on the ink footer alongside an oversized Cantrip signature and grouped links. Provide a pause control and respect reduced motion. Use the shared Manaburn feedback stylesheet for native controls. Move the ink behind the selected output and ease each new example into place. Reveal the current phrase and elapsed sound together. Give copy, retry and failure a visible response even when motion is off. Use the Cantrip mark throughout and the official GitHub mark for the repository.

On Privacy and Terms, pair a short answer and a still Stipple print with a narrow reading column. Keep the two policies one link apart, stack them above the text on phones and use the shared theme control.

Pair the playable synthetic voice and its waveform with the paste result. Make the four modes the controls for one example. Show the native indicator separately in the guide. Lead each section with its own heading, free of category labels, numbers and decorative preambles. Put the current desktop downloads in reach from the hero and footer. Lead the comparison with Hex. Use two short paragraphs per tool, in our own voice. Use a list of tools next to one readable comparison, with a direct link per choice and sources beside the claims. Keep the reading order when stacked on a narrow screen. Put package versions first on the release page.

Reserve the separate progress strip and segmented meter for Classic and Liquid Glass. Keep notices in the same typography. Give a failure a vermilion warning symbol and neutral, readable text.

Offer Account beside API keys on Mac and first in Connections on iPhone. Lead with one action appropriate to the current device. Pair with a temporary QR and a matching fingerprint. Separate provider access, note sharing and the other device’s library. Show pending, retry, storage and disconnect consequences in place.

## Apple continuity

Interleave paired-device notes with local notes by recording date in History and the iPhone library. Use the existing row, timestamp and search controls. Identify the source as iPhone or Mac. Show readable version names, text and a nearby Copy action. Leave transfer bookkeeping out of the recording signal. On Mac, an explicit picker selection can paste a phone transcript. Keep quick paste local. Use a quiet on-demand audio action in shared note detail. A device with no shared notes should look unchanged.
