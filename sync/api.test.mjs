import {test} from "node:test"
import assert from "node:assert/strict"
import {DatabaseSync} from "node:sqlite"
import {accountLimit, handle, limit, uploadLimit} from "./api.mjs"
import {memoryBucket, memoryStorage} from "./local.mjs"
import {alarm, apply} from "./recordings.mjs"

const [id, mac, challenge, phone, thief, name] = [..."abcdef"].map(x=>x.repeat(64))
const value = "A".repeat(400)
function fixture() {
  const db = new DatabaseSync(":memory:")
  const sql = {exec:(q,...args)=>db.prepare(q).all(...args)}
  let time = 1
  function run(auth, op, options={}, status=200) {
    const [code,data] = handle(sql,auth,{id,op,tokenHash:phone,...options}, time, 2500)
    assert.equal(code,status,op)
    return data
  }
  run(id,"create",{tokenHash:mac})
  run(mac,"pair",{tokenHash:challenge})
  return { run, expire:()=>time+=300001, pair:()=>{
    run(challenge,"join",{tokenHash:phone})
    run(mac,"approve",{tokenHash:phone,value})
  }}
}
test("creation and pairing require the invitation, a fresh scan and exact approval",()=>{
  const {run,expire}=fixture()
  run(id,"create",{tokenHash:thief},403)
  run(thief,"create",{tokenHash:mac},403)
  run(thief,"join",{tokenHash:phone},403)
  run(challenge,"join",{tokenHash:phone})
  run(challenge,"join",{tokenHash:thief},403)
  run(phone,"state",{},403)
  run(mac,"approve",{tokenHash:thief,value},403)
  expire()
  run(mac,"approve",{tokenHash:phone,value},403)
  run(mac,"pair",{tokenHash:challenge})
  expire()
  run(challenge,"join",{tokenHash:phone},403)
})
test("only owner can publish keys, unpairing clears grants and revokes access",()=>{
  const {run,pair}=fixture()
  pair()
  run(phone,"share",{name:"Gemini",value},403)
  run(mac,"share",{name:"Gemini",value})
  assert.equal(run(phone,"state").credentials.Gemini,value)
  run(mac,"share",{name:"Gemini"})
  assert.deepEqual(run(phone,"state").credentials,{})
  run(mac,"share",{name:"OpenRouter",value})
  run(phone,"destroy",{},403)
  run(mac,"unlink")
  run(phone,"state",{},403)
  assert.deepEqual(run(mac,"state").credentials,{})
  run(mac,"destroy")
  run(mac,"state",{},403)
})
test("disjoint libraries, retries, pagination, quota and atomic publication",()=>{
  const {run,pair}=fixture()
  pair()
  run(mac,"chunk",{name,value})
  run(mac,"chunk",{name,value})
  run(mac,"put",{name,value,version:name})
  run(mac,"put",{name,value,version:id})
  run(phone,"put",{name,value,version:id})
  run(phone,"put",{name:thief,value,version:id},507)
  assert.deepEqual(run(phone,"list").records,[{name,version:id}])
  assert.deepEqual(run(mac,"list",{cursor:name}).records,[])
  assert.equal(run(phone,"audio",{name}).value,value)
  run(mac,"audio",{name},404)
  run(thief,"get",{name},403)
  assert.equal(run(phone,"state").used,2436)
})

test("writes require the exact peer even during a transfer",()=>{
  const {run,pair}=fixture()
  pair()
  run(mac,"unlink")
  for (const op of ["chunk","put","share"]) run(mac,op,{name,version:name,value},403)
  run(mac,"pair",{tokenHash:challenge})
  run(challenge,"join",{tokenHash:thief})
  run(mac,"approve",{tokenHash:thief,value})
  run(mac,"chunk",{name,value},403)
  run(mac,"put",{name,value,version:id},403)
  run(mac,"share",{name:"Gemini",value},403)
  run(mac,"share",{name:"Gemini",value,tokenHash:thief})
})
test("reserve a complete note before transfer, including simultaneous sends",()=>{
  const {run,pair,expire}=fixture()
  pair()
  run(mac,"reserve",{name,value:2501},507)
  assert.equal(run(mac,"state").used,0)
  run(mac,"reserve",{name,value:2000})
  run(phone,"reserve",{name,value:600},507)
  run(mac,"chunk",{name,value})
  run(phone,"reserve",{name,value:600},507)
  expire()
  run(phone,"reserve",{name,value:600})
})

