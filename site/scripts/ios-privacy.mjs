// Generate an unpublished, script-free page from the same text as the iOS bundle.
// Pass a local draft directory, separate from the site deployment.
import { mkdir, readFile, writeFile } from "node:fs/promises"
import { join } from "node:path"

const out = process.argv[2]
if (!out) throw new Error("Pass a draft output directory")
const path = new URL("../../ios/Cantrip/App/iPhonePrivacy.txt", import.meta.url)
const blocks = (await readFile(path, "utf8")).trim().split("\n\n")
const body = blocks.map((block, index) => {
  const tag = !index ? "h1" : block.startsWith("# ") ? "h2" : "p"
  const text = block.replace(/^# /, "").replaceAll("&", "&amp;").replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;").replace("hello@mistystep.io", '<a href="mailto:hello@mistystep.io">hello@mistystep.io</a>')
  return `<${tag}>${text}</${tag}>`
}).join("\n")

await mkdir(out, { recursive: true })
await writeFile(join(out, "index.html"), `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Privacy policy · Cantrip for iPhone</title>
<link rel="stylesheet" href="./policy.css">
</head>
<body>
<main>
${body}
</main>
</body>
</html>
`)
await writeFile(join(out, "policy.css"), `:root { color-scheme: light dark; --accent: #a83112; background: #f6f2e8; color: #211f1a; }
body { margin: 0; font: 1.08rem/1.65 system-ui, sans-serif; overflow-wrap: anywhere; }
main { max-width: 65ch; padding: 4rem 6vw; margin: auto; }
h1, h2 { font: 500 1.85rem/1.1 Georgia, serif; margin: 2em 0 .5em; text-wrap: balance; }
h1 { font-size: clamp(2.3rem, 7vw, 4rem); margin: 0; }
h1 + p { padding-bottom: 1.5rem; border-bottom: 2px solid var(--accent); }
a { color: var(--accent); text-underline-offset: .18em; }
@media (prefers-color-scheme: dark) {
  :root { --accent: #ff9974; background: #191817; color: #f6f2e8; }
}
`)
