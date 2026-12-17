import { DurableObject } from "cloudflare:workers"
import { handle, hash, hex } from "./api.mjs"

export class Vault extends DurableObject {
  apply(auth, body) {
    const storage = this.ctx.storage
    return storage.transactionSync(() => handle(storage.sql, auth, body))
  }
}

export default {
  async fetch(request, env) {
    const reply = (status, body = {}) => Response.json(body, {status, headers: {"Cache-Control":"no-store"}})
    if (request.method !== "POST" || new URL(request.url).pathname !== "/v1") return reply(404)
    const size = Number(request.headers.get("content-length"))
    if (!size || size > 900_000 || request.headers.get("content-encoding")) return reply(413)
    try {
      const auth = request.headers.get("authorization")?.match(/^Bearer ([0-9a-f]{64})$/)?.[1]
      const {id, op, tokenHash, name, value, version, cursor, amount} = await request.json()
      if (!auth || !hex(id) || !env.ACCOUNTS?.split(",").includes(id)) return reply(403)
      const stub = env.VAULT.get(env.VAULT.idFromName(id))
      const [status, data] = await stub.apply(await hash(auth), {id, op, tokenHash, name, value: op === "reserve" ? amount : value, version, cursor})
      return reply(status,data)
    } catch {
      return reply(400)
    }
  }
}
