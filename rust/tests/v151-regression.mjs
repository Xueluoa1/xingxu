import {runBoth,until} from './widget-parity-runner.mjs';
import {readFile,chmod,stat} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {setTimeout as wait} from 'node:timers/promises';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
process.env.XINGXU_PARITY_ENGINE='Rust';
await runBoth({name:'v151-交互和持久化',prepare({cfg}){
  Object.assign(cfg.on,{tbw:true,tlyric:true,dlyric:true,island:true});
  Object.assign(cfg.island,{tutorialDone:true,clipboardEnabled:false,otpAlerts:false,mailboxes:[],music:false,autoCycle:false});
  cfg.tbw=[cfg.tbw.find(w=>w.type==='lyric'),{type:'notify',id:'test-notify',form:'text',zone:'left',width:94}];
  cfg.ly.top=true;cfg.widgets.forEach(w=>w.top=false);
  cfg.todos=[{id:'fixture-1',t:'repeat',d:false},{id:'fixture-2',t:'repeat',d:false}];
},async check({app,desk,page,configFile}){
 assert.match(path.relative(os.tmpdir(),configFile),/^xingxu-widget-parity-[a-zA-Z0-9]+[\\/]profile[\\/]config\.json$/);
 const cc=await page('cc'),isle=await page('island'),top=await page('deskTop'),bar=await page('bar');
 const model=async()=>JSON.parse(await readFile(configFile,'utf8'));
 const count=async()=>({file:(await model()).todos.length,desk:await desk.evaluate('window.xx.getState().todos.length')});
 const result={};const remove='window.xx.remove("todo",{i:0,id:"fixture-1",t:"repeat"})';
 await desk.evaluate('(()=>{window.notes=0;window.xx.on("feedback",()=>window.notes++);return true})()');
 async function readOnly(action){
    try{await chmod(configFile,0o444);await action()}finally{await chmod(configFile,0o644)}
 }
 await readOnly(async()=>{
  assert.equal(await desk.evaluate(remove),false);
  assert.deepEqual(await count(),{file:2,desk:2});
  assert.equal(await desk.evaluate('window.notes'),1);
 });
 const token=await desk.evaluate(remove);
 assert.ok(token);assert.deepEqual(await count(),{file:1,desk:1});
 await readOnly(async()=>{
   assert.equal(await desk.evaluate('window.xx.undo('+token+')'),false);
   assert.deepEqual(await count(),{file:1,desk:1});
 });
 assert.equal(await desk.evaluate('window.xx.undo('+token+')'),true);
 assert.deepEqual(await count(),{file:2,desk:2});
 result.readOnlyRollbackAndRetry=true;
 assert.ok(await desk.evaluate(remove));
 assert.equal(await isle.evaluate('X.island("todo-toggle",{id:"fixture-1",done:true})'),false);
 assert.equal((await model()).todos[0].d,false);
 for(let n=0;n<2;n++)assert.equal(await isle.evaluate('X.island("todo-toggle",{id:"fixture-2",done:true})'),true);
 assert.equal((await model()).todos[0].d,true);result.sameNameAndRepeat=true;
 const lyric='.tw[data-t=lyric]';
 const isShown=async()=> (await model()).widgets.find(w=>w.type==='lyrics').vis;
 await bar.click(lyric);
 await until(async()=>!await isShown()&&await top.evaluate('!document.querySelector(".wg[data-t=lyrics]")'),'歌词未隐藏');
 await bar.click(lyric);
 await until(async()=>await isShown()&&await (await page('deskTop')).evaluate('!!document.querySelector(".wg[data-t=lyrics]")'),'歌词未恢复');
 result.lyricClick=true;
 await cc.evaluate('(()=>{const x=window.xx.getState();x.on.dlyric=false;return window.xx.setState(x)})()');
 await until(async()=>!(await model()).on.dlyric,'歌词设置未关闭');
 await until(()=>!top.isOpen(),'置顶窗口未回收',6500);
 result.emptyWindowReleased=true;
 const first=await cc.evaluate("go('widgets:'+S.widgets[0].id);curW().s.op"),last=first===53?72:53;
 const stamp=(await stat(configFile)).mtimeMs;
 await cc.evaluate('(()=>{const elem=document.querySelector("[data-rg=\\"w.op\\"]");for(let i=1;i<30;i++){elem.value=30+i;elem.dispatchEvent(new Event("input",{bubbles:true}))}elem.value='+last+';elem.dispatchEvent(new Event("input",{bubbles:true}));return true})()');
 await wait(130);
 assert.equal((await stat(configFile)).mtimeMs,stamp,'预览阶段发生写盘');
 assert.equal((await model()).widgets[0].s.op,first);
 await cc.evaluate('window.dispatchEvent(new Event("pointerup"));true');
 await until(async()=> (await model()).widgets[0].s.op===last,'松手未更新配置');
 await until(()=>desk.evaluate('S.widgets[0].s.op==='+last),'桌面未接收预览最终值');
 result.slider={events:30,previewWrites:0,committed:last};
 const native=async(action,item)=>promisify(execFile)('pwsh.exe',['-NoProfile','-File',path.resolve('tests/island-window.ps1'),'-AppId',String(app.pid),'-Action',action,'-Item',item],{windowsHide:true,timeout:25000});
 const notify='.tw[data-t=notify]';
 await bar.click(notify);await until(()=>isle.evaluate('opened&&tab==="focus"'),'普通模式未打开专注');
 await isle.evaluate('setOpen(false);true');
 for(const [flag,label,restore] of [['clickThrough','鼠标穿透（从托盘恢复）','恢复灵动岛鼠标交互'],['minimized','暂时隐藏灵动岛','恢复显示灵动岛']]){
  await isle.evaluate("root.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));true");
  await native('Island',label);
  await until(()=>isle.evaluate('!!live.'+flag),label+'没有生效');
  await bar.click(notify);
  await until(()=>cc.evaluate('!!document.querySelector("#quickTodos[open]")'),'待办入口未打开');
  await cc.evaluate('(()=>{const f=document.querySelector("#quickTodos form");f.querySelector("input").value="入口测试";f.requestSubmit();return true})()');
  await until(async()=> (await model()).todos[0].t==='入口测试'&&!((await model()).todos[0].d),'未保存待办');
  await cc.click('#quickTodos .tasks input');
  await until(async()=> (await model()).todos[0].d,'未勾选待办');
  assert.equal(await isle.evaluate('live.'+flag),true);
  await cc.click('#quickTodos header button');
  await native('Tray',restore);
  await until(()=>isle.evaluate('!live.'+flag),'恢复失败');await wait(1150);
  result[flag]=true;
 }
 return result;
}});
