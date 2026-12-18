// Run the real Swift account clients against the service's SQLite handler.
// Only synthetic invitations are accepted and nothing is sent off this machine.
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { createServer } from 'node:http'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { once } from 'node:events'
import { handle, hash } from './api.mjs'

const dir = await mkdtemp(join(tmpdir(), 'cantrip-pair-'))
const invite = randomBytes(32).toString('hex')
const id = await hash(invite)
const db = new DatabaseSync(':memory:')
const sql = { exec: (q, ...args) => db.prepare(q).all(...args) }
const server = createServer(async (req, res) => {
  try {
    const token = req.headers.authorization?.match(/^Bearer ([0-9a-f]{64})$/)?.[1]
    if (!token || req.method !== 'POST' || req.url !== '/v1') throw Error()
    const chunks = []
    for await (const bytes of req) chunks.push(bytes)
    const body = JSON.parse(Buffer.concat(chunks))
    if (body.id !== id) throw Error()
    if (body.op === 'reserve') body.value = body.amount
    const [status, reply] = handle(sql, await hash(token), body)
    res.writeHead(status, {'Content-Type': 'application/json'})
    res.end(JSON.stringify(reply))
  } catch { res.writeHead(400); res.end('{}') }
})
try {
  await writeFile(join(dir, 'invite'), invite, {mode: 0o600})
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  const child = spawn(process.argv[2], [join(dir, 'invite')], {
    stdio: 'inherit', env: {...process.env, CANTRIP_TEST_PORT: String(server.address().port)},
    timeout: 60_000,
  })
  const [code] = await once(child, 'exit')
  if (code !== 0) throw Error('Apple account round trip failed')
} finally {
  server.close()
  db.close()
  await rm(dir, {recursive: true, force: true})
}
