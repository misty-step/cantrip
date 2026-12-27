// Static Cantrip build, isolated from the inherited Hex Worker and its release feeds.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs"
import { createHash } from "node:crypto"
import { execFileSync } from "node:child_process"
import { strict as assert } from "node:assert"

import { layout } from "./layout.mjs"

const root = new URL("../../", import.meta.url)
const out = new URL("dist/cantrip-site/", root)
const production = process.argv.includes("--production")
const revision = production ? execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8" }).trim() : "preview"
if (production) {
  assert.match(revision, /^[a-f0-9]{40}$/)
  execFileSync("git", ["diff", "--quiet", "HEAD", "--", "site", "tests/golden", "design/cantrip-gallery"], { cwd: root })
}
const release = "cantrip-site@" + revision
const environment = production ? "production" : "preview"
mkdirSync(new URL("evals/", out), { recursive: true })
const kit = [
  "LICENSE.txt", "brand.mjs", "design.mjs", "feedback.css", "field.mjs", "icons.mjs",
  "manaburn.css", "manaburn.svg", "mark-dark.svg", "mark.svg", "motion.mjs", "primitives.css",
  "range.mjs", "roles.json", "springs.mjs", "theme-init.js", "theme.mjs", "tokens.json",
  "fonts/OFL-IBMPlex.txt", "fonts/OFL-InstrumentSerif.txt",
  "fonts/instrument-serif-latin-400-normal.woff2", "fonts/instrument-serif-latin-400-italic.woff2",
  ...[400,500,600].map(weight => `fonts/ibm-plex-sans-latin-${weight}-normal.woff2`),
  ...[400,500].map(weight => `fonts/ibm-plex-mono-latin-${weight}-normal.woff2`)]
mkdirSync(new URL("manaburn/fonts/", out), { recursive: true })
const iphoneDirs = ["ios-privacy", "ios-support"]
for (const dir of iphoneDirs) mkdirSync(new URL(dir + "/", out), { recursive: true })
const stamp = html => html.replace("</head>", `  <meta name="cantrip-site-release" content="${release}">\n</head>`)
const iphoneAssets = ["ios-privacy/index.html", "ios-privacy/policy.css", "ios-support/index.html", "ios-support/support.css"]
const assets = [...iphoneAssets, ...kit.map(file => "manaburn/" + file), "github.svg", "github-license.txt", "review.wav", "mark.svg", "currents.svg", "horizon.png", "paper.png", "page.mjs", "signal.mjs", "strands.mjs", "style.css", "_redirects", "_headers", "evals/latest.json"]
for (const file of assets) {
  const source = new URL("site/cantrip/" + file, root)
  if (file.endsWith(".html")) writeFileSync(new URL(file, out), stamp(readFileSync(source, "utf8")))
  else copyFileSync(source, new URL(file, out))
}
copyFileSync(new URL("design/cantrip-gallery/cantrip-hud.mp4", root), new URL("cantrip-hud.mp4", out))
copyFileSync(new URL("tests/golden/rune-cantrip-recording-dark.png", root), new URL("listening.png", out))
writeFileSync(new URL("health.json", out), JSON.stringify({
  status: "ok", service: "cantrip-site", environment, revision, release,
}) + "\n")
// A static peak envelope from the same mono PCM sample the visitor hears.
function waveform(wav) {
  assert.equal(wav.toString("ascii", 8, 12), "WAVE")
  assert.equal(wav.readUInt16LE(20), 1)
  assert.equal(wav.readUInt16LE(22), 1)
  assert.equal(wav.readUInt16LE(34), 16)
  const data = wav.indexOf("data")
  assert(data >= 36)
  const frames = wav.readUInt32LE(data + 4) / 2
  const bins = 94
  const bars = Array.from({length: bins}, (_, i) => {
    let peak = 0
    for (let j = Math.floor(frames*i/bins); j < Math.floor(frames*(i+1)/bins); j++) {
      peak = Math.max(peak, Math.abs(wav.readInt16LE(data + 8 + j*2)))
    }
    const h = Math.max(1, Math.round(19 * Math.sqrt(peak / 32768)))
    return `<path data-peak="${(peak / 32768).toFixed(3)}" d="M${i*4+2} ${22-h}v${2*h}"/>`
  })
  return `<svg viewBox="0 0 ${bins*4} 44" preserveAspectRatio="none" aria-hidden="true">${bars.join("")}</svg>`
}
const pages = ["index.html", "releases.html", "compare.html", "privacy.html", "terms.html", "404.html"]
for (const file of pages) {
  const html = readFileSync(new URL("site/cantrip/" + file, root), "utf8")
  const page = layout(stamp(html), file)
  assert(!/href="[^"]*\.mp4"/.test(page))
  if (file === "index.html") {
    assert(page.includes('src="review.wav"') && page.includes('id="demo"'))
    for (const mode of ["audio", "raw", "clean", "elevate"]) {
      assert(page.includes(`data-mode="${mode}"`) && page.includes(`value="${mode}"`))
    }
    assert(/<video [^>]*playsinline controls[^>]*src="cantrip-hud.mp4"/.test(page))
    assert(page.includes('poster="listening.png"'))
  }
  writeFileSync(new URL(file, out), file === "index.html"
    ? page.replace("<!-- waveform -->", waveform(readFileSync(new URL("review.wav", out))))
    : page)
}
const previews = ["settings", "local", "api-keys", "cloud-picker", "prompts", "history-fallback", "devices", "history-shared", "meetings",
  "meetings-setup", "meetings-live",
  "no-audio", "parts-transcribing", "parts-editing"]
