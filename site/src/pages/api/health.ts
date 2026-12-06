import { siteIdentity } from '../../lib/site-identity.mjs';

// `/api/health`: the deployment's identity (service, environment, release
// commit), served as a static asset; no secrets, no readiness claims about
// the desktop app. `public/_headers` gives it a JSON content type.
export function GET() {
  return new Response(JSON.stringify({ status: 'ok', ...siteIdentity }) + '\n', {
    headers: { 'Content-Type': 'application/json' },
  });
}
