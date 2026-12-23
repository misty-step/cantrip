// Each invocation runs in one synchronous transaction inside a single-account DO.
export const limit = 1_000_000_000
// The Worker's variable is a whole number of GB. Anything else means 1 GB.
export const accountLimit = gb => /^[1-9]\d{0,5}$/.test(gb) ? gb * 1_000_000_000 : limit
export const hex = s => typeof s === "string" && /^[0-9a-f]{64}$/.test(s)
const box = (s, max = 820_000) => typeof s === "string" && s.length >= 40 &&
  s.length <= max && s.length % 4 === 0 && /^[a-zA-Z0-9+/]+={0,2}$/.test(s)
export const hash = async text => [...new Uint8Array(await crypto.subtle.digest(
  "SHA-256", new TextEncoder().encode(text)))].map(x => x.toString(16).padStart(2,"0")).join("")

// Whether the account was created here and not deleted since. This only reads,
// so asking about an account that never existed stores nothing.
export const exists = sql =>
  Array.from(sql.exec("SELECT 1 FROM sqlite_master WHERE name = 'vault'")).length > 0 &&
  Array.from(sql.exec("SELECT 1 FROM vault WHERE key IN ('epoch','owner')")).length > 0

const denied = [403, {}], invalid = [400, {}], conflict = [409, {}], ok = [200, {}]
const providers = ["Gemini","OpenRouter"]
// One encrypted document for vocabulary, provider choices and preferences.
export const settingsLimit = 262_144
// Audio blocks an account can send to R2 in a month, about twice what 100 GB
// holds. Each one costs money, even if it is refused or deleted afterwards.
export const uploadLimit = 400_000
const object = value => value !== null && typeof value === "object" && !Array.isArray(value)
const validWrap = entry => object(entry) && hex(entry.proof) && box(entry.envelope, 131072)
const validCredentials = (values, slots) => object(values) &&
  Object.keys(values).length === slots.length && slots.every(k => box(values[k],8192))

// An answer about an audio block in R2 has a third item, the object's key, for
// the caller to write or read. After writing, it calls again with the key as
// `written` and gets it back if the block is now recorded.
export function handle(sql, auth, request, now = Date.now(), cap = limit, written) {
  const exec = (...args) => Array.from(sql.exec(...args))
  exec("CREATE TABLE IF NOT EXISTS vault (key TEXT PRIMARY KEY, val TEXT, rev TEXT) WITHOUT ROWID")
  // Devices list notes every few seconds. Without this, each time would also
  // read a row for every audio block.
  exec("CREATE INDEX IF NOT EXISTS notes ON vault(key, rev) WHERE key GLOB '*:note:*'")
  // What to delete from R2, by the start of its key, and when. The account's
  // own prefix waits here with no time until the account is deleted. Every
  // request looks up the earliest time, so that has an index.
  exec("CREATE TABLE IF NOT EXISTS purge (prefix TEXT PRIMARY KEY, due INTEGER) WITHOUT ROWID")
  exec("CREATE INDEX IF NOT EXISTS due ON purge(due)")
  // Blocks sent to R2 in each month. Deleting the account keeps this, so that
  // creating it again doesn't start the count again.
  exec("CREATE TABLE IF NOT EXISTS uploads (month TEXT PRIMARY KEY, n INTEGER) WITHOUT ROWID")
  const get = key => exec("SELECT val FROM vault WHERE key = ?", key)[0]?.val
  const set = (key, val, rev = "") => exec("INSERT OR REPLACE INTO vault VALUES (?,?,?)",key,val,rev)
  const del = key => exec("DELETE FROM vault WHERE key = ?",key)
  const all = prefix => exec("SELECT key,val FROM vault WHERE key GLOB ? ORDER BY key",prefix+"*")
  const credentials = () => Object.fromEntries(providers.filter(k => get(k)).map(k => [k,get(k)]))
  const abandon = () => exec("UPDATE purge SET due = ? WHERE due IS NULL", now)
  // A Worker from before R2 deletes an account by emptying `vault` alone.
  if (!get("prefix")) abandon()
  const store = {exec, get, set, del, all, credentials, abandon, now, cap, written}
  const answer = request.protocol === 2 ? peers(store, auth, request)
    : get("epoch") != null ? denied
    : legacy({...store, cap:Math.min(cap,limit)}, auth, request)
  // Refused since the upload began, or another upload stored this block first.
  if (written && !answer[2]) exec("INSERT OR REPLACE INTO purge VALUES (?,?)", written, now)
  return answer
}

