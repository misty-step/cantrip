// Compare a running Cantrip Worker with the exact build on disk, including
// redirects used by old releases. No redirected download is followed.
import { strict as assert } from "node:assert"
import { readFileSync, readdirSync, statSync } from "node:fs"

const base = new URL(process.argv[2])
const out = new URL("../../dist/cantrip-site/", import.meta.url)
const read = file => readFileSync(new URL(file, out))
const expected = JSON.parse(read("health.json"))
if (base.hostname === "cantrip.mistystep.io") assert.equal(expected.environment, "production")

async function check(path, status, headers) {
  const response = await fetch(new URL(path, base), { headers, redirect: "manual", signal: AbortSignal.timeout(20000) })
  assert.equal(response.status, status, `${path} returned ${response.status} instead of ${status}`)
  return response
}

const health = await check("/api/health", 200)
assert.match(health.headers.get("content-type") ?? "", /^application\/json\b/)
assert.match(health.headers.get("cache-control") ?? "", /\bmust-revalidate\b/)
assert.deepEqual(await health.json(), expected, "Watch must see the same build as health.json")
if (expected.environment === "production") assert.match(expected.revision, /^[a-f0-9]{40}$/)

const files = readdirSync(out, { recursive: true })
  .filter(name => !name.startsWith("_") && statSync(new URL(name, out)).isFile())
for (const relative of files) {
  const route = relative === "index.html" ? "/" : "/" + relative.replace(/\/index\.html$/, "/").replace(/\.html$/, "")
  const response = await check(route, 200)
  const cache = response.headers.get("cache-control") ?? ""
  if (relative.startsWith("assets/")) {
    assert.match(cache, /\bimmutable\b/, route)
    assert.deepEqual(cache.match(/\bmax-age=\d+/g), ["max-age=31536000"], route)
    assert.doesNotMatch(cache, /no-cache|no-store/, route)
    const etag = response.headers.get("etag")
    assert.ok(etag, route)
    await check(route, 304, { "If-None-Match": etag })
  } else {
    assert.match(cache, /\bmust-revalidate\b/, route)
    assert.doesNotMatch(cache, /immutable/, route)
  }
  if (relative.endsWith(".html")) {
    assert.ok(response.headers.has("content-security-policy"))
    assert.equal(response.headers.get("x-content-type-options"), "nosniff")
    assert.ok(read(relative).includes(`content="${expected.release}"`))
  }
  const bytes = Buffer.from(await response.arrayBuffer())
  assert.ok(bytes.equals(read(relative)), `${relative} differs from the checked build`)
}

let redirects = 0
for (const line of read("_redirects").toString().split("\n")) {
  if (!line.startsWith("/")) continue
  const [from, to, status] = line.split(/\s+/)
  const suffix = from.startsWith("/demo/") ? "evidence.json" :
    from.startsWith("/evals/") ? "weekly-1791191385740-942174.json" : "v0.1.15"
  const response = await check(from.replace("*", suffix), Number(status))
  const target = new URL(response.headers.get("location"), base)
  assert.equal(target.href, new URL(to.replace(":splat", suffix), base).href)
  redirects++
}
const absent = await check("/assets/missing.png", 404)
assert.doesNotMatch(absent.headers.get("cache-control") ?? "", /immutable/)
const missing = await check("/missing-cantrip-page", 404)
assert.ok(Buffer.from(await missing.arrayBuffer()).equals(read("404.html")), "Unexpected 404 page")
console.log(`${expected.release} matched ${files.length} files, ${redirects} redirects and the missing-page response`)
