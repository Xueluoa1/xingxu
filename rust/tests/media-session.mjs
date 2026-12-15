import assert from 'node:assert/strict';
import {prepareMediaFixture} from './media-fixture.mjs';
import {execFile,spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
const root=fileURLToPath(new URL('../',import.meta.url));
const folder=await mkdtemp(path.join(tmpdir(),'xingxu-smtc-fixture-'));
const title=path.basename(folder);
const fixture=await prepareMediaFixture(folder);
const player=spawn(fixture,[],{windowsHide:true,stdio:'ignore'});
const stopped=new Promise(resolve=>player.once('exit',resolve));
const worker=spawn(process.env.XINGXU_TEST_EXE||path.join(root,'dist','星叙.exe'),['--media-worker','--profile',folder],{windowsHide:true,stdio:['pipe','pipe','inherit']});
const finished=new Promise(resolve=>worker.once('exit',resolve));
const timeout=setTimeout(()=>worker.kill(),45000);
let step=0;
try{
  const lines=createInterface({input:worker.stdout});
  for await(const line of lines){
    const m=JSON.parse(line).media;
    if(step===7 && m?.artist!=='XingXu fixture') {step++;break;}
    if(m?.artist!=='XingXu fixture' || ![title+'-A',title+'-B'].includes(m.title) || !m.app)continue;
    const send=(cmd,key=m.title+'|'+m.artist)=>worker.stdin.write(JSON.stringify({cmd,track:key,app:m.app})+'\n');
    if(step===0 && m.playing && m.dur>50 && m.thumb){
      assert.ok((await readFile(m.thumb)).subarray(0,4).equals(Buffer.from([137,80,78,71])));
      if(process.argv.includes('--cover-seed')){
        const {stdout}=await promisify(execFile)(process.execPath,[path.join(root,'tests','renderer.mjs'),'--cover-seed'],{windowsHide:true,timeout:35000});
        console.log(stdout.trim());
      }
      send('play');step++;
    }else if(step===1 && !m.playing){
      assert.ok(m.thumb);send('seek:15');step++;
    }else if(step===2 && !m.playing && Math.abs(m.pos-15)<1){
      send('seek:3','stale-fixture-track');step++;
    }else if(step===3 && !m.playing){
      assert.ok(Math.abs(m.pos-15)<1);send('play');step++;
    }else if(step===4 && m.playing){
      send('next');step++;
    }else if(step===5 && m.title===title+'-B'){
      send('prev');step++;
    }else if(step===6 && m.title===title+'-A'){
      await writeFile(path.join(folder,'stop'),'1');assert.equal(await stopped,0);step++;
    }
  }
  assert.equal(step,8,'SMTC fixture stopped at step '+step);
  worker.stdin.end();assert.equal(await finished,0);
  console.log(JSON.stringify({cover:true,pause:true,seek:true,staleSeekRejected:true,resume:true,next:true,previous:true,sessionEnded:true}));
}finally{
  clearTimeout(timeout);await writeFile(path.join(folder,'stop'),'1');worker.stdin.end();
  if(worker.exitCode===null)worker.kill();
}
