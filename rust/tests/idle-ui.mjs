import {runBoth,until} from './widget-parity-runner.mjs';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
process.env.XINGXU_PARITY_ENGINE='Rust';
await runBoth({name:'桌面与灵动岛待机',prepare({cfg}){
  cfg.on.island=true;
  Object.assign(cfg.island,{tutorialDone:true,clipboardEnabled:false,otpAlerts:false,mailboxes:[],
    music:true,compact:'system',autoCycle:false,stickerGlobal:true,stickerPixelated:true,
    sticker:'ghost',edge:'top',form:'capsule',style:'glow',autoFps:false,autoMusic:false});
},async check({desk,page}){
  const island=await page('island');
  await until(()=>island.evaluate("root.dataset.state==='collapsed'&&root.dataset.mode==='system'&&!!pixelPet"),'没有显示像素贴纸');
  const steps=new Set();
  for(let i=0;i<12;i++){
    steps.add(await island.evaluate("pixelPet?.style.transform"));await wait(170);
  }
  assert.ok(steps.size>=3&&!steps.has(undefined));
  const sys=await desk.evaluate(`(()=>{
    const el=document.querySelector('.wg[data-t=sys]');
    const prev=LIVE.sys;LIVE.sys={cpu:38,mem:67,disk:90,down:1048576,up:4096};updateSystem();
    const mo=new MutationObserver(()=>{});mo.observe(el,{childList:true,attributes:true,subtree:true});
    for(let i=0;i<40;i++)updateSystem();
    const cpu=el.querySelector('[data-k=cpub]'), changes=mo.takeRecords().length;mo.disconnect();
    const out={changes,width:cpu.style.width,cpu:el.querySelector('[data-k=cpu]').textContent,net:el.querySelector('[data-a=net]').title,transition:getComputedStyle(cpu).transitionDuration,hovered:el.matches(':hover')};
    LIVE.sys=prev;updateSystem();return out;
  })()`);
  assert.equal(sys.changes,0);assert.equal(sys.width,'38%');assert.equal(sys.cpu,'38%');assert.ok(sys.net.includes('↑'));
  if(!sys.hovered)assert.equal(sys.transition,'0s');
  const cap=await island.evaluate(`(()=>{
    const old=LIVE.sys, timer=S.island.timer;
    const mo=new MutationObserver(()=>{});mo.observe(root,{attributes:true});
    LIVE.sys={cpu:37,mem:26,down:1024,up:0};onLive('sys');
    const text=$('#second').textContent;
    const writes=mo.takeRecords().length;mo.disconnect();
    S.island.timer={end:Date.now()+121000,minutes:3};render();
    const first=$('#timerChip').textContent;
    S.island.timer.end=Date.now()+59000;onLive('sys');
    const second=$('#timerChip').textContent;
    S.island.timer=timer;LIVE.sys=old;render();return {writes,text,first,second};
  })()`);
  assert.equal(cap.writes,0);assert.ok(cap.text.includes('37%')&&cap.text.includes('26%'));
  assert.equal(cap.first,'3′');assert.equal(cap.second,'1′');
  await island.evaluate("setOpen(true,'music');true");
  await until(()=>island.evaluate("opened&&!pixelPet"),'展开时贴纸定时器没有退出');
  await island.evaluate("setOpen(false);true");
  await until(()=>island.evaluate("!opened&&!!pixelPet"),'收起后没有恢复贴纸');
  return {unchangedWrites:sys.changes,rootWrites:cap.writes,pixelSteps:steps.size,timer:true,meters:true,openFold:true};
}});
