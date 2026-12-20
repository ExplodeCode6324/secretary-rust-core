# P05 · 离线测量脚本 / Offline probe

在独立的冻结 Core 根目录将下列脚本保存为 `perf.mts`，按 [P05](../performance.zh-CN.md) 的锁文件与命令执行。计时受机器负载影响。[原始数值](times.jsonl)仅含本次合成测量。

Save the script below as `perf.mts` at the root of an isolated frozen Core checkout. Use the lockfile and commands in [P05](../performance.en.md). Host load affects timings. [Raw values](times.jsonl) contain only this synthetic run.

```typescript
import fs from 'node:fs'
import assert from 'node:assert/strict'
import {performance} from 'node:perf_hooks'
import {Store,id,base} from './src/pi_secretary/src/store.ts'
import {buildContext} from './src/pi_secretary/src/context.ts'
process.umask(0o077)
const dir=fs.mkdtempSync('isolated-')
const now=()=>performance.now()
for (const cap of [16,256]) {
 const d=dir+'/'+cap, loop=id(), scope={session_id:id(),task_id:null,execution_id:null}
 const hist=[], known=new Set(), j=d+'/journal.jsonl'
 let s=await Store.open(d),bytes=0
 const cs={schema_version:1,record_type:'Consciousness',...base(),session_id:scope.session_id,items:[],pending_raw_refs:[],covered_event_ids:[],last_job_id:null}
 const session={schema_version:1,record_type:'Session',...base(scope.session_id),state:'IDLE',owner_epoch:s.epoch,active_loop_id:null,claimed_input_ids:[],last_context_id:null,consciousness_id:cs.id,last_journal_seq:s.sequence,recovery_error:null}
 s.commit([cs,session])
 bytes=fs.statSync(j).size
 fs.readdirSync(d+'/objects').forEach(k=>known.add(k))
 function turn(i) {
 const m={role:'user',content:(''+i).padStart(1024,'x'),timestamp:1700000000000+i}
 hist.push(m)
 const msgs=hist.slice(-cap)
 let a=now()
 const {context,event}=buildContext(s,msgs,scope,'MAIN','test',loop,300000)
 let b=now()
 s.commit([context],[event])
 let c=now()
 const read=s.read(context.raw_context)
 let e=now()
 assert.deepEqual(read,msgs)
 assert.equal(context.capture_kind,'CHECKPOINT')
 const sz=fs.statSync(j).size, delta=sz-bytes
 bytes=sz
 let cas=0, orig=0
 for(const ref of [context.messages.at(-1).content,context.raw_context,context.tools_schema,event.payload]){
 if(!known.has(ref.sha256)){
   cas+=ref.bytes
   if(ref===context.messages.at(-1).content)orig+=ref.bytes
   known.add(ref.sha256)
 }}
 console.log(JSON.stringify({cap,turn:i,build:b-a,commit:c-b,read:e-c,orig,checkpoint:cas-orig,journal:delta}))
 }
 for(let i=1;i<=256;i++){
  turn(i)
  if([16,64,256].includes(i)){
    await s.close()
    const files=fs.readdirSync(d+'/objects')
    assert.equal(files.length,known.size)
    const disk=files.reduce((v,f)=>v+fs.statSync(d+'/objects/'+f).size,0)
    for(let r=1;r<=5;r++){
       const t=now()
       s=await Store.open(d)
       const dt=now()-t
       assert.equal(s.all('Context').length,i)
       console.log(JSON.stringify({cap,i,r,disk,bytes,open:dt,RSS:process.memoryUsage().rss}))
       if(r<5)await s.close()
    }
  }
 }
 await s.close()
}
```
