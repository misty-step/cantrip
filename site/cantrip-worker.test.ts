// The Cantrip site Worker: /api/t forwards a closed vocabulary to PostHog and
// Sentry on the production host only. Assets serve everything else.
import { afterEach, beforeEach, expect, test } from "bun:test"
import worker from "./cantrip-worker"
import { cleanPath, parseBeacon, sentryEndpoint, sentryEnvelope, trafficSource, type Env } from "./cantrip-telemetry"

const DSN = "https://abc123@o42.ingest.us.sentry.io/4507"
const realFetch = globalThis.fetch
let sent: { url: string; body: string; type: string | null }[] = []
let upstream = 200

beforeEach(() => {
  sent = []
  upstream = 200
  globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
    sent.push({ url: String(input), body: String(init?.body), type: new Headers(init?.headers).get("content-type") })
    return new Response("{}", { status: upstream })
  }) as typeof fetch
})
afterEach(() => { globalThis.fetch = realFetch })

const pending: Promise<unknown>[] = []
const ctx = { waitUntil: (promise: Promise<unknown>) => void pending.push(promise) }
const env = (over: Partial<Env> = {}): Env => ({
  ASSETS: { fetch: async (request: Request) => new Response("asset " + new URL(request.url).pathname) },
  POSTHOG_API_KEY: "phc_test",
  SENTRY_DSN: DSN,
  ...over,
})
function beacon(body: unknown, { host = "cantrip.mistystep.io", ua = "Mozilla/5.0", method = "POST", scheme = "https", ip = "203.0.113.9" } = {}) {
  return new Request(`${scheme}://${host}/api/t`, {
    method,
    headers: { "user-agent": ua, "cf-connecting-ip": ip, "content-type": "text/plain;charset=UTF-8" },
    body: method === "POST" ? (typeof body === "string" ? body : JSON.stringify(body)) : undefined,
  })
}
const posthog = () => sent.filter(s => s.url.includes("posthog")).map(s => JSON.parse(s.body))

test("a pageview reaches PostHog scoped to the site, without person profiles or geoip", async () => {
  const response = await worker.fetch(beacon({ event: "$pageview", path: "/releases?ref=x#top", referrer: "news.ycombinator.com" }), env(), ctx)
  expect(response.status).toBe(204)
  expect(response.headers.get("x-telemetry")).toBe("sent")
  expect(response.headers.get("set-cookie")).toBeNull()
  expect(sent).toHaveLength(1)
  expect(sent[0].url).toBe("https://us.i.posthog.com/i/v0/e/")
  const [event] = posthog()
  expect(event.api_key).toBe("phc_test")
  expect(event.event).toBe("$pageview")
  expect(event.distinct_id).toMatch(/^[a-f0-9]{24}$/)
  expect(event.distinct_id).not.toContain("203.0.113.9")
  expect(event.properties).toEqual({
    $pathname: "/releases",
    $current_url: "https://cantrip.mistystep.io/releases",
    $referring_domain: "news.ycombinator.com",
    $host: "cantrip.mistystep.io",
    project: "cantrip",
    repo: "misty-step/cantrip",
    environment: "production",
    traffic_source: "visitor",
    $process_person_profile: false,
    $geoip_disable: true,
  })
})

test("the same visitor gets the same id within a day, others a different one", async () => {
  await worker.fetch(beacon({ event: "$pageview", path: "/" }), env(), ctx)
  await worker.fetch(beacon({ event: "releases_viewed", path: "/releases" }), env(), ctx)
  await worker.fetch(beacon({ event: "$pageview", path: "/" }, { ua: "Other" }), env(), ctx)
  const [a, b, c] = posthog().map(e => e.distinct_id)
  expect(a).toBe(b)
  expect(c).not.toBe(a)
})

