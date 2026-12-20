// Disposable loopback only. No account data or request logs on disk.
import {createServer} from "node:http"
import {DatabaseSync} from "node:sqlite"
import {pathToFileURL} from "node:url"
import {handle} from "./api.mjs"
import {dispatch} from "./gateway.mjs"

export function localServer(allowlist) {
  const accounts = new Map()
  function apply(auth, body) {
    if (!accounts.has(body.id)) accounts.set(body.id, new DatabaseSync(":memory:"))
    const db = accounts.get(body.id)
    db.exec("BEGIN")
    try {
      const result = handle({exec:(q,...args)=>db.prepare(q).all(...args)}, auth, body)
      db.exec("COMMIT")
      return result
    } catch (error) {
      db.exec("ROLLBACK")
      throw error
    }
  }
  const server = createServer(async (req, res) => {
    try {
      const request = new Request("http://127.0.0.1" + req.url, {
        method:req.method, headers:req.headers, duplex:"half",
        body:req.method === "POST" ? req : null,
      })
      const response = await dispatch(request, id => !allowlist || allowlist.includes(id), apply)
      res.writeHead(response.status, Object.fromEntries(response.headers))
      res.end(await response.text())
    } catch {
      res.writeHead(400)
      res.end("{}")
    }
  })
  server.on("close", () => {for (const db of accounts.values()) db.close()})
  return server
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const server = localServer()
  server.listen(Number(process.argv[2] ?? 8799), "127.0.0.1", () => console.log(server.address().port))
}