const extra = "B".repeat(400)
const rotated = "C".repeat(400)
const token = n => n.toString(16).padStart(64,"0")
const grant = (tokenHash, envelope=value) => ({tokenHash,publicKey:tokenHash,proof:name,envelope})
function registry(t, cap) {
  let time = 1, serial = 0, ring
  const storage = memoryStorage(at => ring = at), bucket = memoryBucket()
  t.after(() => storage.close())
  const vault = {storage, bucket, cap, now:() => time}
  const request = (op, options) => ({protocol:2,id,op,epoch:0,...options})
  // Everything except an audio block is settled in one transaction.
  function send(auth, op, options={}, status=200) {
    const [code, data] = handle(storage.sql, auth, request(op,options), time, cap)
    assert.equal(code,status,op)
    return data
  }
  // The whole path, as the Worker runs it.
  async function call(auth, op, options={}, status=200) {
    const [code, data] = await apply(vault, auth, request(op,options))
    assert.equal(code,status,op)
    return data
  }
  function wait(from, to, epoch=0) {
    const claim = token(++serial)
    send(from,"pair",{tokenHash:claim,epoch})
    send(claim,"join",grant(to))
    send(to,"state",{},202)
    send(claim,"join",grant(token(128)),403)
  }
  return {send, call, wait, storage, bucket, expire:()=>time+=300000, enroll:(from,to,epoch=0)=>{
    wait(from,to,epoch)
    send(from,"approve",{...grant(to,extra),epoch})
  }, ring:()=>alarm(vault), rings:()=>ring-time, async settle(later=0) {
    // Run alarms as they come due, including the ones they set.
    for (time += later; ring <= time;) {
      ring = undefined
      await alarm(vault)
    }
  }}
}

test("single-use pairing binds invitation, approver, token and public key", t=>{
  const {send,wait,enroll,expire}=registry(t)
  send(thief,"create",grant(mac),403)
  send(id,"create",grant(mac))
  send(id,"create",grant(phone),403)
  send(mac,"pair",{tokenHash:challenge})
  expire()
  send(challenge,"join",grant(phone),403)
  send(mac,"pair",{tokenHash:challenge},403)
  wait(mac,phone)
  expire()
  send(mac,"approve",grant(phone),403)
  send(phone,"state",{},403)
  enroll(mac,phone)
  wait(phone,thief)
  send(mac,"approve",grant(thief),403)
  send(phone,"approve",grant(token(124)),403)
  send(phone,"approve",{...grant(thief),publicKey:mac},403)
  send(phone,"approve",grant(thief,"corrupt"),400)
  send(phone,"cancel")
  send(phone,"approve",grant(thief),403)
  send(thief,"state",{},403)
  enroll(phone,thief)
  send(phone,"approve",grant(thief),403)
  assert.equal(send(mac,"state").devices.length,3)
})

test("equal administrators rotate grants atomically, deny stale writes and preserve history", async t=>{
  const {send,call,wait,enroll}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  enroll(phone,thief)
  assert.equal(send(mac,"state").legacy,false)
  send(phone,"share",{name:"Gemini",value},400)
  for(const [a,b] of [[mac,phone],[phone,thief],[thief,mac]]) {
    for(const k of [token(123),token(124)]) {
      for(const ciphertext of [value,extra,null]) {
        send(a,"share",{name:k,value:ciphertext})
        assert.equal(send(b,"state").credentials[k],ciphertext ?? undefined)
      }
    }
    await call(a,"chunk",{name,value})
    send(a,"put",{name,value:extra,version:name})
    assert.equal(send(b,"get",{name,source:a}).value,extra)
    assert.equal((await call(b,"audio",{name,source:a})).value,value)
    const state=send(a,"state")
    assert.equal(state.envelope,a===mac ? value : extra)
    assert.ok(state.devices.every(d=>!d.envelope))
  }
  wait(mac,token(120))
  const wraps = {[phone]:grant(phone,rotated),[thief]:grant(thief,rotated)}
  const rotation = {name:mac,wraps,previousCredentials:{},credentials:{}}
  send(phone,"revoke",{...rotation,wraps:{[phone]:wraps[phone]}},409)
  send(phone,"revoke",{...rotation,wraps:{...wraps,[mac]:grant(mac)}},409)
  send(mac,"share",{name:token(123),value})
  send(phone,"revoke",rotation,409)
  assert.equal(send(mac,"state").epoch,0)
  send(phone,"revoke",{...rotation,previousCredentials:{[token(123)]:value},credentials:{[token(123)]:extra}})
  send(token(120),"state",{},403)
  for(const op of ["list","get","audio","pair","approve","chunk","put","reserve","share","state","destroy","migrate"]) {
    send(mac,op,{name,source:phone,epoch:1,version:name,value,...grant(mac)},403)
  }
  for(const op of ["pair","approve","chunk","put","reserve","share","destroy"]) {
    send(phone,op,{name,version:name,value},409)
  }
  const state=send(thief,"state")
  assert.equal(state.envelope,rotated)
  assert.equal(state.epoch,1)
  assert.equal(state.credentials[token(123)],extra)
  assert.equal(send(thief,"list").records.length,2)
  assert.equal(send(thief,"get",{name,source:mac}).value,extra)
  send(thief,"pair",{epoch:1,tokenHash:token(22)})
  send(token(22),"join",grant(mac),403)
  send(thief,"put",{epoch:1,name,version:id,value})
  assert.equal(send(phone,"get",{name,source:thief}).epoch,1)
  send(phone,"destroy",{epoch:1})
  send(thief,"state",{},403)
})

