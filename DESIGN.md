# Cantrip visual language

An instrument beside a terminal. The window should feel quiet at rest and unmistakably alive when the microphone is open. The characteristic image is sound drawn in fine, dithered filaments of light. Render its light with a repeatable ordered halftone, like a two-ink print. Keep the text side clear. Preserve sharp dots at native and high pixel density. Use the motif sparingly in the overview and empty states. Reading a long transcript must be as comfortable as reading plain text.

## Mark

Use the same stepped ivory C and four-point vermilion spark on the website, favicon and Mac app tile. At 18 points the menu bar keeps the silhouette in a transparent system template. A solid dot replaces the spark during meeting recording. The website SVG is the master drawing.

Regenerate the app tile and menu templates from [the master mark](site/cantrip/mark.svg) with `swift scripts/generate-cantrip-icons.swift` on macOS.

## Composition

Use the Paper Radio layout in [dark](tests/golden/rune-cantrip-settings-dark.png) and [light](tests/golden/rune-cantrip-settings-light.png) appearances. A bold Cantrip wordmark shares the masthead with General, History and Meetings. Underline the selected label in vermilion. Leave 12 points of horizontal breathing room inside the hover surface on both sides of each destination and More settings. Keep the same bounds for hover, press and keyboard focus. Align the horizontal rules, artwork and controls with the same outer margins. At 860 × 560 the shortcut, privacy choices, style and backup status fit in a working setup. Compress the print if a missing key needs immediate attention. Allow vertical scrolling for extra controls and alerts.

General pairs the listening status and clickable shortcut with a print of the same filaments as the live indicator. Keep the masthead clear of native window controls and align the padded shortcut with the status text. Give the visible Ready strands a slow ripple. Keep the text still. Use short fades for hover and page entry, a light press response on actions, and immediate list selection. Honor Reduce Motion throughout. Let the glints shift with recording and processing. Omit healthy credentials and pipeline diagrams. Show only incomplete setup the chosen route actually needs. An unassigned shortcut gets a visible Set shortcut action.

Under Cloud access, pair transcription and editing switches with plain descriptions of the data each can send. Group vocabulary and the output style under Dictation. Show the effective route, including local processing when cloud access is withheld. Keep optional model overrides one disclosure away. Visualize only activity available in retained History. Empty or unavailable data stays quiet.

Two equal columns share a fine vertical rule between permissions. Pair Vocabulary with Raw, Clean or Elevate. More settings reveals the model pickers, microphone, shortcut behavior, language, archive and a setup prompt to copy for an agent. Surface the model pickers immediately if a required key is missing. Put providers under model names. The footer reports what is saved and whether offline processing is ready. The seven marks below it count minutes recorded in retained History, with today at the right.

[Speech](tests/golden/rune-cantrip-cloud-picker-light.png) and [Cleanup](tests/golden/rune-cantrip-cleanup-picker-dark.png) share a single search sheet. Keep the search and provider filters above scrolling results, and local readiness below. Each result shows a human name, an unambiguous model ID and its provider. Pin the active choice first when available and mark it in words and ink. Pair each source with its own count or problem. Keep one responsive when the other is loading.

History uses search above a time-ordered list and a wider reading column. Use typographic hierarchy for the result, original, prior versions and provenance. Keep Copy close to the result. Destructive actions require confirmation and must be distinguishable from Copy. Meetings favor readable prose and timestamps linked to the source. When cloud transcription can receive a call, say so in the setup hint and a quiet line above the recordings or meeting settings. A saved recording without transcript text offers Reveal files in the detail toolbar.

## Materials

