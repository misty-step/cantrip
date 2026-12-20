// Each invocation runs in one synchronous transaction inside a single-account DO.
export const limit = 1_000_000_000
export const hex = s => typeof s === "string" && /^[0-9a-f]{64}$/.test(s)
const box = (s, max = 820_000) => typeof s === "string" && s.length >= 40 &&
  s.length <= max && s.length % 4 === 0 && /^[a-zA-Z0-9+/]+={0,2}$/.test(s)
export const hash = async text => [...new Uint8Array(await crypto.subtle.digest(
  "SHA-256", new TextEncoder().encode(text)))].map(x => x.toString(16).padStart(2,"0")).join("")

export function handle(sql, auth, {id, op, tokenHash, name, value, version, cursor}, now = Date.now(), cap = limit) {
  const exec = (...args) => Array.from(sql.exec(...args))
  exec("CREATE TABLE IF NOT EXISTS vault (key TEXT PRIMARY KEY, val TEXT, rev TEXT) WITHOUT ROWID")
  const get = key => exec("SELECT val FROM vault WHERE key = ?", key)[0]?.val
  const set = (key, val, rev = "") => exec("INSERT OR REPLACE INTO vault VALUES (?,?,?)",key,val,rev)
  const del = key => exec("DELETE FROM vault WHERE key = ?",key)
  const owner = get("owner")
  const phone = get("phone")
  const denied = [403, {}], invalid = [400, {}], ok = [200, {}]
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
    credentials: Object.fromEntries(["Gemini","OpenRouter"].filter(k => get(k)).map(k => [k,get(k)]))
  }]
  const mine = admin ? "mac" : "ios"
  const other = admin ? "ios" : "mac"
  if (op === "list") {
    if (cursor && !hex(cursor)) return invalid
    const records = exec("SELECT key,rev FROM vault WHERE key GLOB ? AND key > ? ORDER BY key LIMIT 250",
      other + ":note:*",other + ":note:" + (cursor || ""))
    return [200, {records: records.map(r => ({name:r.key.split(":")[2], version:r.rev}))}]
  }
  if (!hex(name)) return invalid
  if (op === "get" || op === "audio") {
    const record = get(other + (op === "get" ? ":note:" : ":wav:") + name)
    return record ? [200, {value:record}] : [404, {}]
  }
  // Preflight an entire recording before accepting its first chunk.
  // Concurrent clients account for the other device's remaining reservation.
  const reservation = device => {
    const record = JSON.parse(get("reserve:"+device) || "null")
    return record?.until > now ? record.bytes : 0
  }
  const reserve = bytes => set("reserve:"+mine, JSON.stringify({bytes, until:now+300_000}))
  if (op === "reserve") {
    if (!Number.isSafeInteger(value) || value <= 0) return invalid
    if (used + value + reservation(other) > cap) return [507,{}]
    reserve(value)
    return ok
  }
  if (op === "put" || op === "chunk") {
    if (!box(value) || (op === "put" && !hex(version))) return invalid
    const key = mine + (op === "put" ? ":note:" : ":wav:") + name
    const prev = get(key)
    if (prev && op === "chunk") return ok
    // Charge decoded ciphertext and reserved per-object overhead, including its index.
    const next = used + (value.length - (prev?.length || 0)) * 0.75 + (prev ? 0 : 512)
    if (next + reservation(other) > cap) return [507, {}]
    if (op === "put") del("reserve:"+mine)
    else reserve(Math.max(0, reservation(mine) - (next-used)))
    set(key,value,op === "put" ? version : "")
    set("used", String(next))
    return ok
  }
  return denied
}
