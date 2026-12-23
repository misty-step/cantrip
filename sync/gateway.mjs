import { hash, hex } from "./api.mjs"

// Both endpoints share the account namespace. The URL, not a JSON field,
// selects the protocol. Never forward a bearer token into durable storage.
export async function dispatch(request, approved, apply) {
  const reply = (status, body = {}) => Response.json(body, {status, headers: {"Cache-Control":"no-store"}})
  const path = new URL(request.url).pathname
  if (request.method !== "POST" || !["/v1", "/v2"].includes(path)) return reply(404)
  const size = Number(request.headers.get("content-length"))
  if (!Number.isSafeInteger(size) || size <= 0 || size > 900_000 || request.headers.has("content-encoding")) return reply(413)
  try {
    const auth = request.headers.get("authorization")?.match(/^Bearer ([0-9a-f]{64})$/)?.[1]
    if (!auth) return reply(403)
    const {id, op, tokenHash, name, value, version, cursor, amount, epoch, publicKey,
      proof, envelope, source, wraps, credentials, previousCredentials} = await request.json()
    // A refused device forgets its keys. An account missing from the list is an
    // outage to its devices, and a refusal only to someone starting or joining.
    if (!hex(id) || !approved(id)) return reply(["create","join"].includes(op) ? 403 : 503)
    const [status, data] = await apply(await hash(auth), {
      protocol: path === "/v2" ? 2 : 1, id, op, tokenHash, name, version, cursor,
      value: op === "reserve" ? amount : value, epoch, publicKey, proof, envelope,
      source, wraps, credentials, previousCredentials
    })
    return reply(status, data)
  } catch {
    return reply(400)
  }
}
