# Cantrip Site PostHog & Sentry Telemetry (`cantrip.mistystep.io`)

## Promises

1. Public site visits and failures produce only the scoped, privacy-safe events below. Keep test traffic distinguishable and previews silent.

## Why
`cantrip.mistystep.io` currently serves static assets with zero PostHog or Sentry telemetry, so Overmind Vitals shows 0 PostHog events. Production secrets `POSTHOG_API_KEY` and `SENTRY_DSN` are already bound on Cloudflare Worker `cantrip`.

## Scope Boundary (Important)
- Only touch the Cantrip website under `site/cantrip/`, `site/wrangler.cantrip.jsonc`, and a new isolated Cantrip Worker entrypoint (e.g. `site/cantrip-worker.ts`).
- **Do NOT touch** legacy Hex `site/worker.ts` (`anoma.ly`) or any desktop/Rust/macOS/iOS/Android app code.

## Desired Behavior
- Add a tiny isolated Cloudflare Worker entrypoint referenced by `site/wrangler.cantrip.jsonc` with `assets: { directory: "../dist/cantrip-site", binding: "ASSETS", not_found_handling: "404-page", run_worker_first: ["/api/*"] }` so all static HTML/media continue serving directly from Cloudflare Assets while `POST /api/t` handles first-party telemetry beacons.
- Emit privacy-safe PostHog events from `cantrip.mistystep.io` (`$pageview`, `download_clicked`, `sample_played`, `releases_viewed`) via `navigator.sendBeacon` / `fetch` to `/api/t` (zero third-party browser scripts, zero cookies, `$process_person_profile: false`, `$geoip_disable: true`), stamped with `$host: "cantrip.mistystep.io"`, `project: "cantrip"`, `repo: "misty-step/cantrip"`, and `environment: "production"`.
- Forward sanitized browser `error`/`unhandledrejection` beacons and Worker 5xx errors to `env.SENTRY_DSN` via lightweight Sentry envelope POST.
- Detect `MistyStep-Simulacra` and `MistyStep-QA` in `User-Agent` and set `traffic_source: "simulacra"` or `"qa"`.
- Suppress PostHog and Sentry delivery on localhost / `*.workers.dev` / missing secrets.

## Verification
- Automated unit tests cover the Cantrip Worker `/api/t` endpoint, closed event vocabulary, scoping tags, QA/Simulacra UA tagging, non-prod suppression, and Sentry envelope formatting without touching `site/worker.ts`.
- After deploy to `https://cantrip.mistystep.io`, verify live pageviews appear in PostHog scoped to `cantrip.mistystep.io` and Overmind `/api/projects/misty-step/cantrip/vitals` reports live PostHog activity and healthy Sentry.
