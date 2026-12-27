// cantrip.mistystep.io: Cloudflare Assets serve every page and file. This
// Worker serves the build revision and turns first-party beacons into PostHog
// events and Sentry errors. Visitors load no third-party script and get no
// cookie. Export only the handler: workerd treats named exports as entrypoints.
import {
  ERROR_TYPES, EVENTS, MAX_BODY, cleanPath, deliverable, parseBeacon, post, posthogEvent, report, scope,
  sentryEndpoint, sentryEvent, visitor, type Env, type Failure, type Wait,
} from "./cantrip-telemetry"

const empty = (status: number, outcome?: string) =>
  new Response(null, { status, headers: { "cache-control": "no-store", ...(outcome ? { "x-telemetry": outcome } : {}) } })

const outcome = (status: number) => status >= 200 && status < 300 ? "sent" : "failed"

/**
 * A suppressed beacon answers with exactly what would have been sent, minus
 * keys, so previews and QA can check scoping and contents without delivery.
 */
const dryRun = (reason: string, destination: "posthog" | "sentry", payload: unknown, status = 200) =>
  Response.json({ delivery: "suppressed", reason, destination, payload },
    { status, headers: { "cache-control": "no-store", "x-telemetry": "suppressed" } })

// `worker_check` fails on purpose so operators and QA can watch a Worker 5xx
// reach Sentry. It can't send more than an error beacon already can.
class WorkerCheck extends Error {
  constructor() { super("Worker check: deliberate failure") }
}
const ACCEPTED = [...Object.keys(EVENTS), "error", "worker_check"]
const rejected = (problem: string) =>
  Response.json({ error: problem, accepted: ACCEPTED }, { status: 400, headers: { "cache-control": "no-store" } })

async function beacon(request: Request, env: Env, ctx: Wait) {
  if (request.method !== "POST") return new Response(null, { status: 405, headers: { allow: "POST" } })
  const text = await request.text()
  if (text.length > MAX_BODY) return empty(413)
  let body: unknown
  try { body = JSON.parse(text) } catch { return rejected("Send a JSON object.") }
  if ((body as { event?: unknown } | null)?.event === "worker_check") throw new WorkerCheck()
  const parsed = parseBeacon(body)
  if (!parsed) return rejected("Unknown or malformed event.")
  const live = deliverable(request)
  const tags = scope(request)
  if ("failure" in parsed) {
    const reason = !live ? "not production" : !sentryEndpoint(env.SENTRY_DSN) ? "SENTRY_DSN not bound" : ""
    if (reason) return dryRun(reason, "sentry", sentryEvent(parsed.failure, tags))
    return empty(204, outcome(await report(env, ctx, parsed.failure, tags)))
  }
  const reason = !live ? "not production" : !env.POSTHOG_API_KEY ? "POSTHOG_API_KEY not bound" : ""
  const id = await visitor(request, env.POSTHOG_API_KEY ?? "")
  const event = posthogEvent(env.POSTHOG_API_KEY ?? "", parsed.event, id, { ...parsed.props, ...tags })
  if (reason) {
    const { api_key: _key, ...payload } = event
    return dryRun(reason, "posthog", payload)
  }
  const host = env.POSTHOG_HOST && URL.canParse(env.POSTHOG_HOST) ? env.POSTHOG_HOST : "https://us.i.posthog.com"
  return empty(204, outcome(await post(ctx, new URL("/i/v0/e/", host).href, JSON.stringify(event), "application/json")))
}

export default {
  async fetch(request: Request, env: Env, ctx: Wait): Promise<Response> {
    const url = new URL(request.url)
    try {
      if (url.pathname === "/api/health") {
        if (request.method !== "GET" && request.method !== "HEAD") {
          return new Response(null, { status: 405, headers: { allow: "GET, HEAD" } })
        }
        // Overmind Watch reads the same revision stamped into the pages.
        return await env.ASSETS.fetch(new Request(new URL("/health.json", url), { method: request.method }))
      }
      if (url.pathname === "/api/t") return await beacon(request, env, ctx)
      if (url.pathname.startsWith("/api/")) return new Response("Not found\n", { status: 404, headers: { "content-type": "text/plain; charset=utf-8" } })
      return await env.ASSETS.fetch(request)
    } catch (error) {
      const name = (error as Error)?.name
      const failure: Failure = {
        type: ERROR_TYPES.includes(name) ? name : "Error",
        // Only the Worker's own check names itself; other messages stay out.
        ...(error instanceof WorkerCheck ? { message: error.message } : {}),
        runtime: "worker",
        path: cleanPath(url.pathname),
      }
      const reason = !deliverable(request) ? "not production" : !sentryEndpoint(env.SENTRY_DSN) ? "SENTRY_DSN not bound" : ""
      if (reason) return dryRun(reason, "sentry", sentryEvent(failure, scope(request)), 500)
      const status = await report(env, ctx, failure, scope(request)).catch(() => 0)
      return new Response("Something went wrong\n", { status: 500, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store", "x-telemetry": outcome(status) } })
    }
  },
}
