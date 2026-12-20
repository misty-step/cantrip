import { DurableObject } from "cloudflare:workers"
import { handle } from "./api.mjs"
import { dispatch } from "./gateway.mjs"

export class Vault extends DurableObject {
  apply(auth, body) {
    const storage = this.ctx.storage
    return storage.transactionSync(() => handle(storage.sql, auth, body))
  }
}

export default {
  fetch(request, env) {
    return dispatch(request, id => env.ACCOUNTS?.split(",").includes(id), (auth, body) => {
      const stub = env.VAULT.get(env.VAULT.idFromName(body.id))
      return stub.apply(auth, body)
    })
  }
}
