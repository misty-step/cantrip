// The real Swift client, C ABI and Rust core. No production URL or Keychain.
import {spawn} from "node:child_process"
import {once} from "node:events"
import {createServer} from "node:http"
import {mkdtemp, rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {localServer} from "./local.mjs"

const scratch = await mkdtemp(join(tmpdir(), "cantrip-pair-"))
process.env.ACCOUNT_LIMIT_GB = "100"
const server = localServer()
// A network that answers for the service with a page of its own.
const blocked = createServer((_, response) => {
  response.writeHead(403, {"Content-Type": "text/html"})
  response.end("<html><title>Blocked</title></html>")
})
try {
  for (const each of [server, blocked]) {
    each.listen(0, "127.0.0.1")
    await once(each, "listening")
  }
  const child = spawn(process.argv[2], [scratch], {
    stdio: "inherit", timeout: 60_000,
    env: {...process.env, CANTRIP_TEST_PORT: String(server.address().port),
      CANTRIP_BLOCKED_PORT: String(blocked.address().port)},
  })
  const [code] = await once(child, "exit")
  if (code !== 0) throw Error("Apple account round trip failed")
} finally {
  server.close()
  blocked.close()
  await rm(scratch, {recursive: true, force: true})
}