const previewFiles = previews.flatMap(scene => ["dark", "light"].map(theme => {
  // Keep existing dark image links stable.
  const file = scene + (theme === "dark" ? ".png" : "-light.png")
  copyFileSync(new URL(`tests/golden/rune-cantrip-${scene}-${theme}.png`, root), new URL(file, out))
  return file
}))

// Keep the original public paths for old links. A content-addressed copy
// preserves relative module imports and CSS font URLs without a bundler.
const media = [...assets.filter(file => /\.(?:css|m?js|svg|woff2|wav|png)$/.test(file)),
  "cantrip-hud.mp4", "listening.png", ...previewFiles]
const digest = createHash("sha256")
for (const file of media.sort()) {
  const bytes = readFileSync(new URL(file, out))
  digest.update(file + "\0" + bytes.length + "\0").update(bytes)
}
const prefix = "assets/" + digest.digest("hex").slice(0, 20) + "/"
// A wildcard would also cache the HTML 404 for a missing or retired asset.
const headers = new URL("_headers", out)
assert(media.length + 1 <= 100, "Too many Cloudflare header rules")
writeFileSync(headers, readFileSync(headers, "utf8") + media.map(file =>
  `/${prefix}${file}\n  ! Cache-Control\n  Cache-Control: public, max-age=31536000, immutable, no-transform\n`
).join(""))

const directories = ["", "manaburn/", "manaburn/fonts/", ...iphoneDirs.map(dir => dir + "/")]
const snapshot = [...directories.slice(1).map(dir => dir.slice(0, -1)), ...media]
const generated = new URL("assets/", out)
mkdirSync(generated, { recursive: true })
for (const dir of readdirSync(generated)) {
  assert.match(dir, /^[a-f0-9]{20}$/)
  if (prefix === "assets/" + dir + "/") continue
  const stale = new URL(dir + "/", generated)
  for (const file of readdirSync(stale, { recursive: true })) {
    assert(snapshot.includes(file), "Unexpected file in old snapshot: " + file)
  }
  rmSync(stale, { recursive: true })
}
for (const dir of directories) mkdirSync(new URL(prefix + dir, out), { recursive: true })
for (const file of media) copyFileSync(new URL(file, out), new URL(prefix + file, out))
for (const file of [...pages, ...iphoneAssets.filter(name => name.endsWith(".html"))]) {
  const path = new URL(file, out)
  const base = file === "404.html" ? "/" : file.includes("/") ? "../" : ""
  const html = readFileSync(path, "utf8").replace(/\b(href|src|srcset|poster)="([^"]+)"/g, (attr, key, value) => {
    const resolved = value.startsWith("/") ? new URL(value.slice(1), out) : new URL(value, path)
    if (!resolved.href.startsWith(out.href)) return attr
    const name = resolved.href.slice(out.href.length)
    return media.includes(name) ? `${key}="${base}${prefix}${name}"` : attr
  })
  writeFileSync(path, html)
}

// Refuse to publish leftover previews or unexpected files from earlier builds.
const expected = [...iphoneDirs, ...assets, ...pages, "manaburn", "manaburn/fonts", "evals", "cantrip-hud.mp4", "listening.png", "health.json", ...previewFiles,
  "assets", prefix.slice(0, -1), ...snapshot.map(file => prefix + file)]
assert.deepEqual(readdirSync(out, { recursive: true }).sort(), expected.sort())
const read = file => readFileSync(new URL(file, out), "utf8")
for (const file of [...pages, "style.css"]) {
  const source = read(file)
  // The comparison cites Hex directly. Keep inherited routes and assets out.
  const checked = file === "compare.html"
    ? source.replaceAll(/href="https:\/\/github\.com\/anomalyco\/hex(?:#how-it-works|\/blob\/[a-f0-9]+\/src\/history\/recordings\.rs#L1-L23)?"/g, "")
    : source
  assert(!/anoma\.ly|anomalyco|\/hex\//i.test(checked))
  for (const [, link] of source.matchAll(/(?:href=|src=|srcset=|url\()"([^"]+)"/g)) {
    const doc = link.match(/^https:\/\/github\.com\/misty-step\/cantrip\/blob\/master\/([^#]+)/)
    if (doc) assert(existsSync(new URL(doc[1], root)), link)
    if (link.startsWith("https://") || link === "mailto:hello@mistystep.io") continue
    const [name, anchor] = link.replace(/^\//, "").split("#")
    assert(existsSync(new URL(name || file, out)), link)
    if (anchor) assert(read(name || file).includes(`id="${anchor}"`), link)
  }
}
const compare = read("compare.html")
const choices = Array.from(compare.matchAll(/<a href="#([a-z-]+)">/g), match => match[1]).filter(slug => slug !== "top")
assert.deepEqual(choices, ["hex", "wispr-flow", "monologue", "superwhisper", "aqua-voice", "whisper"])
for (const slug of choices) {
  const panel = compare.split(`<section id="${slug}">`)[1]?.split("</section>")[0]
  assert(panel?.includes('href="https://'), "Missing comparison or sources for " + slug)
}
const releases = read("releases.html")
const tag = releases.match(/href="https:\/\/github\.com\/misty-step\/cantrip\/releases\/tag\/(v\d+\.\d+\.\d+)"/)?.[1]
assert(tag, "The release index must link directly to a published GitHub tag")
const mac = `cantrip-${tag}-aarch64-apple-darwin`
for (const asset of [`${mac}.zip`, "INSTALL.md", "provenance.json", `cantrip-${tag}-x86_64-unknown-linux-gnu.tar.gz`, "SHA256SUMS", "cantrip.sigstore.json"]) {
  assert(releases.includes(`href="https://github.com/misty-step/cantrip/releases/download/${tag}/${asset}"`), asset)
}
console.log(`Built and checked Cantrip home, comparison, policies and release index (${tag})`)