function peers(store, auth, request) {
  const {exec, get, set, del, all, abandon, now, cap} = store
  const {id, op, name, tokenHash, publicKey, value, wraps, previousCredentials} = request
  const epoch = Number(get("epoch") ?? -1)
  const device = key => JSON.parse(get("device:"+key) ?? "null")
  const devices = () => all("device:").map(r => ({id:r.key.slice(7), ...JSON.parse(r.val)}))
  const unused = key => hex(key) && key !== id && !device(key) && !get("revoked:"+key) && !get("issued:"+key)
  const register = (key, publicKey, {proof, envelope}) => {
    set("device:"+key, JSON.stringify({publicKey, proof}))
    set("envelope:"+key, envelope)
  }

  if (op === "create") {
    if (auth !== id || epoch >= 0 || get("owner") || !unused(tokenHash)) return denied
    if (!hex(publicKey) || !validWrap(request)) return invalid
    register(tokenHash, publicKey, request)
    set("epoch", "0")
    del("deleted")
    return ok
  }
  if (op === "migrate") {
    if (!hex(publicKey) || !validWrap(request)) return invalid
    if (epoch === -1) {
      // The first legacy bearer freezes v1 in the same transaction. Keep
      // the original namespaces and ciphertext in place; no bulk rewrite.
      const mac = get("owner"), ios = get("phone")
      if (!mac || (auth !== mac && auth !== ios)) return denied
      for (const [source, key] of [["mac",mac],["ios",ios]]) {
        if (!key) continue
        set("legacy:"+source, key)
        set("device:"+key, JSON.stringify({publicKey:null, proof:null}))
      }
      for (const k of ["owner","phone","envelope","challenge","waiting","until","reserve:mac","reserve:ios"]) del(k)
      set("epoch", "0")
    } else if (epoch !== 0 || device(auth)?.publicKey !== null) return denied
    register(auth, publicKey, request)
    return ok
  }
  // Refusing a device makes it forget its keys, so missing data is an outage.
  if (epoch < 0) return get("deleted") ? denied : [503, {}]

  // Each member can issue one outstanding invitation, bound to that member.
  // Never reuse a challenge, including cancelled and expired invitations.
  const invitations = () => all("pair:").map(r => [r.key, JSON.parse(r.val)])
  if (op === "join") {
    const active = invitations().find(([,p]) => p.challenge === auth && p.until > now)
    if (!active || !unused(tokenHash) || !hex(publicKey)) return denied
    const [key, {until}] = active
    set(key, JSON.stringify({until, waiting:{id:tokenHash,publicKey}}))
    return ok
  }
  const me = device(auth)
  if (!me?.publicKey) {
    if (op === "state" && invitations().some(([,p]) => p.waiting?.id === auth && p.until > now)) return [202,{}]
    return denied
  }
  if (["pair","cancel","approve","revoke","destroy","share","reserve","chunk","put","remove","settings"].includes(op) &&
      request.epoch !== epoch) return conflict

  const key = "pair:"+auth
  const invite = JSON.parse(get(key) ?? "null")
  const pending = invite?.until > now
  // Only existing v1 accounts have provider-named entries. In new
  // accounts even the two provider slots are opaque per-account tags.
  const legacy = !!get("legacy:mac")
  const credentials = () => legacy ? store.credentials() : JSON.parse(get("slots") || "{}")
  const save = values => {
    if (!legacy) return set("slots",JSON.stringify(values))
    for (const k of providers) values[k] ? set(k,values[k]) : del(k)
  }
  if (op === "state") return [200, {
    epoch, legacy, devices:devices(), used:Number(get("used") || 0), limit:cap, credentials:credentials(),
    envelope:get("envelope:"+auth), pending, waiting:pending ? invite.waiting : undefined,
    settings:JSON.parse(get("settings") ?? "null") ?? undefined
  }]
  // Any member replaces the settings it last read. A competing write changes
  // the version first, so the loser merges and retries instead of erasing it.
  if (op === "settings") {
    const current = JSON.parse(get("settings") ?? "null")?.version ?? 0
    if (!Number.isSafeInteger(request.version) || !box(value,settingsLimit)) return invalid
    if (request.version !== current) return conflict
    set("settings", JSON.stringify({value, epoch, version:current+1}))
    return ok
  }
  if (op === "pair") {
    if (!unused(tokenHash)) return denied
    set("issued:"+tokenHash, "1")
    set(key, JSON.stringify({challenge:tokenHash, until:now+300_000}))
    return ok
  }
  if (op === "cancel") {
    del(key)
    return ok
  }
  if (op === "approve") {
    if (!pending || !unused(tokenHash) || tokenHash !== invite.waiting?.id ||
        publicKey !== invite.waiting.publicKey) return denied
    if (!validWrap(request)) return invalid
    register(tokenHash, publicKey, request)
    del(key)
    return ok
  }
  if (op === "revoke") {
    if (!hex(name) || !device(name)) return denied
    // Validate the full replacement before changing anything: no missing
    // peer, re-grant to a removed peer or stale credential resurrection.
    const remaining = devices().filter(d => d.id !== name)
    const previous = credentials(), next = request.credentials, slots = Object.keys(previous)
    if (!remaining.length || !object(wraps) || Object.keys(wraps).length !== remaining.length ||
        remaining.some(d => !d.publicKey || !validWrap(wraps[d.id])) ||
        !validCredentials(previousCredentials, slots) || !validCredentials(next, slots) ||
        slots.some(k => previous[k] !== previousCredentials[k] || previous[k] === next[k])) return conflict
    for (const d of remaining) register(d.id, d.publicKey, wraps[d.id])
    save(next)
    set("revoked:"+name, "1")
    del("device:"+name)
    del("envelope:"+name)
    exec("DELETE FROM vault WHERE key GLOB 'pair:*' OR key GLOB 'reserve:*'")
    set("epoch", String(epoch+1))
    return ok
  }
  if (op === "destroy") {
    exec("DELETE FROM vault")
    set("deleted", "1")
    abandon()
    return ok
  }
  if (op === "share") {
    if (legacy ? !providers.includes(name) : !hex(name)) return invalid
    const next = credentials()
    if (value == null) delete next[name]
    else if (box(value,8192)) next[name] = value
    else return invalid
    if (Object.keys(next).length > providers.length) return invalid
    save(next)
    return ok
  }
  const legacySource = ["mac","ios"].find(origin => get("legacy:"+origin) === auth)
  return library(store, request, auth, legacySource, epoch)
}

