import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {runInNewContext} from 'node:vm';

// Run the real confirmation logic with a stubbed IPC transport. No download is possible.
const code=await readFile(new URL('../assets/ui/ext-ai_quota.js',import.meta.url),'utf8');
const base={ok:true,bytes:325098784,previous:0,available:1024**3,version:'1.6.1',sha512:'f'.repeat(128)};
async function check(reply,confirm,early=false){
  let choose,answer;
  const events=[],button={},detail={};
  const dialog={open:true,querySelector:s=>s==='[data-ext-confirm]'?button:detail};
  const ctx={URL,esc:String,
    X:{extension:async(k,op,data)=>{
      events.push(op);
      if(op==='agyPlan')return new Promise(resolve=>answer=resolve);
      assert.equal(op,'endPreview');
    }},
    ExtUI:{definitions:{},modal:()=>dialog,wait:()=>new Promise(resolve=>choose=resolve)}
  };
  runInNewContext(code.replace('  function preview(d,p){','  globalThis.check=confirmTool;\n  function preview(d,p){'),ctx);
  const promise=ctx.check();
  assert.equal(button.disabled,true);
  if(early){dialog.open=false;choose(false);assert.equal(await promise,null)}
  answer(reply);
  await new Promise(resolve=>setImmediate(resolve));
  if(early){assert.ok(button.disabled);return}
  const blocked=!reply.ok||!(reply.bytes>0)||reply.available<reply.bytes;
  assert.equal(button.disabled,blocked);
  if(reply.ok&&reply.bytes){
    assert.match(detail.innerHTML,/下载量/);assert.match(detail.innerHTML,/保存后文件占用/);
    if(reply.previous)assert.match(detail.innerHTML,/更新后净变化/);
    if(!blocked)assert.match(button.textContent,/310\.04 MiB/);
  }
  choose(confirm);
  const result=await promise;
  assert.equal(result,confirm&&!blocked?reply:null);
  assert.ok(!events.includes('agyPrepare'));
}
await check(base,true);
await check(base,false);
await check({...base,previous:201000000},true);
await check({...base,previous:390000000},true);
await check({...base,available:1024},true);
await check({ok:false,error:'offline'},true);
await check({...base,bytes:0},true);
await check(base,false,true);
console.log('8 download confirmation cases passed');
