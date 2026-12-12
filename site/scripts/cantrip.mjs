// Static Cantrip build, isolated from the inherited Hex Worker and its release feeds.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs"
import { execFileSync } from "node:child_process"
import { strict as assert } from "node:assert"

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
const assets = ["mark.svg", "horizon.png", "style.css", "_redirects", "_headers", "evals/latest.json"]
for (const file of assets) {
  copyFileSync(new URL("site/cantrip/" + file, root), new URL(file, out))
}
copyFileSync(new URL("design/cantrip-gallery/cantrip-hud.mp4", root), new URL("cantrip-hud.mp4", out))
writeFileSync(new URL("health.json", out), JSON.stringify({
  status: "ok", service: "cantrip-site", environment, revision, release,
}) + "\n")
const html = readFileSync(new URL("site/cantrip/index.html", root), "utf8")
  .replace("</head>", `  <meta name="cantrip-site-release" content="${release}">\n</head>`)
writeFileSync(new URL("index.html", out), html)
for (const scene of ["settings", "cloud-picker", "history-fallback"]) {
  const theme = scene === "cloud-picker" ? "light" : "dark"
  copyFileSync(new URL(`tests/golden/rune-cantrip-${scene}-${theme}.png`, root), new URL(scene + ".png", out))
}

// Refuse to publish leftover previews or unexpected files from earlier builds.
const expected = [...assets, "evals", "cantrip-hud.mp4", "health.json", "index.html", "settings.png", "cloud-picker.png", "history-fallback.png"]
assert.deepEqual(readdirSync(out, { recursive: true }).sort(), expected.sort())
const css = readFileSync(new URL("style.css", out), "utf8")
for (const [, link] of (html + css).matchAll(/(?:href=|src=|url\()"([^"]+)"/g)) {
  const doc = link.match(/^https:\/\/github.com\/misty-step\/cantrip\/blob\/master\/([^#]+)/)
  if (doc) assert(existsSync(new URL(doc[1], root)), link)
  else if (link.startsWith("#")) assert(html.includes(`id="${link.slice(1)}"`), link)
  else if (!link.startsWith("https://")) assert(existsSync(new URL(link, out)), link)
}
assert(!/anoma\.ly|anomalyco|\/hex\//i.test(html))
console.log("Built and checked dist/cantrip-site/index.html")
