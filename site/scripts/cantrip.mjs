// Static Cantrip build, isolated from the inherited Hex Worker and its release feeds.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs"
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
const assets = ["mark.svg", "horizon.png", "page.mjs", "strands.mjs", "listening.png", "style.css", "_redirects", "_headers", "evals/latest.json"]
for (const file of assets) {
  copyFileSync(new URL("site/cantrip/" + file, root), new URL(file, out))
}
copyFileSync(new URL("design/cantrip-gallery/cantrip-hud.mp4", root), new URL("cantrip-hud.mp4", out))
writeFileSync(new URL("health.json", out), JSON.stringify({
  status: "ok", service: "cantrip-site", environment, revision, release,
}) + "\n")
const pages = ["index.html", "releases.html", "compare.html"]
for (const file of pages) {
  const html = readFileSync(new URL("site/cantrip/" + file, root), "utf8")
    .replace("</head>", `  <meta name="cantrip-site-release" content="${release}">\n</head>`)
  const page = layout(html, file)
  assert(!/href="[^"]*\.mp4"/.test(page))
  if (file !== "releases.html") {
    assert(/<video [^>]*playsinline controls[^>]*src="cantrip-hud.mp4"/.test(page))
    assert(page.includes('poster="listening.png"'))
  }
  writeFileSync(new URL(file, out), page)
}
for (const scene of ["settings", "cloud-picker", "history-fallback"]) {
  const theme = scene === "cloud-picker" ? "light" : "dark"
  copyFileSync(new URL(`tests/golden/rune-cantrip-${scene}-${theme}.png`, root), new URL(scene + ".png", out))
}

// Refuse to publish leftover previews or unexpected files from earlier builds.
const expected = [...assets, ...pages, "evals", "cantrip-hud.mp4", "health.json", "settings.png", "cloud-picker.png", "history-fallback.png"]
assert.deepEqual(readdirSync(out, { recursive: true }).sort(), expected.sort())
const read = file => readFileSync(new URL(file, out), "utf8")
for (const file of [...pages, "style.css"]) {
  const source = read(file)
  // The comparison cites Hex directly. Keep inherited routes and assets out.
  const checked = file === "compare.html"
    ? source.replaceAll(/href="https:\/\/github\.com\/anomalyco\/hex(?:#how-it-works)?"/g, "")
    : source
  assert(!/anoma\.ly|anomalyco|\/hex\//i.test(checked))
  for (const [, link] of source.matchAll(/(?:href=|src=|url\()"([^"]+)"/g)) {
    const doc = link.match(/^https:\/\/github\.com\/misty-step\/cantrip\/blob\/master\/([^#]+)/)
    if (doc) assert(existsSync(new URL(doc[1], root)), link)
    if (link.startsWith("https://")) continue
    const [name, anchor] = link.split("#")
    assert(existsSync(new URL(name || file, out)), link)
    if (anchor) assert(read(name || file).includes(`id="${anchor}"`), link)
  }
}
const releases = read("releases.html")
const tag = releases.match(/href="https:\/\/github\.com\/misty-step\/cantrip\/releases\/tag\/(v\d+\.\d+\.\d+)"/)?.[1]
assert(tag, "The release index must link directly to a published GitHub tag")
const mac = `cantrip-${tag}-aarch64-apple-darwin`
for (const asset of [`${mac}.zip`, `${mac}.SHA256SUMS`, `cantrip-${tag}-x86_64-unknown-linux-gnu.tar.gz`, "SHA256SUMS"]) {
  assert(releases.includes(`href="https://github.com/misty-step/cantrip/releases/download/${tag}/${asset}"`), asset)
}
console.log(`Built and checked Cantrip home, comparison and release index (${tag})`)
