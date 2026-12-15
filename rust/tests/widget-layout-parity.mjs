import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {readFile} from 'node:fs/promises';
import {promisify} from 'node:util';
import {fileURLToPath} from 'node:url';
import {runBoth,until} from './widget-parity-runner.mjs';

const native=process.argv.includes('--native');
const run=promisify(execFile);
const mouseScript=fileURLToPath(new URL('./todo-input.ps1',import.meta.url));
await runBoth({name:'逐实例右键与位置锁',async check({engine,app,desk,page,cfg,configFile}){
  const layout=await desk.evaluate("({requested:S.settings.deskDisp,actual:ENV.deskDisp,displays:ENV.displays.map(d=>d.id),work:ENV.wa,view:[innerWidth,innerHeight]})");
  console.log(JSON.stringify({engine,layout}));
  if(process.argv.includes('--geometry-only'))return layout;
  const results=[];
  if(engine==='Rust'){
    const rects=await desk.evaluate("Array.from(document.querySelectorAll('.wg'),e=>{const r=e.getBoundingClientRect();return {type:e.dataset.t,inside:r.left>=-.1&&r.top>=-.1&&r.right<=innerWidth+.1&&r.bottom<=innerHeight+.1}})");
    assert.deepEqual(rects.filter(r=>!r.inside),[],'插件溢出可用屏幕');
    const fitChecks=await desk.evaluate(`(()=>{
      const saved=ENV,original=JSON.stringify(S.widgets);
      const visible=S.widgets.filter(w=>w.vis&&(w.type!=='lyrics'||S.on.dlyric));
      const check=(width,height,deskDisp)=>{
        ENV={...saved,deskDisp,wa:{...saved.wa,width,height}};
        onDesktopLive('env');
        const boxes=visible.map(w=>{
          const el=L.querySelector('.wg[data-id="'+CSS.escape(w.id)+'"]');
          const p=visiblePosition(w),f=desktopScale,expected=[p.x*f,p.y*f,w.w*f,w.h*f];
          if(!el)return {rect:expected,correct:!mine(w)};
          const r=el.getBoundingClientRect(),rect=[r.x,r.y,r.width,r.height];
          return {rect,correct:rect.every((n,i)=>Math.abs(n-expected[i])<.1)};
        });
        const overlap=([x,y,w,h],[a,b,c,d])=>Math.min(x+w,a+c)-Math.max(x,a)>1&&Math.min(y+h,b+d)-Math.max(y,b)>1;
        const raw=visible.map(w=>[w.x,w.y,w.w,w.h]);
        const collisions=boxes.flatMap((a,i)=>boxes.slice(0,i).filter((b,j)=>overlap(a.rect,b.rect)&&!overlap(raw[i],raw[j]))).length;
        const clipped=boxes.filter(({rect:[x,y,w,h]})=>x<-.1||y<-.1||x+w>width+.1||y+h>height+.1).length;
        return {width,height,scale:desktopScale,correct:boxes.every(b=>b.correct),clipped,collisions};
      };
      try{
        const id=S.settings.deskDisp;
        const cases=[check(1920,1032,id),check(1366,728,'primary'),check(1366/1.25,728/1.25,id),check(1366/1.5,728/1.5,id)];
        const restored=check(Math.ceil(Math.max(...visible.map(w=>w.x+w.w))),Math.ceil(Math.max(...visible.map(w=>w.y+w.h))),id);
        return {cases,restored,unchanged:original===JSON.stringify(S.widgets)};
      }finally{ENV=saved;onDesktopLive('env')}
    })()`);
    for(const sample of [...fitChecks.cases,fitChecks.restored]){
      assert.ok(sample.correct&&sample.clipped===0&&sample.collisions===0,JSON.stringify(sample));
    }
    assert.equal(fitChecks.restored.scale,1);
    assert.ok(fitChecks.unchanged,'工作区适配改动了保存的布局');
    console.log(JSON.stringify({fitChecks}));
    if(layout.requested!==layout.actual){
      assert.ok(await desk.evaluate(`(()=>{
        const before=ENV,original=S.widgets.map(w=>[w.x,w.y]);
        try{
          ENV={...before,deskDisp:S.settings.deskDisp,wa:{...before.wa,width:2048,height:1104}};
          onDesktopLive('env');
          return desktopScale===1&&S.widgets.every((w,i)=>{
            const el=Array.from(L.children).find(e=>e.dataset.id===w.id);
            if(!el)return !mine(w);
            const r=el.getBoundingClientRect();
            return Math.abs(r.x-original[i][0])<.1&&Math.abs(r.y-original[i][1])<.1;
          });
        }finally{ENV=before;onDesktopLive('env');}
      })()`),'恢复副屏参数后坐标不符');
    }
  }
  for(const [index,w] of cfg.widgets.entries()){
    const role=w.top||w.type==='lyrics'&&cfg.ly.top?'deskTop':'desk';
    const ui=await page(role);
    const selector='.wg[data-id='+JSON.stringify(w.id)+']';
    const anchor=await ui.evaluate('(()=>{const el=document.querySelector('+JSON.stringify(selector)+'),r=el.getBoundingClientRect();for(const dy of [12,r.height/2,24])for(const dx of [12,r.width/2,24]){const x=r.x+dx,y=r.y+dy;if(el.contains(document.elementFromPoint(x,y)))return {x,y,dpi:devicePixelRatio}}return null})()');
    assert.ok(anchor,'未找到可点击区域 '+w.type+' '+index);
    const {x,y,dpi}=anchor;
    const menu=async()=>{
      if(native&&engine==='Rust'){
        await ui.evaluate("if(!window.inputTrace){window.inputTrace=[];for(const k of ['mousedown','mouseup','contextmenu','blur'])window.addEventListener(k,e=>inputTrace.push([k,e.button,e.target.closest?.('.wg')?.dataset.t]),true)}inputTrace.length=0");
        await run('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File',mouseScript,'-AppId',String(app.pid),'-Role',role,'-X',String(Math.round(x*dpi)),'-Y',String(Math.round(y*dpi)),'-ContextMenu'],{windowsHide:true,timeout:15000});
      }else{
        for(const type of ['mousePressed','mouseReleased'])await ui.send('Input.dispatchMouseEvent',{type,x,y,button:'right',buttons:type==='mousePressed'?2:0,clickCount:1});
      }
      await until(()=>ui.evaluate("document.querySelector('#ctx').style.display==='block'&&document.querySelector('#ctx').dataset.id==="+JSON.stringify(w.id)),w.type+' 右键菜单没有打开',3200).catch(async e=>{throw Error(e.message+' '+JSON.stringify(await ui.evaluate('window.inputTrace')));});
    };
    for(const value of [!w.lock,!!w.lock]){
      await menu();await ui.click('#ctx [data-c=lock]');
      await until(async()=>JSON.parse(await readFile(configFile,'utf8')).widgets.find(v=>v.id===w.id)?.lock===value,w.type+' 锁定状态未保存');
    }
    results.push({index:index+1,type:w.type});console.log(JSON.stringify({engine,lockedAndRestored:results.at(-1)}));
  }
  const saved=JSON.parse(await readFile(configFile,'utf8'));
  for(const w of cfg.widgets){
    const item=saved.widgets.find(o=>o.id===w.id);
    assert.deepEqual([item.x,item.y,item.w,item.h],[w.x,w.y,w.w,w.h]);
  }
  return {count:results.length,nativeMouse:native&&engine==='Rust',savedGeometry:true};
}});
