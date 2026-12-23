// Audio blocks live in R2 and everything else in the account's database. Other
// requests run while R2 is awaited, so storing a block takes two transactions:
// the first checks the request and names a new object, the second checks again
// and records it. Until a row names an object, `purge` lists it for deletion.
import { Buffer } from "node:buffer"
import { handle } from "./api.mjs"

// One alarm serves every deletion, so set it for the earliest. A Worker from
// before R2 drops the alarm, so every request sets it again.
function arm(storage) {
  const [{due}] = storage.sql.exec("SELECT min(due) AS due FROM purge")
  if (due != null) storage.setAlarm(due)
}

export async function apply({storage, bucket, cap, now = Date.now}, auth, request) {
  const run = written => storage.transactionSync(() => {
    const answer = handle(storage.sql, auth, request, now(), cap, written)
    arm(storage)
    return answer
  })
  const [status, data, key] = run()
  if (!key) return [status, data]
  try {
    if (request.op === "audio") {
      const found = await bucket.get(key)
      if (!found) return [404, {}]
      return [200, {...data, value:Buffer.from(await found.arrayBuffer()).toString("base64")}]
    }
    await bucket.put(key, Buffer.from(request.value, "base64"))
  } catch {
    return [503, {}]
  }
  return run(key).slice(0,2)
}

// Delete one batch. An entry goes only when nothing is left under it, so a run
// that is cut short is simply repeated.
export async function alarm({storage, bucket, now = Date.now}) {
  const [next] = storage.sql.exec("SELECT prefix,due FROM purge WHERE due <= ? ORDER BY due LIMIT 1", now())
  if (next) {
    storage.setAlarm(now() + 60_000)
    const {objects} = await bucket.list({prefix:next.prefix})
    if (objects.length) await bucket.delete(objects.map(({key}) => key))
    else storage.sql.exec("DELETE FROM purge WHERE prefix = ? AND due = ?", next.prefix, next.due)
  }
  arm(storage)
}
