import { DurableObject } from "cloudflare:workers"
import { accountLimit, exists } from "./api.mjs"
import { dispatch } from "./gateway.mjs"
import * as recordings from "./recordings.mjs"

export class Vault extends DurableObject {
  #vault = {
    storage: this.ctx.storage,
    bucket: this.env.RECORDINGS,
    cap: accountLimit(this.env.ACCOUNT_LIMIT_GB)
  }
  apply(auth, body) {
    return recordings.apply(this.#vault, auth, body)
  }
  exists() {
    return exists(this.ctx.storage.sql)
  }
  alarm() {
    return recordings.alarm(this.#vault)
  }
}

export default {
  fetch(request, env) {
    const vault = id => env.VAULT.get(env.VAULT.idFromName(id))
    return dispatch(request,
      id => env.ACCOUNTS ? env.ACCOUNTS.split(",").includes(id) : null,
      (auth, body) => vault(body.id).apply(auth, body),
      id => vault(id).exists())
  }
}