// Existing Apple accounts remain on their original protocol until migration.
function legacy(store, auth, request) {
  const {exec, get, set, del, credentials, now} = store
  const {id, op, tokenHash, name, value} = request
  const owner = get("owner")
  const phone = get("phone")
  if (op === "create") {
    if (auth !== id || !hex(tokenHash) || (owner && owner !== tokenHash)) return denied
    set("owner", tokenHash)
    return ok
  }
  if (!owner) return denied
  const pending = Number(get("until")) > now
  if (op === "join") {
    if (phone || !pending || auth !== get("challenge") || !hex(tokenHash) || tokenHash === owner) return denied
    set("waiting",tokenHash)
    del("challenge")
    return ok
  }
  if (auth !== owner && auth !== phone) return denied
  const admin = auth === owner
  const clear = () => ["challenge","until","waiting"].forEach(del)
  if (admin && op === "pair") {
    if (phone || !hex(tokenHash)) return invalid
    clear()
    set("challenge",tokenHash)
    set("until",String(now + 300_000))
    return ok
  }
  if (admin && op === "approve") {
    if (!pending || !hex(tokenHash) || tokenHash !== get("waiting") || !box(value,1024)) return denied
    set("phone",tokenHash)
    set("envelope",value)
    clear()
    return ok
  }
  if (op === "unlink") {
    clear()
    for (const k of ["phone","envelope","Gemini","OpenRouter","reserve:mac","reserve:ios"]) del(k)
    return ok
  }
  if (op === "destroy") {
    if (!admin) return denied
    exec("DELETE FROM vault")
    return ok
  }
  // A phone can unlink while the Mac is uploading. Recheck the device
  // for each write so an old grant cannot carry over to its replacement.
  if (["chunk","put","share","reserve"].includes(op) && (!phone || tokenHash !== phone)) return denied
  if (op === "share") {
    if (!admin) return denied
    if (!phone || !["Gemini","OpenRouter"].includes(name)) return denied
    if (value == null) del(name)
    else if (box(value,8192)) set(name,value)
    else return invalid
    return ok
  }
  const used = Number(get("used") || "0")
  if (op === "state") return [200, {
    used, peer: phone, paired: !!phone, pending, waiting: admin && pending ? get("waiting") : undefined,
    envelope: !admin ? get("envelope") : undefined,
    credentials: credentials()
  }]
  const mine = admin ? "mac" : "ios"
  const other = admin ? "ios" : "mac"
  return library(store, request, mine, other)
}

