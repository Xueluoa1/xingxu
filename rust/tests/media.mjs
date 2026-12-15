import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp} from 'node:fs/promises';
import {createInterface} from 'node:readline';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const exe=fileURLToPath(new URL('../dist/星叙.exe',import.meta.url));
const profile=await mkdtemp(path.join(tmpdir(),'xingxu-smtc-'));
const child=spawn(exe,['--media-worker','--profile',profile],{windowsHide:true,stdio:['pipe','pipe','inherit']});
const exit=new Promise(resolve=>child.once('exit',resolve));
const timeout=setTimeout(()=>child.kill(),18000);
let count=0, hasSession=false;
try{
  for await(const line of createInterface({input:child.stdout})){
    const row=JSON.parse(line);
    assert.ok(Object.hasOwn(row,'media'));
    if(row.media!==null){
      assert.equal(typeof row.media.title,'string');
      assert.equal(typeof row.media.playing,'boolean');
      assert.ok(Number.isFinite(row.media.pos) && Number.isFinite(row.media.dur));
      hasSession=true;
    }
    if(++count===2){child.stdin.end();break;}
  }
  assert.equal(count,2);
  assert.equal(await exit,0);
  console.log(JSON.stringify({nativeSessionManager:true,updates:count,activeMedia:hasSession,cleanPipeExit:true}));
}finally{clearTimeout(timeout);if(child.exitCode===null)child.kill();}
