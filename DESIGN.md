# Cantrip visual language

An instrument beside a terminal. The window should feel quiet at rest and unmistakably alive when the microphone is open. The characteristic image is a stepped mountain horizon under a vermilion sun. Render its light with a repeatable ordered halftone, like a two-ink print. Keep the text side clear. Preserve sharp dots at native and high pixel density. Use the motif sparingly in the overview and empty states. Reading a long transcript must be as comfortable as reading plain text.

## Mark

Use the same stepped ivory C and four-point vermilion spark on the website, favicon and Mac app tile. At 18 points the menu bar keeps the silhouette in a transparent system template. A solid dot replaces the spark during meeting recording. The website SVG is the master drawing.

Regenerate the app tile and menu templates from [the master mark](site/cantrip/mark.svg) with `swift scripts/generate-cantrip-icons.swift` on macOS.

## Composition

Use the Paper Radio layout in [dark](tests/golden/rune-cantrip-settings-dark.png) and [light](tests/golden/rune-cantrip-settings-light.png) appearances. A bold Cantrip wordmark shares the masthead with General, History and Meetings. Underline the selected label in vermilion. Leave 12 points of horizontal breathing room inside the hover surface on both sides of each destination and More settings. Keep the same bounds for hover, press and keyboard focus. Align the horizontal rules, artwork and controls with the same outer margins. At 860 × 560 the shortcut, both model selectors and the backup status still fit in a working setup. Allow vertical scrolling for extra controls and alerts.

General opens on the Ember Field horizon. A large status and a sentence with a clickable shortcut sit in clear space on the left. The setting sun and overlapping ridges fill the right side, with the light scattering into the paper. Use a few pixel-cut, four-point glints over the ridges to echo the listening spark. Let that light change with recording and transcription. Keep the resting print still and keep all glints away from the text. Keep the silhouette free of towers and the sky clear of text. The [print room](design/cantrip-gallery/prints.html) compares 42 treatments in the same composition. Start with the [six Mist studies](design/cantrip-gallery/prints.html?subject=Mist). Starring a print only affects the gallery. Omit healthy credentials and pipeline diagrams. Show only incomplete setup the chosen route actually needs. An unassigned shortcut gets a visible Set shortcut action.

Two equal columns share a fine vertical rule. Speech pairs a model selector with microphone and vocabulary controls. Cleanup pairs its model selector with a Raw, Clean or Elevate switch and a one-sentence explanation. Put provider names under model names. Draw a small perforated grille opposite each heading. The footer explains what is saved and whether offline processing is ready. More settings discloses language, shortcut behavior, archive and configuration. Keep blocking issues above the fold with an action that resolves them.

[Speech](tests/golden/rune-cantrip-cloud-picker-light.png) and [Cleanup](tests/golden/rune-cantrip-cleanup-picker-dark.png) share a single search sheet. Keep the search and provider filters above scrolling results, and local readiness below. Each result shows a human name, an unambiguous model ID and its provider. Pin the active choice first when available and mark it in words and ink. Pair each source with its own count or problem. Keep one responsive when the other is loading.

History uses search above a time-ordered list and a wider reading column. Use typographic hierarchy for the result, original, prior versions and provenance. Keep Copy close to the result. Destructive actions require confirmation and must be distinguishable from Copy. Meetings favor readable prose and timestamps linked to the source.

## Materials

Use warm charcoal (#22231F), cream text (#F5F0DF), muted olive grey (#B5B4A7) and vermilion (#FF774C) in dark mode. Light mode pairs ivory paper (#F1EEE3) with dark ink (#22251E) and burnt orange (#B43914). Give model selectors a shallow bevel. Use a system sans face, bold display type, semibold labels, regular body copy and a distinct keycap. Work on a four-point rhythm with modest corner radii, single-pixel separators and consistent insets. Pair color with text for every state.

## Dictation in motion

The [native indicator](design/cantrip-gallery/cantrip-hud.mp4) feels like a small spell suspended over the current document. A single ivory spark anchors three uneven filaments of vermilion, gold and violet. A syllable lifts the crests and leaves a short trail of light. Tiny four-point glints drift outward. The outermost squares disappear into the desktop. Keep the space between strands transparent. There is no plate, background grid, border or recording lamp. Dark edges follow individual sparks and characters on light surfaces.

Reserve 288 × 62 points, with the full height clear of the camera when applicable. On release the strands turn into a violet orbit. Cleanup twists the orbit into a gold figure eight. A completed take gathers back into the spark and fades. Failure shows a vermilion cross and FAIL. Keep the spark and its strands intact during a pause. Let their tips curl inward into the orbit as recognition starts. Let the orbit fold over itself during cleanup and collapse with its glints into the central star on completion. For roughly 1.5 seconds after hands-free keyboard activation and each switch, set AUDIO, RAW, CLEAN or ELEVATE beside an elapsed clock below the strands. Fade only the caption and keep the spark in place. On Mac, reveal the clock and any mode for as long as the pointer rests on the spark or its caption. Keep the pointer available to the app beneath it. Use steady tabular digits, crisp contrasting edges over both paper and ink, and a fixed clock position as the selection changes. On Mac, held dictation stays copy-free until hover. Hosts without hover support keep the long-take clock after five seconds. Respect Reduce Motion with immediate caption changes. For direct audio delivery the strands gather into an amber diamond. For longer jobs show TEXT, EDIT or SAVE after two seconds, adding elapsed waiting time after five. In Reduce Motion hold each stage still and show its processing label immediately. Keep the window click-through. Explicit Glass and Classic preferences retain their own shapes.

## Output shortcuts

Group Audio file, Raw transcript, Clean and Elevate in More settings. Use the same shortcut recorder and conflict feedback as the ordinary dictation key. Distinguish them from Paste last. Beneath the Mac bindings, explain how to start, switch and finish. If the main key is either Option, mention tapping both Option keys to cycle. Explain that Audio file bypasses transcription and requires a destination that accepts WAV attachments. Keep unassigned shortcuts quiet and optional.

## Acceptance

Render light and dark, smallest supported width and normal desktop size. Inspect idle, listening, missing access, unavailable provider, active processing, partial recovery, empty History, long transcript, search miss and meeting setup. Check keyboard traversal, accessible labels, high contrast, reduced motion, long translated labels and display scaling. Keep reference images free of account names, local paths, window titles and real speech.
