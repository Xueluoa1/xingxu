// Run by itself with no other independent test sessions using the runtime lease.
import assert from 'node:assert/strict';
import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {randomUUID} from 'node:crypto';
import {mkdtemp,copyFile} from 'node:fs/promises';
import {existsSync} from 'node:fs';
import {once} from 'node:events';
import os from 'node:os';
import net from 'node:net';
import path from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';

const binary=path.resolve(process.argv[2]||'dist/星叙.exe');
const key='xingxu-isolation-'+randomUUID();
async function session(label,shared,run){
  const profile=await mkdtemp(path.join(os.tmpdir(),'XingXu-private-'+label+'-'));
  await copyFile(new URL('../assets/defaults.json',import.meta.url),path.join(profile,'config.json'));
  const server=net.createServer().listen(0,'127.0.0.1');
  await once(server,'listening');
  const port=server.address().port;
  await new Promise(ok=>server.close(ok));
  const env={...process.env,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port};
  const child=spawn(binary,['--profile',profile],{env,windowsHide:true,stdio:'ignore'});
  const exit=once(child,'exit');
  let ws;
  try{
    let url;
    for(let i=0;i<100&&!url&&child.exitCode===null;i++){
      await sleep(200);
      try{
        const list=await (await fetch('http://127.0.0.1:'+port+'/json/list',{signal:AbortSignal.timeout(1500)})).json();
        url=list.find(x=>new URL(x.url).searchParams.get('role')==='cc')?.webSocketDebuggerUrl;
      }catch{}
    }
    assert.ok(url,label+' missing control');
    assert.equal(existsSync(path.join(profile,'WebView2')),!shared,label+' runtime selection');
    ws=new WebSocket(url);
    await once(ws,'open',{signal:AbortSignal.timeout(5000)});
    let serial=0;
    await run(async expression=>{
      const id=++serial;
      ws.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,returnByValue:true}}));
      const signal=AbortSignal.timeout(5000);
      for(;;){
        const [message]=await once(ws,'message',{signal});
        const reply=JSON.parse(message.data);
        if(reply.id!==id)continue;
        assert.ok(!reply.error&&!reply.result.exceptionDetails);
        return reply.result.result.value;
      }
    });
  }finally{
    ws?.close();
    if(child.exitCode===null)await promisify(execFile)(binary,['--quit','--profile',profile],{windowsHide:true,timeout:18000});
    assert.equal((await exit)[0],0);
  }
}
const read='localStorage.getItem("'+key+'")';
await session('first',true,async evaluate=>{
  assert.equal(await evaluate('localStorage.setItem("'+key+'","first");'+read),'first');
  await session('parallel',false,async other=>assert.equal(await other(read),null));
  assert.equal(await evaluate(read),'first');
});
await session('next',true,async evaluate=>assert.equal(await evaluate(read),null));
console.log('PASS: exclusive parallel fallback and fresh InPrivate storage on sequential reuse');