Use warm charcoal (#22231F), cream text (#F5F0DF), muted olive grey (#B5B4A7) and vermilion (#FF774C) in dark mode. Light mode pairs ivory paper (#F1EEE3) with dark ink (#22251E) and burnt orange (#B43914). Give model selectors a shallow bevel. Use a system sans face, bold display type, semibold labels, regular body copy and a distinct keycap. Work on a four-point rhythm with modest corner radii, single-pixel separators and consistent insets. Pair color with text for every state.

## Dictation in motion

The [native indicator](design/cantrip-gallery/cantrip-hud.mp4) feels like a small spell suspended over the current document. Three uneven filaments of vermilion, gold and violet cross freely. A syllable lifts the crests and leaves a short trail of light. Tiny four-point glints drift outward. The outermost squares disappear into the desktop. Keep the space between strands transparent. There is no plate, background grid, border or recording lamp. Dark edges follow individual sparks and characters on light surfaces.

Reserve 288 × 62 points, with the full height clear of the camera when applicable. Reserve a central spark for completion. When no microphone signal is detected, flatten the strands and show “No audio” with the elapsed clock, even without hover or motion. During recognition split the waves into finer parallel lines. Cleanup brings out vertical bands of light. Saving leaves a tighter amber ripple. Let the light subside in place on completion. Reserve the cross for failure. For roughly 1.5 seconds after hands-free keyboard activation and each switch, set Audio, Raw, Clean or Elevate beside an elapsed clock below the strands. Fade only the caption and keep the strands in place. On Mac, reveal the clock and any mode for as long as the pointer rests on the strands or its caption. Keep the pointer available to the app beneath it. Use steady tabular digits, crisp contrasting edges over both paper and ink, and a fixed clock position as the selection changes. On Mac, held dictation stays copy-free until hover. Hosts without hover support keep the long-take clock after five seconds. Respect Reduce Motion with immediate caption changes. Use small mixed-case Inter captions with warm white tabular digits and a fine ink outline. For longer jobs show Speech, Editing or Saving after two seconds, adding elapsed waiting time after five. In Reduce Motion hold each stage still and show its processing label immediately. Keep the window click-through. Explicit Glass and Classic preferences retain their own shapes.

## Output shortcuts

Group Audio file, Raw transcript, Clean and Elevate in More settings. Use the same shortcut recorder and conflict feedback as the ordinary dictation key. Distinguish them from Paste last. Beneath the Mac bindings, explain how to start, switch and finish. If the main key is either Option, mention tapping both Option keys to cycle. Explain that Audio file bypasses transcription and requires a destination that accepts WAV attachments. Keep unassigned shortcuts quiet and optional.

## Acceptance

Render light and dark, smallest supported width and normal desktop size. Inspect idle, listening, missing access, unavailable provider, active processing, partial recovery, empty History, long transcript, search miss and meeting setup. Check keyboard traversal, accessible labels, high contrast, reduced motion, long translated labels and display scaling. Keep reference images free of account names, local paths, window titles and real speech.

## Website

Use Manaburn’s paper and slate, Instrument Serif display type, IBM Plex Sans body text, tabular Plex Mono time, ink pill actions and System, Light and Dark preferences. The heading “Say it once.” ends in vermilion italic. Keep the stepped C and vermilion spark in the app tile. Pair it with the tight Plex Sans wordmark on the site. Let free dithered filaments cross the width of the paper, without a fixed star at their intersection. Echo them on the ink footer alongside an oversized Cantrip signature and grouped links. Provide a pause control and respect reduced motion. Use the shared Manaburn feedback stylesheet for native controls. Move the ink behind the selected output and ease each new example into place. Reveal the current phrase and elapsed sound together. Give copy, retry and failure a visible response even when motion is off. Use the Cantrip mark throughout and the official GitHub mark for the repository.

Pair the playable synthetic voice and its waveform with the paste result. Make the four modes the controls for one example. Show the native indicator separately in the guide. Lead each section with its own heading, free of category labels, numbers and decorative preambles. Put the current desktop downloads in reach from the hero and footer. Lead the comparison with Hex. Use two short paragraphs per tool, in our own voice. Use a list of tools next to one readable comparison, with a direct link per choice and sources beside the claims. Keep the reading order when stacked on a narrow screen. Put package versions first on the release page.

Show long-take progress in a compact paper or ink strip with a segmented meter, the stage and a part count. Keep notices in the same typography. Give a failure a vermilion warning symbol and neutral, readable text.
