// Disposable loopback only. No account data or request logs on disk.
import {createServer} from "node:http"
import {DatabaseSync} from "node:sqlite"
import {pathToFileURL} from "node:url"
import {accountLimit, exists} from "./api.mjs"
import {dispatch} from "./gateway.mjs"
import {alarm, apply} from "./recordings.mjs"

// The parts of a Durable Object's storage that the service uses.
export function memoryStorage(setAlarm) {
  const db = new DatabaseSync(":memory:")
  return {
    setAlarm,
    sql: {exec:(q,...args)=>db.prepare(q).all(...args)},
    transactionSync(run) {
      db.exec("BEGIN")
      try {
        const result = run()
        db.exec("COMMIT")
        return result
      } catch (error) {
        db.exec("ROLLBACK")
        throw error
      }
    },
    close: () => db.close(),
  }
}

// The parts of an R2 bucket that the service uses, with R2's batch size.
export function memoryBucket() {
  const objects = new Map()
  return {
    objects,
    async put(key, bytes) { objects.set(key, Buffer.from(bytes)) },
    async get(key) {
      const bytes = objects.get(key)
      return bytes ? {arrayBuffer:async()=>new Uint8Array(bytes).buffer} : null
    },
    async list({prefix, limit=1000}) {
      const keys = [...objects.keys()].filter(key => key.startsWith(prefix)).sort()
      return {objects:keys.slice(0,limit).map(key => ({key})), truncated:keys.length > limit}
    },
    async delete(keys) {
      if (keys.length > 1000) throw Error("Too many keys")
      for (const key of keys) objects.delete(key)
    },
  }
}

export function localServer(allowlist) {
  const accounts = new Map(), bucket = memoryBucket()
  const cap = accountLimit(process.env.ACCOUNT_LIMIT_GB)
  function open() {
    let timer
    const vault = {bucket, cap, storage:memoryStorage(time => {
      clearTimeout(timer)
      timer = setTimeout(() => alarm(vault), time-Date.now()).unref()
    }), close() {
      clearTimeout(timer)
      vault.storage.close()
    }}
    return vault
  }
  const server = createServer(async (req, res) => {
    try {
      const request = new Request("http://127.0.0.1" + req.url, {
        method:req.method, headers:req.headers, duplex:"half",
        body:req.method === "POST" ? req : null,
      })
      const response = await dispatch(request, id => !allowlist || allowlist.includes(id), (auth, body) => {
        if (!accounts.has(body.id)) accounts.set(body.id, open())
        return apply(accounts.get(body.id), auth, body)
      }, id => accounts.has(id) && exists(accounts.get(id).storage.sql))
      res.writeHead(response.status, Object.fromEntries(response.headers))
      res.end(await response.text())
    } catch {
      res.writeHead(400)
      res.end("{}")
    }
  })
  server.on("close", () => {for (const vault of accounts.values()) vault.close()})
  return server
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const server = localServer()
  server.listen(Number(process.argv[2] ?? 8799), "127.0.0.1", () => console.log(server.address().port))
}