function library({exec,get,set,del,all,now,cap,written}, request, mine, legacy, epoch) {
  const {op,name,value,version,cursor,source} = request
  const peers = epoch != null
  const used = Number(get("used") || "0")
  if (op === "list") {
    if (!peers) {
      if (cursor && !hex(cursor)) return invalid
      const records = exec("SELECT key,rev FROM vault WHERE key GLOB ? AND key > ? ORDER BY key LIMIT 250",
        legacy + ":note:*",legacy + ":note:" + (cursor || ""))
      return [200, {records: records.map(r => ({name:r.key.split(":")[2], version:r.rev}))}]
    }
    if (cursor != null && (typeof cursor !== "string" ||
        !/^(?:mac|ios|[0-9a-f]{64}):note:[0-9a-f]{64}$/.test(cursor))) return invalid
    // Durable Object SQL limits GLOB patterns to less than one device ID.
    const rows = exec(`SELECT key,rev FROM vault WHERE key GLOB '*:note:*' AND key > ?
      AND substr(key,1,instr(key,':')-1) NOT IN (?,?) ORDER BY key LIMIT 251`,
      cursor ?? "", mine, legacy || "-")
    const records = rows.slice(0,250).map(({key,rev}) => {
      const [source,,name] = key.split(":")
      const [version,epoch] = rev.split(":")
      return {source, name, version, epoch:Number(epoch || 0)}
    })
    return [200, {records, ...(rows.length > 250 && {cursor:rows[249].key})}]
  }
  if (!hex(name)) return invalid
  if (op === "get" || op === "audio") {
    if (peers && !hex(source) && source !== "mac" && source !== "ios") return invalid
    const origin = peers ? source : legacy
    const key = origin + (op === "get" ? ":note:" : ":wav:") + name
    const record = exec("SELECT val,rev FROM vault WHERE key = ?",key)[0]
    if (!record) return [404, {}]
    if (!peers) return [200, {value:record.val}]
    const [version,epoch] = record.rev.split(":")
    // Blocks from before R2 are here in full. Base64 never has a colon.
    const data = {value:record.val, epoch:Number(epoch || 0), ...(version && {version})}
    return data.value.startsWith("r2:") ? [200, data, data.value.split(":")[1]] : [200, data]
  }
  // The device names the blocks, because the service can't tell which belong to
  // a note. Repeating a removal changes nothing.
  if (op === "remove" && peers) {
    const {audio} = request
    if (!Array.isArray(audio) || audio.length > 2000 || !audio.every(hex)) return invalid
    let freed = 0
    for (const key of [mine+":note:"+name, ...audio.map(tag => mine+":wav:"+tag)]) {
      const val = get(key)
      if (val == null) continue
      const [, object, size] = val.startsWith("r2:") ? val.split(":") : []
      if (object) exec("INSERT OR REPLACE INTO purge VALUES (?,?)", object, now)
      freed += (object ? Number(size) : val.length * 0.75) + 512
      del(key)
    }
    set("used", String(Math.max(0, used-freed)))
    return ok
  }
  // Preflight an entire recording. Concurrent uploads must honor the
  // unconsumed portion of every other active reservation.
  const reserved = key => {
    const record = JSON.parse(get(key) || "null")
    return record?.until > now ? record.bytes : 0
  }
  const own = "reserve:"+mine
  const otherBytes = () => all("reserve:").reduce((sum,r) => {
    const record = JSON.parse(r.val)
    return sum + (r.key !== own && record.until > now ? record.bytes : 0)
  },0)
  const reserve = bytes => set(own, JSON.stringify({bytes, until:now+300_000}))
  if (op === "reserve") {
    if (!Number.isSafeInteger(value) || value <= 0) return invalid
    if (used + value + otherBytes() > cap) return [507,{}]
    reserve(value)
    return ok
  }
  // Keys in R2 are random, so they say nothing about the account and are never
  // used again after it is deleted. An upload has an hour to finish.
  const claim = () => {
    const month = new Date(now).toISOString().slice(0,7)
    const sent = exec("SELECT n FROM uploads WHERE month = ?", month)[0]?.n ?? 0
    if (sent >= uploadLimit) return [507, {}]
    exec("INSERT OR REPLACE INTO uploads VALUES (?,?)", month, sent+1)
    if (!get("prefix")) {
      set("prefix", crypto.randomUUID()+"/")
      exec("INSERT INTO purge VALUES (?,NULL)", get("prefix"))
    }
    const key = get("prefix")+crypto.randomUUID()
    exec("INSERT INTO purge VALUES (?,?)", key, now+3_600_000)
    return [200, {}, key]
  }
  // It must have begun in this account, not one deleted since, and within the
  // hour: later, the alarm may already be deleting it.
  const accept = () => written.split("/")[0]+"/" === get("prefix") &&
    exec("DELETE FROM purge WHERE prefix = ? AND due > ? RETURNING prefix", written, now).length === 1
  if (op === "put" || op === "chunk") {
    if (!box(value) || (op === "put" && !hex(version))) return invalid
    const key = mine + (op === "put" ? ":note:" : ":wav:") + name
    const prev = get(key)
    if (prev && op === "chunk") return ok
    // Charge decoded ciphertext and reserved per-object overhead, including its index.
    const next = used + (value.length - (prev?.length || 0)) * 0.75 + (prev ? 0 : 512)
    if (next + otherBytes() > cap) return [507, {}]
    const remote = peers && op === "chunk"
    if (remote && !written) return claim()
    if (remote && !accept()) return conflict
    if (op === "put") del(own)
    else reserve(Math.max(0, reserved(own) - (next-used)))
    const rev = op === "put" ? version : ""
    // The size charged lets a later deletion give the space back.
    set(key,remote ? `r2:${written}:${value.length*0.75}` : value,peers ? rev+":"+epoch : rev)
    set("used", String(next))
    return remote ? [200, {}, written] : ok
  }
  return denied
}
