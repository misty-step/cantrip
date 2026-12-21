// What the Cantrip site Worker may send: a closed vocabulary of PostHog
// events and redacted Sentry errors, scoped to cantrip.mistystep.io. Kept
// apart from the entrypoint because a Worker module may only export handlers.

export interface Env {
  ASSETS: { fetch(request: Request): Promise<Response> }
  POSTHOG_API_KEY?: string
  POSTHOG_HOST?: string
  SENTRY_DSN?: string
}
export type Wait = { waitUntil(promise: Promise<unknown>): void }
type Props = Record<string, string | number | boolean>

export const HOST = "cantrip.mistystep.io"
export const MAX_BODY = 4096

// Each event and the fields (with allowed values) it may carry.
const EVENTS: Record<string, Record<string, RegExp>> = {
  $pageview: {},
  download_clicked: { target: /^(mac|linux|checksums|install_guide|provenance|release_notes|all_releases|sample_audio|releases_page)$/ },
  sample_played: { media: /^(voice_sample|indicator_clip)$/ },
  releases_viewed: {},
}
export const ERROR_TYPES = ["Error", "TypeError", "RangeError", "ReferenceError", "SyntaxError", "EvalError", "URIError", "AggregateError", "DOMException", "UnhandledRejection"]
const PATH = /^\/[\w./-]{0,80}$/

const LOCAL_IP = /^(127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|::1$|f[cd]|fe80:)/i

/**
 * Deliver only HTTPS requests for the public host from a real client. This
 * excludes localhost, *.workers.dev and `wrangler dev`, which rewrites local
 * requests to http://cantrip.mistystep.io from 127.0.0.1. Missing secrets
 * suppress delivery separately.
 */
export function deliverable(request: Request) {
  const url = new URL(request.url)
  const client = request.headers.get("cf-connecting-ip")
  return url.hostname === HOST && url.protocol === "https:" && !!client && !LOCAL_IP.test(client)
}

export function trafficSource(userAgent: string | null) {
  if (userAgent?.includes("MistyStep-Simulacra")) return "simulacra"
  if (userAgent?.includes("MistyStep-QA")) return "qa"
  return "visitor"
}

/** Scope shared by every PostHog event and Sentry error from this site. */
export function scope(request: Request): Props {
  return {
    $host: HOST,
    project: "cantrip",
    repo: "misty-step/cantrip",
    environment: "production",
    traffic_source: trafficSource(request.headers.get("user-agent")),
  }
}

