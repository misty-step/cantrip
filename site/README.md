# Cantrip website

Build the public Cantrip page with Node 22.2+ from the repository root. The build uses no third-party packages, remote data, account credentials or deployment tools.

```sh
node site/scripts/cantrip.mjs
python3 -m http.server 4321 --bind 127.0.0.1 --directory dist/cantrip-site
```

Open [the local preview](http://127.0.0.1:4321/). From `site/`, `bun run build:cantrip` and `bun run preview:cantrip` provide the same build and preview. The static page also opens directly from `dist/cantrip-site/index.html`.

- Edit [the landing page](cantrip/index.html) and [styles](cantrip/style.css). The guide uses six native desktop previews in both themes from `tests/golden/`, with separate illustrations for silent input and activity. The [meeting guide](https://cantrip.mistystep.io/#record-a-meeting) shows opt-in and a live transcript from synthetic calls. Click a step or use the arrow keys to switch the screenshot, then open the image to inspect it at full size.
- Keep the [release index](cantrip/releases.html) at [`/releases`](https://cantrip.mistystep.io/releases). The studio catalog checks for a direct link to a published GitHub tag. Update each package and checksum link alongside its release notes.
- Regenerate the still frame of the animated voice illustration shared with the repository README using `node site/scripts/strands.mjs`. Commit both [dark](cantrip/horizon.png) and [light](cantrip/paper.png) frames when the drawing changes.
- The home page uses a six-second synthetic message made with Kokoro v1.0. The waveform comes from the mono PCM WAV at build time. The three text samples are actual desktop outputs. To reproduce, run `CANTRIP_OFFLINE=1 cantrip transcribe site/cantrip/review.wav --model parakeet_v3 --language en` and pass its result to `CANTRIP_OFFLINE=1 cantrip cloud postproc --mode clean` and `--mode elevate`. Edits depend on the installed model. Keep voice and outputs synthetic, update phrase times with the recording and verify copying each result. The browser requests no microphone access and makes no inference calls.
- The [shared layout](scripts/layout.mjs) embeds the native indicator clip alongside the silent input state. The build copies the [recording frame](../tests/golden/rune-cantrip-recording-dark.png) directly to `listening.png` and uses the native multipart frames for transcription and editing. Regenerate these together with the [motion clip](../docs/cantrip-verification.md#floating-indicator) after changing the indicator. The playback controls sit below the indicator and fall back to native controls without JavaScript. The hero and signature draw the same Stipple field on visible frames, with a still print for reduced motion or disabled scripting. The signature stays on ink in both themes.
- The [Manaburn web kit](cantrip/manaburn/) comes from [Misty Step’s design system](https://github.com/misty-step/manaburn) at revision `776f46565f763addb4b0b4817ddcb10ff2151535`. It includes the MIT and OFL notices. The [native role manifest](cantrip/manaburn/roles.json) remains at `c1ef7f9f2cd562aabbbe52397801916026b9ba28` for desktop palette checks (no longer distributed in the web kit). Copy the upstream `src/` web modules in use, `fonts/` and license together on updates and review the build allowlist. Cantrip uses the shared type, controls, theme and motion. Its own waveform lives in [strands.mjs](cantrip/strands.mjs). Keep all assets local. The GitHub mark is [Primer’s Octicon](https://github.com/primer/octicons/blob/main/icons/mark-github-24.svg) with its MIT notice.
- Keep Hex first on [Why Cantrip?](cantrip/compare.html). Each option links to a section by slug and cites first-party sources. Recheck product claims when changing comparisons. Without scripts the page shows all six sections.
- The build verifies internal links, local assets and referenced documentation. Check the desktop and phone layouts, keyboard focus, platform disclosures and versioned downloads before publication.

For the full website test suite, run `bun install --frozen-lockfile && bun scripts/release-data.ts && bun test` from `site/`. The inherited Hex tests need the generated release data. Cantrip’s build and Worker tests run independently of that feed.

For an optional browser check on an isolated worker with Chrome and the site’s Playwright dependency, run `node site/scripts/check-cantrip-browser.mjs http://127.0.0.1:4321/` against the preview. Set `HEADED=1` for a visible browser. It runs muted Chrome at phone and desktop sizes and checks the native fallbacks with scripts disabled.

## Live Feel

The build keeps the original URLs and writes a copy of the site assets under a digest of their names and contents. Pages reference this snapshot so relative font and module imports stay together. The generated `_headers` grants a year of immutable caching to those exact paths. HTML, old links, missing files and status data still revalidate. Use the Wrangler preview below to exercise these headers. The Python server only checks layout and interaction.

Run `node site/scripts/check-cantrip.mjs "$PREVIEW_URL"` against the matching Worker build for byte parity, redirects, cache headers and conditional GETs. Run the browser check above for scroll and document continuity, including all six guide choices. With the pinned Supercortex checkout and a deployed HTTPS preview, run its `node scripts/live-feel-probe.mjs "$PREVIEW_URL" --selector '#tab-raw'`. Match the preview revision to `health.json`, inspect the cold and warm waterfalls and confirm the probe actually audited assets. The Raw tab changes the sample in place without starting playback.

## Cantrip deployment

The Worker named `cantrip` serves [cantrip.mistystep.io](https://cantrip.mistystep.io). Run Wrangler 4 from `site/` to use [Cantrip’s default configuration](wrangler.jsonc). Use `build:cantrip` for this Worker. The default `build` script builds Hex.

[Deploy](../.github/workflows/deploy.yml) publishes only Hex on `dev` and `production`. Pushes there must touch `site/**` or one of the listed deployment or installer inputs. Manual runs use the same branches. A merge to `master` or a desktop release leaves this Worker unchanged until a separate Cantrip deployment.

Overmind Watch checks `/api/health` and falls back to `/healthz`. The Worker serves the built `health.json` at `/api/health`. Its production `revision` identifies the full Git commit of the website, which can differ from the desktop release commit. Preview builds report `preview`. The deployment check compares Watch’s response with the local build and checks the release stamp on every page.

Cloudflare Assets serve every page directly. Only `/api/*` runs [the Cantrip Worker](cantrip-worker.ts), where [`signal.mjs`](cantrip/signal.mjs) posts first-party beacons to `/api/t`. The Worker forwards page views, download clicks, sample plays and release-page views to PostHog, and browser and Worker errors to Sentry as an error type, page and script position without message text. Each event carries `$host`, `project`, `repo`, `environment` and `traffic_source` (`qa` or `simulacra` for `MistyStep-QA` and `MistyStep-Simulacra` user agents). [Its vocabulary](cantrip-telemetry.ts) is closed. It sends nothing without the `POSTHOG_API_KEY` or `SENTRY_DSN` secrets, nor for requests that aren’t HTTPS on `cantrip.mistystep.io` from a public address, which covers `wrangler dev` and `*.workers.dev`. Run `bun test cantrip-worker.test.ts` from `site/`. A delivered beacon answers 204 with an `x-telemetry` header of `sent` or `failed`. A suppressed beacon answers 200 with the reason and the exact payload it would have sent, without keys. To watch a Worker failure reach Sentry, post `{"event":"worker_check"}` to `/api/t`. It fails on purpose with a 500. A rejected beacon answers 400 with the accepted events. `keep_vars` and the Worker’s main module keep the bound secrets across deploys. The [release guide](../docs/cantrip-releases.md) separates previous downloads from current source.

From `site/`, dry-run a production build without publishing. Plain `npm run build:cantrip` stamps `preview` and is only for local previews.

```sh
npm run build:cantrip -- --production &&
npx wrangler deploy --dry-run
```

Preview the [redirects](cantrip/_redirects) and headers with `npx wrangler dev --local` from the same directory. The historical report in `cantrip/evals/latest.json` is a byte-for-byte copy of the v0.1.15 public report. Its revision belongs to that evaluation, separate from the site release.

For an approved publication, run these commands from `site/` in the merged `master` checkout. Confirm the deployment account and record the current Worker version with `npx wrangler deployments list`. The production build stamps the Git revision into both the page and `health.json`. The chain stops before deployment if the built revision differs from `origin/master`.

```sh
npm run build:cantrip -- --production &&
revision=$(git rev-parse origin/master) &&
node -e "require('node:assert/strict').equal(require('../dist/cantrip-site/health.json').revision, process.argv[1])" "$revision" &&
npx wrangler deploy --dry-run &&
npx wrangler deploy --message "git:$revision" &&
node scripts/check-cantrip.mjs https://cantrip.mistystep.io
```

Confirm the guide, platform instructions, recording clip and versioned links in a browser. If the new site fails, run `npx wrangler rollback <previous-version-id>` from `site/` and verify the restored revision.

## Inherited Hex website

The default `build`, `dev` and Worker configuration below belong to the upstream site. Keep them separate from the Cantrip target.

`https://anoma.ly/hex` is the one Hex site (dev: `https://dev.anoma.ly/hex`).
`bun run dev` starts Vite. `bun run build [--mode dev]` checks TypeScript and
builds Cloudflare Build Output with base `/hex/`; `bun run check:downloads`
checks that every download link serves a file. `cloudflare.config.ts` defines
both Workers. CI deploys them, never a laptop: Site builds without secrets and
`.github/release/deploy-site.sh` deploys the verified Build Output
(`cf deploy --prebuilt --mode <mode>`), refusing any Worker, route, or binding
other than this config's (docs/releasing.md). `worker.ts` serves the
site and, at `/hex/files/`, the release files: the installers and legacy
appcast built with the site, the dev notes from the Release workflow's
`dev-notes` branch, and the frozen 2.3.1 feeds and artifacts read from
`hex-production-files`. It 301s other hosts and plain HTTP to the canonical
host.

The download section (`src/Download.tsx`) is one install switcher and nothing
else: macOS, Windows, Linux, and Mobile tabs of equal width with a sliding pill,
each with every way to install there in at most three rows (Mac: DMG, Homebrew;
Windows: installer, PowerShell script; Linux: script, package, binary; Mobile:
iOS App Store and Android Hex Preview), a small switch inside a row where it has
variants (x64/ARM64 for the Windows installer and the Linux binary, which the
Linux packages follow too; Debian, Fedora, Nix, and AUR for the Linux package),
and the download, open, or copy button. All four stacks share one grid cell, so
switching tabs never moves the page.
An Intel Mac sees that Hex requires Apple silicon instead of a download. It
selects the visitor's OS and architecture on first paint and refines them with
UA client hints. Versions, URLs, and commands live in `src/release.ts`; file
links name `/hex/download/<target>`, which the Worker sends to the stable
release once there is one and to the newest dev build until then. The AUR
package appears from the first build after a stable release, which pushes
`hex-bin`. Add
`?platform=mac|mac-intel|windows-x64|windows-arm64|linux|linux-arm64|mobile`
to see each default. The hero's key and its "Hold …" line follow the selected
tab, so clicking Windows reads Alt and clicking Linux reads Alt+Space; until a
tab is clicked they follow the detected platform.

Scripting off: the tabs and the switches inside a row are buttons, so the page
shows every platform and variant at once instead. `index.html`'s `<noscript>`
stylesheet hides the switcher, the demo key, and the detected-platform line, and
shows `src/Download.tsx`'s `.install__plain` list (each OS, architecture, and
package under its own label, with the commands wrapping instead of truncating)
and `src/App.tsx`'s neutral line naming Mac, Windows, and Linux. `src/styles.css`
keeps both hidden while scripts run, so the page is unchanged there.

The hero is a show (`src/shout/`, plain JS): Kit's notifications pile up around a
floating head that answers them out loud, dictates prompts into an OpenCode window
that fixes the complaints, powers up, and finally sprays the inbox clean. WebGPU
renders it, with a Canvas 2D fallback (`?canvas2d` forces it).

- The prerendered page shows `public/shout-idle.webp`, a still of the idle head, in
  `.show__head`. The engine chunk loads when the browser is idle or the visitor
  reaches for the key (phones wait for the tap), then draws the same head into that box (the canvas reads the
  box, 3.2 head radii wide, so nothing moves). The keycap names the selected
  OS's shortcut: ⌥ option on the Mac, alt on Windows, and alt + space on Linux.
  The key the show shatters keeps that legend too (`start({ key })` reaches
  `cards.makeKeycap`, which draws the ⌥ glyph only for option).
- Nothing audible or heavy loads before the key press: the voice bank and its
  manifest are fetched on start, the opening clips first. The sound toggle in the
  header remembers its choice in `localStorage`.
- It pauses when the tab is hidden or the hero is off screen, runs the idle head at
  30 fps on a timer (no frame callback between its frames), caps the pixel ratio
  (1.5 on phones), and thins the messages on small screens. The option key's glow
  pulses at 30 fps from `src/glow.ts`, set by the key until the engine runs and then
  by the engine in the head's frame: as a CSS animation it restyled the page on every
  vsync. Reduced motion keeps the still until the key is pressed, then runs only
  the calm stage with no shake or flashes.
- Dax, Jay and Frank (teammates) appear with their real X avatars; everyone else is
  invented with a generated portrait (`src/shout/assets/people.webp`). Brand glyphs
  are Simple Icons (CC0) and Lucide (ISC); OpenCode's mark is from opencode.ai.

`VITE_SHOUT_CAPTURE=1` builds a capture variant with a deterministic frame stepper
(`?capture`, `window.__shout`) and an audio play log; production builds strip it.
Regenerate the idle still after changing the head:

```sh
VITE_SHOUT_CAPTURE=1 bunx vite --port 5531
HEX_SITE_URL=http://127.0.0.1:5531 bun run generate:poster
```

## Changelog

`/hex/changelog` is the stable changelog: every `docs/releases/<X.Y.Z>.md`,
newest first, each under its version's anchor (`#3.5.0`) with a link to its
GitHub release (`v<version>` from 3.0.0, `app-v<version>` from 2.1.16 through
2.3.1, none before). `scripts/changelog.ts` reads the folder at build and
`src/changelog.ts` renders it in the Labs pages' look, so a release appears
when the site next deploys and nothing is written by hand. Files that aren't
`<X.Y.Z>.md` (`linux-wayland-beta.md`) are not releases and are left out. The
notes' Markdown is a title, `###` sections, paragraphs, bullets, `>` callouts,
and inline code, bold, links, and `#123` issue references; anything else
reads as a paragraph. `/hex/dev`, the dev builds' notes, links it and is
linked from it, and the landing page's footer links it.

## Meetings

`/hex/meetings/` is the Meetings showcase, a standalone page (plain HTML, ES
modules, CSS, and a voice bank) built outside the site and kept in
`public/meetings/` exactly as it loads. The landing page links it from the
header and the footer. Swap in a new cut with
`bun run import:meetings <bundle folder>`: it follows the page's references from
`index.html` (`scripts/meetings/bundle.ts`) and copies only what the page loads,
leaving build scripts, shader sources, reports, and raw audio behind, and drops
session ids and the bundle's own social tags. The build (`scripts/meetings/build.ts`)
writes the canonical address and social tags for its origin and refuses a
missing reference or a file over Workers' 25 MiB asset limit. The Worker
redirects `/hex/meetings` to `/hex/meetings/` so the page's relative paths
resolve. Its card, `public/meetings/og-meetings.png`, shows the Hex mark,
"Hex Meetings", and the meeting pill and nothing of the show; regenerate it with
`bun run generate:og-meetings` (`CHROMIUM_PATH` names another Chromium when
Playwright's isn't downloaded).

## Search and agents

The landing page keeps its TV hero and puts the crawlable copy below it, on
the install stack's width, hairlines, and text spine. `src/Below.tsx` is one
spec sheet (four facts over a 2×2 of features, each an `h2`, one sentence, and
a line of mono tags), the questions as closed native `<details>` (no script,
every answer in the HTML), and the footer's links. `index.html` carries the
matching `FAQPage`, `SoftwareApplication`, `Organization`, `WebSite`, and
`VideoObject` graph. `seo.test.ts` checks the headings, that no paragraph
there passes 22 words (260 in all), and that every visible question and answer
is its structured copy word for word.

`/hex/mcp` (`src/mcp.ts`, `scripts/mcp.ts`) is the MCP page: where `hex` is on
macOS, Windows, and Linux, one tab per client (OpenCode, Claude Code, Claude
Desktop, Cursor; radio buttons and CSS, with every card in one grid cell so a
tab never moves the page), and the five tools `src/meeting/mcp.rs` serves. Its
one script only reveals the copy buttons and makes them work.
`/hex/vs-wispr-flow`, `/hex/vs-superwhisper`, and `/hex/vs-granola`
(`src/compare.ts`) compare Hex with each app's own public pages, sourced and
dated on the page (`CHECKED`), with a "may fit better" list, and an optional
`art` image drawn above the title. The platform pages `/hex/mac`
(`src/mac.ts`), `/hex/windows` (`src/windows.ts`), and `/hex/linux`
(`src/linux.ts`) have this build's installs and each platform's shortcut,
models, and Meetings path. `scripts/pages.ts` writes all six, their cards,
and their sitemap entries. The Meetings build
adds `src/meetings-page.ts`'s crawlable section, title, and FAQPage under the
showcase. `intent.test.ts` checks every visible question against its
structured copy. Update a comparison's facts and its date together.
`public/llms.txt` is the agent index, `public/llms-full.txt` the single-file
reference, and `public/skill.md` the skill an agent loads.
`public/sitemap.xml` lists the static routes and each build script adds its
own pages.

Canonicals, social tags, and sitemap URLs always name `anoma.ly` even in a dev
build (`canonicalOriginForMode`). `worker.ts` puts `X-Robots-Tag: noindex,
nofollow` on every response from another host, so `dev.anoma.ly` is never the
indexed copy, and it sets the charset on `.md` and `.txt` routes.

## Performance

`perf/hex.bench.ts` is a [strobe](https://github.com/anomalyco/strobe) bench: load to
the live head, the idle head for 8 s, and the first 20 s of the show after a click
on the key. `strobe.json` builds the site and serves the Build Output under `/hex/`
with `perf/serve.ts`. strobe builds and serves both variants with this checkout's
`strobe.json` and `perf/`, so any commit works as the base. From the repository root:

```sh
strobe bench site/perf/hex.bench.ts --base origin/dev --head .
strobe bench site/perf/hex.bench.ts --head . --check            # each case once, pass or fail
strobe report experiment <exp_…> --format pr --update-pr <n>     # the results block in PR n
```

In a PR, write your own text (what strobe showed, what changed) and let
`--update-pr` place strobe's generated results block: it replaces only its own
block after a rerun. Don't edit inside it. The bench's `expect` refuses a block
whose page isn't the landing page (`WrongScreen`).

The show draws at its own frame rate, not the display's: `canvas.frames` and
`canvas.interval.p95` count the show's WebGPU frames, where presented frames count
the display's refreshes. `gpu.compile` is the GPU process's shader and pipeline work
during a load.

## Social image

The Open Graph and Twitter image is `public/og.png` (1200 × 630): the app icon,
the name, and one line. `scripts/og/hex-icon.png` is the 1024 px icon exported
from the built app (`iconutil -c iconset Hex.app/Contents/Resources/AppIcon.icns`).
Regenerate with `bun run generate:og`, bump the `?v=` on both image tags in
`index.html`, rebuild, deploy, and fetch the published PNG.

The Labs pages (`/hex/labs`, `/hex/labs/<id>`) each have their own card,
drawn at build by `scripts/labs.ts` with satori and resvg (no browser): the
icon, "Hex Labs", the lab's title and line, and its OSes. Their `?v=` is a
hash of what the card shows. `src/labs.json` comes from the app's Labs
registry; never edit it by hand (`HEX_UPDATE_LABS_JSON=1 scripts/check
labs::web` from the repository root rewrites it).

Messages also plays `public/og.mp4` (`og:video`) inline on a loop in place of the
image; other apps keep the PNG. It's a 4.5 s, 1200 × 630, 60 fps silent H.264
loop: the icon speaks and the words pile up under it
(`scripts/og-video/hex-pour.js`, matter.js physics, deterministic per frame so
the last frame meets the first). `bun run generate:og-video [hex-line|hex-key]`
renders it through Chromium and ffmpeg; bump the `?v=` on both `og:video` tags
after changing it. The Worker answers Range requests for `.mp4`, which Safari
and AVFoundation need.
