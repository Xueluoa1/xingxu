import {runBoth,until} from './widget-parity-runner.mjs';
import {readFile,writeFile,mkdir,rename,readdir} from 'node:fs/promises';
import {setTimeout as delay} from 'node:timers/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
process.env.XINGXU_PARITY_ENGINE='Rust';
const id='00000000-0000-4000-8000-000000000002';
const sample={id,name:'fixture',start:1000,end:13000,duration:12,active:12,avg:60,max:70,min:50,low:44,points:[{t:0,end:1,weight:1,fps:60,ms:16.6,min:50,max:70,low:44}]};
await runBoth({name:'v151-帧率恢复与剪贴板界面',async prepare({cfg,profile}){
  Object.assign(cfg.on,{island:true});
  Object.assign(cfg.island,{tutorialDone:true,clipboardEnabled:false,otpAlerts:false,mailboxes:[],music:false,autoCycle:false});
  await mkdir(path.join(profile,'fps-pending'),{recursive:true});
  await writeFile(path.join(profile,'fps-pending',id+'.json'),JSON.stringify(sample));
  await writeFile(path.join(profile,'fps'),'test-only placeholder');
},async check({profile,page}){
 const cc=await page('cc'),island=await page('island');
 await cc.evaluate('go("fps");true');
 const warning='document.querySelector("[data-history-warning]")';
 await until(()=>cc.evaluate('!!'+warning+'&&!'+warning+'.hidden'),'缺少待保存告警',8500);
 await rename(path.join(profile,'fps'),path.join(profile,'moved-test-file'));
 await cc.evaluate('document.querySelector("[data-fps=retry]").scrollIntoView({behavior:"instant",block:"center"});true');
 await delay(180);
 await cc.click('[data-fps=retry]');
 await until(()=>cc.evaluate(warning+'.hidden&&!!document.querySelector("[data-record]")'),'重试后历史未更新',4000);
 assert.deepEqual(await readdir(path.join(profile,'fps-pending')),[]);
 const rows=await readdir(path.join(profile,'fps'));
 assert.deepEqual(rows,[id+'.json']);
 assert.deepEqual(JSON.parse(await readFile(path.join(profile,'fps',rows[0]),'utf8')),sample);
 // Feed renderer fixtures only. No operating system clipboard access.
 const check=await island.evaluate('(()=>{setOpen(true,"clipboard");receiveClips({revision:3,texts:[{id:"t3",text:"最新测试",at:Date.now()}],images:[]});receiveClips({revision:1,texts:[],images:[]});const newest=clipData.revision===3&&clipData.texts.length===1;setOpen(false);return {newest,forgotten:clipData.revision===-1&&clipData.texts.length===0}})()');
 assert.ok(check.newest&&check.forgotten);
 return {pendingWarning:true,manualRetry:true,exactHistory:true,rows:rows.length,clipboardUi:check};
}});