/** Drop query strings, fragments and anything outside a plain site path. */
export function cleanPath(value: unknown) {
  if (typeof value !== "string") return "/"
  const path = value.split(/[?#]/)[0]
  return PATH.test(path) ? path : "/"
}

/** Redact anything that could identify a person or carry a secret. */
export function cleanMessage(value: unknown) {
  if (typeof value !== "string") return ""
  return value
    .replace(/\b[a-z][a-z\d+.-]*:\/\/\S+/gi, "<url>")
    .replace(/\S+@\S+/g, "<email>")
    .replace(/\d{4,}/g, "<n>")
    .replace(/[^\w .,:;'"()<>[\]{}=!?/-]/g, "")
    .slice(0, 160)
}

/** A daily-rotating visitor id from connection details. Nothing is stored. */
export async function visitor(request: Request, salt: string) {
  const day = new Date().toISOString().slice(0, 10)
  const seed = [day, salt, request.headers.get("cf-connecting-ip") ?? "", request.headers.get("user-agent") ?? ""].join("|")
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(seed)))
  return Array.from(digest.slice(0, 12), byte => byte.toString(16).padStart(2, "0")).join("")
}

export function post(ctx: Wait, url: string, body: string, type: string) {
  const sent = fetch(url, { method: "POST", headers: { "content-type": type }, body, redirect: "manual", signal: AbortSignal.timeout(3000) })
    .then(async response => { console.log("telemetry", new URL(url).hostname, response.status); await response.body?.cancel(); return response.status },
      () => { console.warn("telemetry", new URL(url).hostname, "unreachable"); return 0 })
  ctx.waitUntil(sent)
  return sent
}

/** A PostHog capture body. Exported for tests. */
export function posthogEvent(key: string, event: string, distinctId: string, props: Props) {
  return {
    api_key: key,
    event,
    distinct_id: distinctId,
    timestamp: new Date().toISOString(),
    properties: { ...props, $process_person_profile: false, $geoip_disable: true },
  }
}

/** Where a DSN's envelopes go, or undefined for a malformed DSN. */
export function sentryEndpoint(dsn: string | undefined) {
  if (!dsn || !URL.canParse(dsn)) return
  const url = new URL(dsn)
  const match = /^(.*)\/(\d+)\/?$/.exec(url.pathname)
  if (!match || url.protocol !== "https:" || !/^\w+$/.test(url.username)) return
  return `${url.origin}${match[1]}/api/${match[2]}/envelope/?sentry_key=${url.username}&sentry_version=7`
}

export interface Failure { type: string; message: string; runtime: "browser" | "worker"; path: string; file?: string; line?: number; column?: number }

/** One Sentry envelope: header, item header and event, newline-separated. */
export function sentryEnvelope(dsn: string, failure: Failure, tags: Props) {
  const event_id = crypto.randomUUID().replaceAll("-", "")
  const timestamp = new Date().toISOString()
  const frame = failure.file ? [{ filename: failure.file, lineno: failure.line, colno: failure.column, in_app: true }] : undefined
  const event = {
    event_id,
    timestamp,
    platform: "javascript",
    level: "error",
    logger: failure.runtime,
    environment: "production",
    server_name: HOST,
    transaction: failure.path,
    tags: { ...tags, runtime: failure.runtime },
    request: { url: `https://${HOST}${failure.path}` },
    exception: { values: [{ type: failure.type, value: failure.message || failure.type, ...(frame ? { stacktrace: { frames: frame } } : {}) }] },
  }
  return [JSON.stringify({ event_id, sent_at: timestamp, dsn }), JSON.stringify({ type: "event" }), JSON.stringify(event)].join("\n")
}

export function report(env: Env, ctx: Wait, failure: Failure, tags: Props) {
  const endpoint = sentryEndpoint(env.SENTRY_DSN)
  if (!endpoint) return Promise.resolve(0)
  return post(ctx, endpoint, sentryEnvelope(env.SENTRY_DSN!, failure, tags), "application/x-sentry-envelope")
}

/** Parse a beacon into a PostHog event or a browser failure, or reject it. */
export function parseBeacon(body: unknown): { event: string; props: Props } | { failure: Failure } | undefined {
  if (!body || typeof body !== "object") return
  const data = body as Record<string, unknown>
  const path = cleanPath(data.path)
  if (data.event === "error" && data.error && typeof data.error === "object") {
    const error = data.error as Record<string, unknown>
    const position = (n: unknown) => Number.isInteger(n) && (n as number) > 0 && (n as number) < 1e7 ? (n as number) : undefined
    const file = typeof error.file === "string" && /^\/[\w./-]{0,80}$/.test(error.file) ? error.file : undefined
    return { failure: {
      type: ERROR_TYPES.includes(error.type as string) ? error.type as string : "Error",
      message: cleanMessage(error.message),
      runtime: "browser",
      path,
      file,
      line: file ? position(error.line) : undefined,
      column: file ? position(error.column) : undefined,
    } }
  }
  const allowed = typeof data.event === "string" && Object.hasOwn(EVENTS, data.event) ? EVENTS[data.event] : undefined
  if (!allowed) return
  const props: Props = { $pathname: path, $current_url: `https://${HOST}${path}` }
  if (typeof data.referrer === "string" && /^[a-z\d.-]{1,80}$/i.test(data.referrer) && data.referrer !== HOST) {
    props.$referring_domain = data.referrer.toLowerCase()
  }
  for (const [field, pattern] of Object.entries(allowed)) {
    const value = data[field]
    if (typeof value === "string" && pattern.test(value)) props[field] = value
  }
  return { event: data.event as string, props }
}