test("only the closed vocabulary and its allowed values pass", async () => {
  await worker.fetch(beacon({ event: "download_clicked", path: "/releases", target: "mac", email: "a@b.c" }), env(), ctx)
  await worker.fetch(beacon({ event: "sample_played", path: "/", media: "voice_sample" }), env(), ctx)
  await worker.fetch(beacon({ event: "download_clicked", path: "/", target: "https://evil.example/x" }), env(), ctx)
  await worker.fetch(beacon({ event: "releases_viewed", path: "/releases" }), env(), ctx)
  const events = posthog()
  expect(events.map(e => e.event)).toEqual(["download_clicked", "sample_played", "download_clicked", "releases_viewed"])
  expect(events[0].properties.target).toBe("mac")
  expect(events[0].properties.email).toBeUndefined()
  expect(events[1].properties.media).toBe("voice_sample")
  expect(events[2].properties.target).toBeUndefined()

  for (const body of [{ event: "signup", path: "/" }, { event: "$identify" }, { event: "constructor" }, [], "nope", "{bad json"]) {
    const response = await worker.fetch(beacon(body), env(), ctx)
    expect(response.status).toBe(400)
  }
  expect(posthog()).toHaveLength(4)
})

test("paths are stripped of query strings and anything unusual", () => {
  expect(cleanPath("/compare.html?email=a@b.c")).toBe("/compare.html")
  expect(cleanPath("/<script>")).toBe("/")
  expect(cleanPath("https://cantrip.mistystep.io/")).toBe("/")
  expect(cleanPath(42)).toBe("/")
})

test("no error message text ever reaches Sentry", async () => {
  const personal = ["Failed request /callback?code=example123&name=Alice", "My appointment is Tuesday", "client IP 192.0.2.1", "jo@example.org", "Bearer eyJhbGci"]
  for (const message of personal) {
    await worker.fetch(beacon({ event: "error", path: "/releases?name=Alice", error: { type: "Error", message, file: "/page.mjs", line: 3, column: 9 } }), env(), ctx)
  }
  expect(sent).toHaveLength(personal.length)
  for (const { body } of sent) {
    for (const fragment of ["Alice", "example123", "appointment", "192.0.2.1", "jo@", "eyJ"]) expect(body).not.toContain(fragment)
    const event = JSON.parse(body.split("\n")[2])
    expect(event.exception.values[0]).toEqual({ type: "Error", value: "Error on /releases", stacktrace: { frames: [{ filename: "/page.mjs", lineno: 3, colno: 9, in_app: true }] } })
  }
})

test("a suppressed beacon shows exactly what would have been sent, without keys", async () => {
  const response = await worker.fetch(beacon({ event: "download_clicked", path: "/releases", target: "linux" }, { scheme: "http", ip: "127.0.0.1", ua: "Chrome MistyStep-Simulacra" }), env(), ctx)
  expect(response.status).toBe(200)
  const receipt = await response.json()
  expect(receipt.delivery).toBe("suppressed")
  expect(receipt.destination).toBe("posthog")
  expect(receipt.payload.api_key).toBeUndefined()
  expect(receipt.payload.event).toBe("download_clicked")
  expect(receipt.payload.properties).toMatchObject({ target: "linux", $host: "cantrip.mistystep.io", project: "cantrip", repo: "misty-step/cantrip", environment: "production", traffic_source: "simulacra", $process_person_profile: false, $geoip_disable: true })
  expect(JSON.stringify(receipt)).not.toContain("phc_test")

  const unbound = await worker.fetch(beacon({ event: "error", path: "/", error: { type: "TypeError", message: "boom for me@x.io" } }), env({ SENTRY_DSN: undefined }), ctx)
  const failure = await unbound.json()
  expect(failure).toMatchObject({ delivery: "suppressed", reason: "SENTRY_DSN not bound", destination: "sentry" })
  expect(failure.payload.exception.values[0]).toEqual({ type: "TypeError", value: "TypeError on /" })
  expect(JSON.stringify(failure)).not.toContain("me@x.io")
  expect(failure.payload.tags).toMatchObject({ project: "cantrip", runtime: "browser" })
  expect(JSON.stringify(failure)).not.toContain("abc123")
  expect(sent).toHaveLength(0)
})

test("QA and Simulacra user agents are tagged", async () => {
  expect(trafficSource("Mozilla/5.0 MistyStep-Simulacra/1.0")).toBe("simulacra")
  expect(trafficSource("Mozilla/5.0 (X11) Chrome/150 MistyStep-QA")).toBe("qa")
  expect(trafficSource(null)).toBe("visitor")
  await worker.fetch(beacon({ event: "$pageview", path: "/" }, { ua: "HeadlessChrome MistyStep-QA/2" }), env(), ctx)
  await worker.fetch(beacon({ event: "$pageview", path: "/" }, { ua: "MistyStep-Simulacra" }), env(), ctx)
  expect(posthog().map(e => e.properties.traffic_source)).toEqual(["qa", "simulacra"])
})

