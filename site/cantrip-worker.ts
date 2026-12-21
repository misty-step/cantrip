// cantrip.mistystep.io: Cloudflare Assets serve every page and file. This
// Worker runs only for /api/* and turns first-party beacons into PostHog
// events and Sentry errors. Visitors load no third-party script and get no
// cookie. Export only the handler: workerd treats named exports as entrypoints.
import {
  ERROR_TYPES, MAX_BODY, cleanMessage, cleanPath, deliverable, parseBeacon, post, posthogEvent, report, scope,
  sentryEndpoint, visitor, type Env, type Wait,
} from "./cantrip-telemetry"

const empty = (status: number, outcome?: string) =>
  new Response(null, { status, headers: { "cache-control": "no-store", ...(outcome ? { "x-telemetry": outcome } : {}) } })

const outcome = (status: number) => status >= 200 && status < 300 ? "sent" : "failed"

async function beacon(request: Request, env: Env, ctx: Wait) {
  if (request.method !== "POST") return new Response(null, { status: 405, headers: { allow: "POST" } })
  const text = await request.text()
  if (text.length > MAX_BODY) return empty(413)
  let body: unknown
  try { body = JSON.parse(text) } catch { return empty(400) }
  const parsed = parseBeacon(body)
  if (!parsed) return empty(400)
  if (!deliverable(request)) return empty(204, "suppressed")
  const tags = scope(request)
  if ("failure" in parsed) {
    if (!sentryEndpoint(env.SENTRY_DSN)) return empty(204, "suppressed")
    return empty(204, outcome(await report(env, ctx, parsed.failure, tags)))
  }
  if (!env.POSTHOG_API_KEY) return empty(204, "suppressed")
  const host = env.POSTHOG_HOST && URL.canParse(env.POSTHOG_HOST) ? env.POSTHOG_HOST : "https://us.i.posthog.com"
  const id = await visitor(request, env.POSTHOG_API_KEY)
  const status = await post(ctx, new URL("/i/v0/e/", host).href, JSON.stringify(posthogEvent(env.POSTHOG_API_KEY, parsed.event, id, { ...parsed.props, ...tags })), "application/json")
  return empty(204, outcome(status))
}

export default {
  async fetch(request: Request, env: Env, ctx: Wait): Promise<Response> {
    const url = new URL(request.url)
    try {
      if (url.pathname === "/api/t") return await beacon(request, env, ctx)
      if (url.pathname.startsWith("/api/")) return new Response("Not found\n", { status: 404, headers: { "content-type": "text/plain; charset=utf-8" } })
      return await env.ASSETS.fetch(request)
    } catch (error) {
      if (deliverable(request)) {
        const name = (error as Error)?.name
        await report(env, ctx, {
          type: ERROR_TYPES.includes(name) ? name : "Error",
          message: cleanMessage((error as Error)?.message),
          runtime: "worker",
          path: cleanPath(url.pathname),
        }, scope(request)).catch(() => 0)
      }
      return new Response("Something went wrong\n", { status: 500, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" } })
    }
  },
}