test("every peer owns one shared settings document and a stale write never erases another", t=>{
  const {send,enroll}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  enroll(phone,thief)
  assert.equal(send(mac,"state").settings,undefined)
  send(mac,"settings",{version:1,value},409)
  for(const bad of [{version:"0",value},{version:0},{version:0,value:null},{version:0,value:"A".repeat(262_148)}]) {
    send(mac,"settings",bad,400)
  }
  for(const [version,peer] of [mac,phone,thief].entries()) {
    const latest = version % 2 ? extra : value
    send(peer,"settings",{version,value:latest})
    send(mac,"settings",{version,value:rotated},409)
    for(const reader of [mac,phone,thief]) {
      const state = send(reader,"state")
      assert.deepEqual(state.settings,{value:latest,epoch:0,version:version+1})
      assert.deepEqual(state.credentials,{})
    }
  }
  const wraps = {[phone]:grant(phone,rotated),[thief]:grant(thief,rotated)}
  send(phone,"revoke",{name:mac,wraps,previousCredentials:{},credentials:{}})
  send(mac,"settings",{version:3,value,epoch:1},403)
  send(thief,"settings",{version:3,value},409)
  send(thief,"settings",{version:3,value:"A".repeat(262_144),epoch:1})
  assert.deepEqual(send(phone,"state").settings.epoch,1)
  send(phone,"destroy",{epoch:1})
})

test("either legacy bearer can migrate, disabling v1 without rewriting the existing library", t=>{
  for (const [first,second,legacy] of [[mac,phone,"ios"],[phone,mac,"mac"]]) {
    const {send,enroll}=registry(t)
    const v1={protocol:1,tokenHash:phone}
    send(id,"create",{protocol:1,tokenHash:mac})
    send(mac,"pair",{protocol:1,tokenHash:challenge})
    send(challenge,"join",v1)
    send(mac,"approve",{...v1,value})
    send(mac,"share",{...v1,value,name:"Gemini"})
    for(const writer of [first,second]) send(writer,"put",{...v1,name,version:id,value})
    send(thief,"migrate",grant(thief),403)
    send(id,"create",grant(thief),403)
    send(first,"migrate",grant(first))
    send(second,"state",v1,403)
    send(second,"state",{},403)
    send(id,"create",{protocol:1,tokenHash:thief},403)
    assert.equal(send(first,"state").legacy,true)
    assert.equal(send(first,"state").credentials.Gemini,value)
    assert.deepEqual(send(first,"list").records,[{source:legacy,name,version:id,epoch:0}])
    assert.equal(send(first,"get",{source:legacy,name}).value,value)
    send(second,"migrate",grant(second))
    send(second,"migrate",grant(second),403)
    enroll(second,thief)
    assert.equal(send(thief,"list").records.length,2)
    // An upgraded account shares settings the same way as a new one.
    assert.equal(send(thief,"state").settings,undefined)
    send(thief,"settings",{version:0,value})
    assert.equal(send(first,"state").settings.version,1)
    assert.deepEqual(send(first,"state").credentials,{Gemini:value})
  }
})

test("per-source pagination and reservations across three concurrent writers",t=>{
  const {send,enroll}=registry(t,250*812+2000)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  enroll(mac,thief)
  for(let i=0;i<250;i++) send(phone,"put",{name:token(i),value,version:id})
  const reserve={name,value:800}
  send(mac,"reserve",reserve)
  send(phone,"reserve",reserve)
  send(thief,"reserve",reserve,507)
  send(thief,"put",{name,value,version:id},507)
  send(mac,"put",{name,value,version:id})
  const {records,cursor}=send(thief,"list")
  assert.equal(records.length,250)
  assert.ok(cursor)
  assert.equal(send(thief,"list",{cursor}).records.length,1)
  send(thief,"get",{name,source:"../"},400)
})

// Make the next call to a method behave differently, then put it back.
function once(object, method, change) {
  const original = object[method]
  object[method] = (...args) => {
    object[method] = original
    return change((...args)=>original.apply(object,args),...args)
  }
}
const unavailable = async () => { throw Error("R2 is unavailable") }
const charge = 300+512 // One of these blocks and its overhead.
const sound = Buffer.from(Array.from({length:300},(_,i)=>i%256)).toString("base64")
const removal = (gone, ...peers) => ({name:gone,previousCredentials:{},credentials:{},
  wraps:Object.fromEntries(peers.map(peer=>[peer,grant(peer,rotated)]))})

