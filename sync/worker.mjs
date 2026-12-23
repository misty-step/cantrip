import { DurableObject } from "cloudflare:workers"
import { accountLimit } from "./api.mjs"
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
  alarm() {
    return recordings.alarm(this.#vault)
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
