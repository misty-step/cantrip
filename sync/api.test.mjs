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
