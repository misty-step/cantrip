import {test} from "node:test"
import assert from "node:assert/strict"
import {DatabaseSync} from "node:sqlite"
import {handle} from "./api.mjs"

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
  const db = new DatabaseSync(":memory:")
  t.after(() => db.close())
  const sql = {exec:(q,...args)=>db.prepare(q).all(...args)}
  let time = 0, serial = 0
  function send(auth, op, options={}, status=200) {
    const [code, data] = handle(sql, auth, {protocol:2,id,op,epoch:0,...options}, time, cap)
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
  return {send, wait, expire:()=>time+=300000, enroll:(from,to,epoch=0)=>{
    wait(from,to,epoch)
    send(from,"approve",{...grant(to,extra),epoch})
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

test("equal administrators rotate grants atomically, deny stale writes and preserve history", t=>{
  const {send,wait,enroll}=registry(t)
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
    send(a,"chunk",{name,value})
    send(a,"put",{name,value:extra,version:name})
    assert.equal(send(b,"get",{name,source:a}).value,extra)
    assert.equal(send(b,"audio",{name,source:a}).value,value)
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
  }
  await post(thief,{op:"create",id:await hash(thief),...grant(name)},403)
  await post(id,{op:"create",...grant(await hash(mac))},200)
  await post(mac,{op:"state",protocol:2},403,"/v1")
  await post(mac,{op:"state",id:other},403)
  await post(mac,{op:"state"},200)
})