test("audio blocks are stored in R2 as raw bytes and come back unchanged", async t=>{
  const {send,call,enroll,storage,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  assert.deepEqual(await call(mac,"chunk",{name,value:sound}),{})
  await call(mac,"put",{name,value,version:name})
  await settle(3_600_000)
  assert.deepEqual(await call(phone,"audio",{name,source:mac}),{value:sound,epoch:0})
  await call(phone,"audio",{name,source:phone},404)
  await call(thief,"audio",{name,source:mac},403)
  assert.equal(send(mac,"state").used,2*charge)
  const [[key,bytes],...others]=bucket.objects
  assert.deepEqual(others,[])
  assert.deepEqual(bytes,Buffer.from(sound,"base64"))
  for(const known of [id,mac,name]) assert.ok(!key.includes(known))
  assert.ok(!JSON.stringify(storage.sql.exec("SELECT * FROM vault")).includes(sound))
})

test("blocks already in SQLite stay readable and are not sent again", async t=>{
  const {send,call,enroll,storage,bucket}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  // As the service wrote them before R2, under each protocol.
  for(const [source,rev] of [[mac,":0"],["ios",""]]) {
    storage.sql.exec("INSERT INTO vault VALUES (?,?,?)",source+":wav:"+name,extra,rev)
    assert.deepEqual(await call(phone,"audio",{name,source}),{value:extra,epoch:0})
  }
  await call(mac,"chunk",{name,value})
  assert.deepEqual(await call(phone,"audio",{name,source:mac}),{value:extra,epoch:0})
  assert.equal(send(mac,"state").used,0)
  assert.equal(bucket.objects.size,0)
})

test("an upload that fails at any step can be sent again and is counted once", async t=>{
  const lost = () => { throw Error("stopped") }
  const failures = {
    "before the first transaction ends":({storage})=>once(storage,"transactionSync",(run,step)=>run(()=>{step(); lost()})),
    "R2 refuses the block":({bucket})=>once(bucket,"put",unavailable),
    "R2 stores the block without saying so":({bucket})=>once(bucket,"put",async(put,...args)=>{await put(...args); lost()}),
    "before the second transaction ends":({storage,bucket})=>once(bucket,"put",async(put,...args)=>{
      await put(...args)
      once(storage,"transactionSync",(run,step)=>run(()=>{step(); lost()}))
    }),
  }
  for(const [step,fail] of Object.entries(failures)) {
    const account=registry(t), {send,call,bucket,storage,settle}=account
    send(id,"create",grant(mac))
    fail(account)
    await call(mac,"chunk",{name,value:extra},503).catch(error=>assert.equal(error.message,"stopped",step))
    await call(mac,"audio",{name,source:mac},404)
    assert.equal(send(mac,"state").used,0,step)
    for(let i=0;i<2;i++) await call(mac,"chunk",{name,value:extra})
    await settle(3_600_000)
    assert.equal((await call(mac,"audio",{name,source:mac})).value,extra,step)
    assert.equal(send(mac,"state").used,charge,step)
    assert.equal(bucket.objects.size,1,step)
    assert.deepEqual(storage.sql.exec("SELECT * FROM purge WHERE due IS NOT NULL"),[],step)
    once(bucket,"get",unavailable)
    await call(mac,"audio",{name,source:mac},503)
  }
})

test("a device removed during its upload stores nothing", async t=>{
  const {send,call,enroll,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  enroll(mac,thief)
  once(bucket,"put",async(put,...args)=>{
    await put(...args)
    send(phone,"revoke",removal(mac,phone,thief))
  })
  // The other device is still a member, but encrypted for the old set of devices.
  await Promise.all([call(mac,"chunk",{name,value},403),call(thief,"chunk",{name,value},409)])
  for(const source of [mac,thief]) await call(phone,"audio",{name,source},404)
  assert.equal(send(phone,"state").used,0)
  await settle()
  assert.equal(bucket.objects.size,0)
  await call(thief,"chunk",{name,value:extra,epoch:1})
  assert.deepEqual(await call(phone,"audio",{name,source:thief}),{value:extra,epoch:1})
})

test("deleting the account during an upload leaves nothing behind", async t=>{
  const {send,call,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  await call(mac,"chunk",{name:phone,value})
  once(bucket,"put",async(put,...args)=>{
    await call(mac,"destroy")
    await settle()
    assert.equal(bucket.objects.size,0)
    await put(...args)
  })
  await call(mac,"chunk",{name,value},403)
  await settle()
  assert.equal(bucket.objects.size,0)
})

test("an upload from a deleted account never reaches the one created after it", async t=>{
  const {send,call,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  await call(mac,"chunk",{name:phone,value})
  const [old]=bucket.objects.keys()
  once(bucket,"put",async(put,...args)=>{
    await put(...args)
    await call(mac,"destroy")
    send(id,"create",grant(mac))
    await call(mac,"chunk",{name:phone,value:extra})
  })
  await call(mac,"chunk",{name,value},409)
  await settle(3_600_000)
  const [key,...others]=bucket.objects.keys()
  assert.deepEqual(others,[])
  assert.notEqual(key.split("/")[0],old.split("/")[0])
  assert.equal((await call(mac,"audio",{name:phone,source:mac})).value,extra)
  await call(mac,"audio",{name,source:mac},404)
  assert.equal(send(mac,"state").used,charge)
})

test("a write that lands after everything else was deleted is deleted too", async t=>{
  const {send,call,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  let land
  once(bucket,"put",async(put,...args)=>{
    land=()=>put(...args)
    throw Error("timed out")
  })
  await call(mac,"chunk",{name,value},503)
  await call(mac,"destroy")
  await settle(1000)
  await land()
  assert.equal(bucket.objects.size,1)
  await settle(3_600_000)
  assert.equal(bucket.objects.size,0)
})

test("an alarm leaves an upload that is still under way alone", async t=>{
  const {send,call,bucket,ring}=registry(t)
  send(id,"create",grant(mac))
  once(bucket,"put",async(put,...args)=>{
    await put(...args)
    await ring()
  })
  await call(mac,"chunk",{name,value})
  assert.equal((await call(mac,"audio",{name,source:mac})).value,value)
})

test("an upload that outlives its hour is refused, because its block may be gone", async t=>{
  const {send,call,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  // The write ends just after the alarm deleted what was there, which was nothing.
  let finish, late
  once(bucket,"put",(put,...args)=>new Promise(resolve=>finish=()=>resolve(put(...args))))
  const upload=call(mac,"chunk",{name,value},409)
  once(bucket,"delete",async(remove,...args)=>{
    await remove(...args)
    finish()
    await upload
    late=bucket.objects.size
  })
  await settle(3_600_001)
  assert.equal(late,1)
  assert.equal(bucket.objects.size,0)
  await call(mac,"chunk",{name,value})
  await call(mac,"audio",{name,source:mac})
})

test("deleting an account carries on after an interruption until R2 is empty", async t=>{
  const {send,call,storage,bucket,ring,rings,settle}=registry(t)
  send(id,"create",grant(mac))
  for(let i=0;i<5;i++) await call(mac,"chunk",{name:token(i),value})
  const {list}=bucket
  bucket.list=options=>list({...options,limit:2})
  await call(mac,"destroy")
  await call(mac,"audio",{name:token(0),source:mac},403)
  assert.equal(rings(),0)
  for(const step of ["list","delete"]) {
    once(bucket,step,unavailable)
    await assert.rejects(ring())
    assert.equal(rings(),60_000)
    assert.equal(bucket.objects.size,5)
  }
  await settle(60_000)
  assert.equal(bucket.objects.size,0)
  assert.deepEqual(storage.sql.exec("SELECT * FROM purge"),[])
})

test("an account deleted by a Worker from before R2 is still emptied, even if it was created again", async t=>{
  for(const again of [false,true]) {
    const {send,call,storage,bucket,settle}=registry(t)
    send(id,"create",grant(mac))
    const created=storage.sql.exec("SELECT * FROM vault")
    await call(mac,"chunk",{name,value})
    assert.equal(bucket.objects.size,1)
    // That Worker knows only this table.
    storage.sql.exec("DELETE FROM vault")
    if(again) for(const {key,val,rev} of created) storage.sql.exec("INSERT INTO vault VALUES (?,?,?)",key,val,rev)
    await call(mac,"state",{},again ? 200 : 503)
    await settle()
    assert.equal(bucket.objects.size,0)
    if(!again) continue
    await call(mac,"chunk",{name,value:extra})
    await settle(3_600_000)
    assert.equal((await call(mac,"audio",{name,source:mac})).value,extra)
  }
})

test("the same block sent twice at once is stored and counted once", async t=>{
  const {send,call,enroll,bucket,settle}=registry(t)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  await Promise.all([[mac,value],[mac,value],[phone,extra]].map(([peer,value])=>call(peer,"chunk",{name,value})))
  assert.equal(bucket.objects.size,3)
  await settle()
  assert.equal(bucket.objects.size,2)
  assert.equal(send(mac,"state").used,2*charge)
  assert.equal((await call(phone,"audio",{name,source:mac})).value,value)
  assert.equal((await call(mac,"audio",{name,source:phone})).value,extra)
})

test("refused copies are deleted together, and again if that fails", async t=>{
  const {send,call,storage,bucket,ring,settle}=registry(t)
  send(id,"create",grant(mac))
  const calls={list:0,delete:0}
  for(const method of Object.keys(calls)) {
    const original=bucket[method]
    bucket[method]=(...args)=>{calls[method]++; return original(...args)}
  }
  await Promise.all(Array.from({length:1500},()=>call(mac,"chunk",{name,value})))
  assert.equal(bucket.objects.size,1500)
  once(bucket,"delete",unavailable)
  await assert.rejects(ring())
  assert.equal(bucket.objects.size,1500)
  await settle(60_000)
  assert.equal(bucket.objects.size,1)
  assert.equal((await call(mac,"audio",{name,source:mac})).value,value)
  assert.deepEqual(storage.sql.exec("SELECT * FROM purge WHERE due IS NOT NULL"),[])
  // R2 deletes at most 1,000 at a time. Listing costs money, deleting doesn't.
  assert.deepEqual(calls,{list:0,delete:2})
})

test("refused copies don't hold up the deletion of an account", async t=>{
  const {send,call,bucket,ring}=registry(t)
  send(id,"create",grant(mac))
  await call(mac,"chunk",{name,value})
  await call(mac,"destroy")
  send(id,"create",grant(mac))
  // Another copy is refused before each alarm.
  for(let i=0;i<2;i++) {
    await Promise.all([1,2].map(()=>call(mac,"chunk",{name:token(i),value})))
    await ring()
  }
  assert.equal(bucket.objects.size,2)
})

test("several devices writing at once stay within the limit", async t=>{
  const {send,call,enroll,bucket,settle}=registry(t,2000)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  enroll(mac,thief)
  await Promise.all([call(mac,"chunk",{name,value}),call(phone,"chunk",{name,value}),call(thief,"chunk",{name,value},507)])
  assert.equal(send(mac,"state").used,2*charge)
  await settle()
  assert.equal(bucket.objects.size,2)
})

test("a reservation holds while another device's block is on its way to R2", async t=>{
  const {send,call,enroll,bucket,settle}=registry(t,2000)
  send(id,"create",grant(mac))
  enroll(mac,phone)
  send(mac,"reserve",{name,value:charge})
  once(bucket,"put",(put,...args)=>{
    send(phone,"reserve",{name,value:2000-charge+1},507)
    return put(...args)
  })
  await call(mac,"chunk",{name,value})
  once(bucket,"put",(put,...args)=>{
    send(phone,"reserve",{name,value:2000-charge})
    return put(...args)
  })
  await call(mac,"chunk",{name:thief,value},507)
  await settle()
  assert.equal(bucket.objects.size,1)
})

test("the account limit is a whole number of GB, or 1 GB when it is missing or invalid", async t=>{
  for(const gb of [100,"100"]) assert.equal(accountLimit(gb),100_000_000_000)
  for(const gb of [undefined,null,"",0,"0",-1,1.5,"1e3","100 GB","0x10",NaN,Infinity,true]) assert.equal(accountLimit(gb),1_000_000_000,String(gb))
  const {send}=registry(t,accountLimit(100))
  send(id,"create",grant(mac))
  assert.equal(send(mac,"state").limit,100_000_000_000)
  send(mac,"reserve",{name,value:100_000_000_001},507)
  send(mac,"reserve",{name,value:100_000_000_000})
})

test("an account can send only so many blocks a month, even if it is deleted and created again", async t=>{
  const {send,call,storage,bucket,settle}=registry(t)
  const count=() => storage.sql.exec("SELECT n FROM uploads").map(({n})=>n)
  send(id,"create",grant(mac))
  // Each copy is a write to R2, including one that is then refused.
  await Promise.all([1,2,3].map(()=>call(mac,"chunk",{name,value})))
  await call(mac,"chunk",{name,value})
  assert.deepEqual(count(),[3])
  await settle()
  storage.sql.exec("UPDATE uploads SET n = ?",uploadLimit-1)
  await call(mac,"chunk",{name:phone,value})
  await call(mac,"chunk",{name:thief,value},507)
  assert.deepEqual(count(),[uploadLimit])
  assert.equal(bucket.objects.size,2)
  // Transcripts are still accepted, and stored audio still plays.
  await call(mac,"put",{name,value,version:name})
  assert.equal((await call(mac,"audio",{name,source:mac})).value,value)
  await call(mac,"destroy")
  send(id,"create",grant(mac))
  await call(mac,"chunk",{name,value},507)
})

test("the count of blocks sent starts again each month", async t=>{
  const {send,call,storage,settle}=registry(t)
  send(id,"create",grant(mac))
  await call(mac,"chunk",{name,value})
  storage.sql.exec("UPDATE uploads SET n = ?",uploadLimit)
  await call(mac,"chunk",{name:phone,value},507)
  await settle(31*86_400_000)
  await call(mac,"chunk",{name:phone,value})
})

test("the first protocol still stores in SQLite, up to 1 GB, with the same answers", async t=>{
  const {call,bucket}=registry(t,accountLimit(100))
  const v1={protocol:1,tokenHash:phone}
  await call(id,"create",{protocol:1,tokenHash:mac})
  await call(mac,"pair",{protocol:1,tokenHash:challenge})
  await call(challenge,"join",v1)
  await call(mac,"approve",{...v1,value})
  assert.deepEqual(await call(mac,"chunk",{...v1,name,value:extra}),{})
  assert.deepEqual(await call(phone,"audio",{...v1,name}),{value:extra})
  assert.deepEqual(await call(mac,"state",v1),
    {used:charge,peer:phone,paired:true,pending:false,waiting:undefined,envelope:undefined,credentials:{}})
  await call(mac,"reserve",{...v1,name,value:limit-charge+1},507)
  await call(mac,"reserve",{...v1,name,value:limit-charge})
  assert.equal(bucket.objects.size,0)
  // The block stays where it is, and readable, once the account is upgraded.
  await call(mac,"migrate",grant(mac))
  assert.deepEqual(await call(mac,"audio",{name,source:"mac"}),{value:extra,epoch:0})
})

test("listing notes does not read a row for every audio block", t=>{
  const {send,storage}=registry(t)
  send(id,"create",grant(mac))
  const queries=[], {exec}=storage.sql
  storage.sql.exec=(...args)=>{
    if(args[0].includes(":note:*") && args[0].startsWith("SELECT")) queries.push(args)
    return exec(...args)
  }
  send(mac,"list")
  for(const [query,...args] of queries) {
    const [{detail}]=exec("EXPLAIN QUERY PLAN "+query,...args)
    assert.match(detail,/USING COVERING INDEX notes/)
  }
  assert.equal(queries.length,1)
})

test("no request reads every name that is waiting to be deleted", async t=>{
  const {send,call,storage,ring}=registry(t)
  const queries=new Map(), {exec}=storage.sql
  storage.sql.exec=(query,...args)=>{
    if(/ purge\b/.test(query) && !query.startsWith("CREATE")) queries.set(query,args)
    return exec(query,...args)
  }
  send(id,"create",grant(mac))
  await Promise.all([1,2].map(()=>call(mac,"chunk",{name,value})))
  await ring()
  await call(mac,"destroy")
  for(let i=0;i<2;i++) await ring()
  assert.ok(queries.size>5)
  for(const [query,args] of queries) {
    const plan=exec("EXPLAIN QUERY PLAN "+query,...args).map(({detail})=>detail)
    assert.ok(!plan.some(step=>step.startsWith("SCAN")),query+": "+plan)
  }
})

test("a refused device forgets its keys, so only a removed device, a deleted account or a stranger is refused", async () => {
  const {dispatch}=await import("./gateway.mjs"), {exists,hash}=await import("./api.mjs"), {apply}=await import("./recordings.mjs")
  const {memoryBucket,memoryStorage}=await import("./local.mjs")
  const invited=token(1), account=await hash(invited), member=token(2), added=token(3), stranger=token(4)
  let approved=true, vault={storage:memoryStorage(()=>{}),bucket:memoryBucket(),cap:limit}
  async function post(bearer,op,body={}) {
    const data=JSON.stringify({id:account,op,epoch:0,...body})
    const headers={authorization:"Bearer "+bearer,"content-length":String(data.length)}
    const request=new Request("https://sync.example/v2",{method:"POST",headers,body:data})
    return (await dispatch(request,()=>approved,(auth,message)=>apply(vault,auth,message),
      ()=>exists(vault.storage.sql))).status
  }
  // An app that starts an account ignores one refusal, in case an earlier
  // answer was lost, and asks for the state. A second refusal has to follow,
  // or it keeps an account that was never made.
  approved=false
  assert.equal(await post(invited,"create",grant(await hash(member))),403,"no invitation")
  assert.equal(await post(member,"state"),403,"so there is no account")
  assert.deepEqual(vault.storage.sql.exec("SELECT name FROM sqlite_master"),[],"and nothing was stored")
  approved=true
  assert.equal(await post(invited,"create",grant(await hash(member))),200)
  assert.equal(await post(member,"state"),200)

  for (approved of [false,null]) {
    assert.equal(await post(member,"state"),503,approved===null ? "there is no list" : "the account fell off the list")
    assert.equal(await post(member,"list"),503)
  }
  approved=true

  const kept=vault
  vault={...vault,storage:memoryStorage(()=>{})}
  assert.equal(await post(member,"state"),503,"the account's data is missing")
  vault=kept
  assert.equal(await post(member,"state"),200,"and nothing was lost")

  assert.equal(await post(stranger,"state"),403,"never a member")
  assert.equal(await post(member,"destroy"),200)
  for (approved of [false,true]) assert.equal(await post(member,"state"),403,"the account was deleted")
  assert.equal(await post(invited,"create",grant(await hash(added))),200,"and can be created again")
  assert.equal(await post(added,"state"),200)
  assert.equal(await post(member,"state"),403,"which doesn't bring old devices back")
})

test("each audio block keeps the size it was charged, so that deleting it can free the space", async t=>{
  const {send,call,storage}=registry(t)
  const value=Buffer.alloc(1000,7).toString("base64")
  send(id,"create",grant(mac))
  const before=(await call(mac,"state",{})).used
  await call(mac,"chunk",{name,value})
  const [{val}]=storage.sql.exec("SELECT val FROM vault WHERE key GLOB '*:wav:*'")
  assert.equal((await call(mac,"state",{})).used-before,Number(val.split(":")[2])+512)
  assert.equal((await call(mac,"audio",{name,source:mac})).value,value)
})

test("deleting a note frees its space and its audio, and only for the device that sent it", async t=>{
  const {send,call,storage,bucket,settle}=registry(t)
  const [first,second,note,other]=["a1","b2","c3","d4"].map(x=>x.repeat(32))
  const audio=n=>Buffer.alloc(1000,n).toString("base64")
  send(id,"create",grant(mac))
  send(mac,"pair",{tokenHash:challenge})
  send(challenge,"join",grant(phone))
  send(mac,"approve",grant(phone))
  const used=async ()=>(await call(mac,"state",{})).used
  await call(mac,"chunk",{name:second,value:audio(2)})
  await call(mac,"put",{name:other,version:second,value})
  const before=await used()
  await call(mac,"chunk",{name:first,value:audio(1)})
  await call(mac,"put",{name:note,version:first,value})
  // Replacing a note changes what it was charged.
  await call(mac,"put",{name:note,version:second,value:value+value})
  const [{val}]=storage.sql.exec("SELECT val FROM vault WHERE key = ?",`${mac}:wav:${first}`)
  await call(phone,"remove",{name:note,audio:[first,second]})
  assert.equal((await call(phone,"list",{})).records.length,2,"another device changes nothing")
  await call(mac,"remove",{name:note,audio:"all"},400)
  await call(mac,"remove",{name:note,audio:[first,"x"]},400)
  await call(mac,"remove",{name:note,audio:[first],epoch:7},409)
  for (let i=0;i<2;i++) {
    await call(mac,"remove",{name:note,audio:[first,first]})
    assert.equal(await used(),before,"repeating it changes nothing")
  }
  assert.deepEqual((await call(phone,"list",{})).records.map(r=>r.name),[other])
  await call(phone,"audio",{name:first,source:mac},404)
  assert.equal((await call(phone,"audio",{name:second,source:mac})).value,audio(2))
  const due=Array.from(storage.sql.exec("SELECT prefix FROM purge WHERE due IS NOT NULL")).map(r=>r.prefix)
  assert.deepEqual(due,[val.split(":")[1]],"only its own object is deleted from R2")
  await settle()
  const {objects}=await bucket.list({prefix:""})
  assert.equal(objects.length,1)
  assert.notEqual(objects[0].key,due[0])
})

test("HTTP boundary isolates protocols, account namespaces, and invitation allowlists", async t=>{
  const {localServer}=await import("./local.mjs")
  const {hash}=await import("./api.mjs")
  const account=await hash(id), other=await hash(phone)
  const server=localServer([account,other])
  await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve))
  t.after(()=>server.close())
  async function post(bearer,body,expected,path="/v2") {
    const response=await fetch("http://127.0.0.1:"+server.address().port+path,{
      method:"POST", headers:{authorization:"Bearer "+bearer},body:JSON.stringify({id:account,...body})
    })
    assert.equal(response.status,expected)
    assert.equal(response.headers.get("cache-control"),"no-store")
    return response.json()
  }
  await post(thief,{op:"create",id:await hash(thief),...grant(name)},403)
  await post(id,{op:"create",...grant(await hash(mac))},200)
  await post(mac,{op:"state",protocol:2},403,"/v1")
  await post(mac,{op:"state",id:other},503)
  await post(mac,{op:"state"},200)
  const source=await hash(mac), chunk={op:"chunk",name,value:extra,epoch:0}
  await post(thief,{...chunk,id:await hash(thief)},403)
  await post(mac,{op:"state",id:"synthetic"},400)
  assert.deepEqual(await post(mac,chunk,200),{})
  assert.deepEqual(await post(mac,{op:"audio",name,source},200),{value:extra,epoch:0})
  assert.deepEqual(await post(mac,{op:"remove",name,audio:[name],epoch:0},200),{})
  await post(mac,{op:"audio",name,source},404)
})