test("nothing leaves on localhost, workers.dev, other hosts or without secrets", async () => {
  for (const host of ["localhost:8787", "127.0.0.1:8787", "cantrip.misty-step.workers.dev", "preview.example.com"]) {
    const response = await worker.fetch(beacon({ event: "$pageview", path: "/" }, { host }), env(), ctx)
    expect(response.status).toBe(200)
    expect(response.headers.get("x-telemetry")).toBe("suppressed")
    expect((await response.json()).reason).toBe("not production")
    const error = await worker.fetch(beacon({ event: "error", path: "/", error: { type: "TypeError", message: "x" } }, { host }), env(), ctx)
    expect(error.headers.get("x-telemetry")).toBe("suppressed")
  }
  // `wrangler dev` rewrites local requests to the route's host over HTTP.
  for (const [scheme, ip] of [["http", "203.0.113.9"], ["https", "127.0.0.1"], ["https", "::1"], ["https", "192.168.1.4"], ["https", ""]]) {
    const response = await worker.fetch(beacon({ event: "$pageview", path: "/" }, { scheme, ip }), env(), ctx)
    expect(response.headers.get("x-telemetry")).toBe("suppressed")
  }
  const unbound = env({ POSTHOG_API_KEY: undefined, SENTRY_DSN: undefined })
  expect((await worker.fetch(beacon({ event: "$pageview", path: "/" }), unbound, ctx)).headers.get("x-telemetry")).toBe("suppressed")
  expect((await worker.fetch(beacon({ event: "error", path: "/", error: { type: "Error" } }), unbound, ctx)).headers.get("x-telemetry")).toBe("suppressed")
  expect((await worker.fetch(beacon({ event: "error", path: "/", error: {} }), env({ SENTRY_DSN: "not a dsn" }), ctx)).headers.get("x-telemetry")).toBe("suppressed")
  expect(sent).toHaveLength(0)
})

test("a failed upstream is reported, never thrown", async () => {
  upstream = 503
  const response = await worker.fetch(beacon({ event: "$pageview", path: "/" }), env(), ctx)
  expect(response.status).toBe(204)
  expect(response.headers.get("x-telemetry")).toBe("failed")
})

test("browser errors become sanitized Sentry envelopes", async () => {
  const response = await worker.fetch(beacon({
    event: "error",
    path: "/compare?x=1",
    error: { type: "TypeError", message: "Cannot read me@home.org at https://cantrip.mistystep.io/page.mjs?v=1", file: "/page.mjs", line: 12, column: 7 },
  }, { ua: "MistyStep-QA" }), env(), ctx)
  expect(response.headers.get("x-telemetry")).toBe("sent")
  expect(sent).toHaveLength(1)
  expect(sent[0].url).toBe("https://o42.ingest.us.sentry.io/api/4507/envelope/?sentry_key=abc123&sentry_version=7")
  expect(sent[0].type).toBe("application/x-sentry-envelope")
  const [header, item, event] = sent[0].body.split("\n").map(line => JSON.parse(line))
  expect(header.dsn).toBe(DSN)
  expect(header.event_id).toBe(event.event_id)
  expect(item).toEqual({ type: "event" })
  expect(event.level).toBe("error")
  expect(event.environment).toBe("production")
  expect(event.transaction).toBe("/compare")
  expect(event.tags).toMatchObject({ $host: "cantrip.mistystep.io", project: "cantrip", repo: "misty-step/cantrip", traffic_source: "qa", runtime: "browser" })
  expect(event.exception.values[0]).toEqual({
    type: "TypeError",
    value: "TypeError on /compare",
    stacktrace: { frames: [{ filename: "/page.mjs", lineno: 12, colno: 7, in_app: true }] },
  })
})

test("unknown error types and foreign script positions are dropped", () => {
  const parsed = parseBeacon({ event: "error", path: "/", error: { type: "SecretLeak", file: "https://evil.example/x.js", line: 3 } })
  expect(parsed).toEqual({ failure: { type: "Error", runtime: "browser", path: "/", file: undefined, line: undefined, column: undefined } })
})

