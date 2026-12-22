// Exercise the real synchronous SQLite protocol against a small independent
// membership model. Pass a tpbt1_ token as argv[2] to replay one history.
import assert from "node:assert/strict"
import {mkdtempSync, rmSync} from "node:fs"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {DatabaseSync} from "node:sqlite"
import {gen, property} from "@anomaly/tear/pbt"
import {handle} from "./api.mjs"

const model = "account-peer-registry"
const id = n => n.toString(16).padStart(64,"0")
const box = n => Buffer.alloc(96,n).toString("base64")
const grant = (peer, epoch) => ({tokenHash:peer,publicKey:peer,proof:id(epoch),envelope:box(epoch)})
const histories = gen.array(gen.constantFrom("invite","expire","cancel","approve","remove","leave","share","clear","write","settings"),
  {minLength:1,maxLength:20})

function simulate(history) {
  const db = new DatabaseSync(":memory:")
  const sql = {exec:(q,...args)=>db.prepare(q).all(...args)}
  let now=0, epoch=0, counter=2, credentials={}, settings
  const peers = [id(1)], revoked = [], pending = new Map()
  function send(auth,op,body={},expected=200) {
    const [status,data]=handle(sql,auth,{protocol:2,id:id(0),op,epoch,...body},now)
    assert.equal(status,expected,op)
    return data
  }
  try {
    send(id(0),"create",grant(peers[0],epoch))
    for (const [i,event] of history.entries()) {
      const me = peers[i % peers.length]
      if (event === "expire") {
        now+=300001
        pending.clear()
      } else if (event === "cancel") {
        send(me,"cancel")
        pending.delete(me)
      } else if (event === "invite" || (event === "approve" && !pending.has(me))) {
        const challenge=id(counter++), peer=id(counter++)
        send(me,"pair",{tokenHash:challenge})
        send(challenge,"join",grant(peer,epoch))
        send(challenge,"join",grant(id(counter++),epoch),403)
        pending.set(me,peer)
      } else if (event === "approve") {
        const peer=pending.get(me)
        send(me,"approve",grant(peer,epoch))
        peers.push(peer)
        pending.delete(me)
      } else if (event === "remove" || event === "leave") {
        const name = peers[(i+Number(event==="remove")) % peers.length]
        const remaining = peers.filter(p=>p!==name)
        const wraps = Object.fromEntries(remaining.map(p=>[p,grant(p,epoch+1)]))
        const next = credentials[id(1000)] ? {[id(1000)]:box(128+i)} : {}
        send(me,"revoke",{name,wraps,previousCredentials:credentials,credentials:next},remaining.length?200:409)
        if (remaining.length) {
          peers.splice(peers.indexOf(name),1)
          revoked.push(name)
          credentials=next
          epoch++
          pending.clear()
        }
      } else if (event === "share" || event === "clear") {
        credentials=event==="share"?{[id(1000)]:box(64+i)}:{}
        send(me,"share",{name:id(1000),value:credentials[id(1000)]})
      } else if (event === "settings") {
        const version = settings?.version ?? 0, next = {value:box(192+i%32), epoch, version:version+1}
        send(me,"settings",{version,value:next.value})
        settings = next
        // A peer that read the previous version must merge, never overwrite.
        send(peers[(i+1) % peers.length],"settings",{version,value:box(1)},409)
        if(epoch) send(me,"settings",{version:next.version,value:box(1),epoch:epoch-1},409)
      } else {
        const note={name:id(i),version:id(i),value:box(epoch)}
        send(me,"put",note)
        if(epoch) send(me,"put",{...note,epoch:epoch-1},409)
      }
      for(const peer of peers) {
        const state=send(peer,"state")
        assert.equal(state.epoch,epoch)
        assert.deepEqual(state.credentials,credentials)
        assert.deepEqual(state.settings,settings)
        assert.equal(state.envelope,box(epoch))
        assert.deepEqual(state.devices.map(d=>d.id),[...peers].sort())
        assert.equal(state.waiting?.id,pending.get(peer))
      }
      for(const peer of pending.values()) send(peer,"state",{},202)
      for(const peer of revoked) {
        send(peer,"state",{},403)
        send(peer,"settings",{version:settings?.version ?? 0,value:box(1)},403)
      }
    }
  } finally {db.close()}
}

const replay=process.argv[2]
const failureDir=mkdtempSync(join(tmpdir(),"cantrip-tear-"))
let trials=0, report
try {
  report=await property(histories, history=>{
    trials++
    simulate(history)
  }).run({name:model,seed:20261220,maxRuns:100,failureDir,...(replay && {replay})})
} catch (error) {
  if (!error.propertyReport) throw error
  report=error.propertyReport
} finally {rmSync(failureDir,{recursive:true,force:true})}
const status=report.status==="passed"?"PASS":"FAIL"
const token=report.failure?.token ?? replay
console.log(JSON.stringify({
  kind:"tear",status,trials,replay_tokens:token?[token]:[],
  planted_bug_verification:process.env.TEAR_NOTE,
  models:[{name:model,status,trials,seed:report.seed.toString(),generated_trials:report.runs,
    invariants:["Only active peers can fetch state","Approvals are bound, expiring and single use",
      "Rotation replaces every survivor grant and invalidates outstanding invitations and stale writes",
      "Any active peer can replace the shared settings it last read; stale and revoked writers cannot"],
    ...(report.failure && {failure:report.failure})}]
},null,2))
if(status==="FAIL") process.exitCode=1
