// The real Swift client, C ABI and Rust core. No production URL or Keychain.
import {spawn} from "node:child_process"
import {once} from "node:events"
import {mkdtemp, rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {localServer} from "./local.mjs"

const scratch = await mkdtemp(join(tmpdir(), "cantrip-pair-"))
process.env.ACCOUNT_LIMIT_GB = "100"
const server = localServer()
try {
  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  const child = spawn(process.argv[2], [scratch], {
    stdio: "inherit", timeout: 60_000,
    env: {...process.env, CANTRIP_TEST_PORT: String(server.address().port)},
  })
  const [code] = await once(child, "exit")
  if (code !== 0) throw Error("Apple account round trip failed")
} finally {
  server.close()
  await rm(scratch, {recursive: true, force: true})
}