test("Sentry DSNs parse to their envelope endpoint", () => {
  expect(sentryEndpoint("https://k@sentry.example.com/prefix/9")).toBe("https://sentry.example.com/prefix/api/9/envelope/?sentry_key=k&sentry_version=7")
  expect(sentryEndpoint("http://k@sentry.example.com/9")).toBeUndefined()
  expect(sentryEndpoint("https://sentry.example.com/9")).toBeUndefined()
  expect(sentryEndpoint(undefined)).toBeUndefined()
  const envelope = sentryEnvelope(DSN, { type: "Error", runtime: "worker", path: "/api/t" }, {})
  expect(envelope.split("\n")).toHaveLength(3)
  expect(JSON.parse(envelope.split("\n")[2]).exception.values[0].value).toBe("Error on /api/t")
})

test("a Worker failure returns 500 and reaches Sentry", async () => {
  const broken = env({ ASSETS: { fetch: async () => { throw new RangeError("asset store down 500000") } } })
  const response = await worker.fetch(new Request("https://cantrip.mistystep.io/api/other"), broken, ctx)
  expect(response.status).toBe(404)
  const failure = await worker.fetch(new Request("https://cantrip.mistystep.io/index.html", { headers: { "cf-connecting-ip": "198.51.100.7" } }), broken, ctx)
  expect(failure.status).toBe(500)
  expect(sent).toHaveLength(1)
  const event = JSON.parse(sent[0].body.split("\n")[2])
  expect(event.exception.values[0]).toEqual({ type: "RangeError", value: "RangeError on /index.html" })
  expect(event.tags.runtime).toBe("worker")
  const local = await worker.fetch(new Request("http://localhost:8787/"), broken, ctx)
  expect(local.status).toBe(500)
  expect(sent).toHaveLength(1)
})

test("worker_check fails on purpose: a real Sentry report in production, a receipt elsewhere", async () => {
  const live = await worker.fetch(beacon({ event: "worker_check" }, { ua: "MistyStep-QA" }), env(), ctx)
  expect(live.status).toBe(500)
  expect(live.headers.get("x-telemetry")).toBe("sent")
  expect(sent).toHaveLength(1)
  expect(sent[0].url).toContain("/api/4507/envelope/")
  const event = JSON.parse(sent[0].body.split("\n")[2])
  expect(event.exception.values[0]).toEqual({ type: "Error", value: "Worker check: deliberate failure" })
  expect(event.tags).toMatchObject({ runtime: "worker", traffic_source: "qa", project: "cantrip" })

  const preview = await worker.fetch(beacon({ event: "worker_check" }, { scheme: "http", ip: "127.0.0.1" }), env(), ctx)
  expect(preview.status).toBe(500)
  expect(await preview.json()).toMatchObject({ delivery: "suppressed", reason: "not production", destination: "sentry", payload: { tags: { runtime: "worker" } } })
  const unbound = await worker.fetch(beacon({ event: "worker_check" }), env({ SENTRY_DSN: undefined }), ctx)
  expect((await unbound.json()).reason).toBe("SENTRY_DSN not bound")
  expect(sent).toHaveLength(1)
})

test("a rejected beacon lists what is accepted", async () => {
  const response = await worker.fetch(beacon({ event: "signup" }), env(), ctx)
  expect(response.status).toBe(400)
  expect((await response.json()).accepted).toEqual(["$pageview", "download_clicked", "sample_played", "releases_viewed", "error", "worker_check"])
})

test("Watch reads the built health asset without sending telemetry", async () => {
  const url = "https://cantrip.mistystep.io/api/health"
  const response = await worker.fetch(new Request(url), env(), ctx)
  expect(response.status).toBe(200)
  expect(await response.text()).toBe("asset /health.json")
  expect((await worker.fetch(new Request(url, { method: "POST" }), env(), ctx)).status).toBe(405)
  expect(sent).toHaveLength(0)
})

test("other methods and oversized bodies are refused; assets pass through", async () => {
  expect((await worker.fetch(beacon(null, { method: "GET" }), env(), ctx)).status).toBe(405)
  expect((await worker.fetch(beacon({ event: "$pageview", path: "/", pad: "x".repeat(5000) }), env(), ctx)).status).toBe(413)
  expect(await (await worker.fetch(new Request("https://cantrip.mistystep.io/releases"), env(), ctx)).text()).toBe("asset /releases")
  expect(sent).toHaveLength(0)
})
