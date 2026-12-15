import {setTimeout as wait} from 'node:timers/promises';
const [port, action] = process.argv.slice(2);
if(!/^\d{4,5}$/.test(port))throw Error('无效的本机测试端口');
let page;
for(let i=0;i<80&&!page;i++){
  try{
    const targets=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
    page=targets.find(p=>p.url.startsWith('http://xingxu.localhost/ui/island.html?role=island'));
  }catch{}
  if(!page)await wait(100);
}
if(!page)throw Error('测试灵动岛页面未就绪');
const ws=new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
const evaluate=async code=>new Promise((resolve,reject)=>{
  ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.id!==1)return;
    if(m.error||m.result.exceptionDetails)reject(Error(JSON.stringify(m.error||m.result.exceptionDetails)));
    else resolve(m.result.result.value);};
  ws.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression:code,returnByValue:true,awaitPromise:true}}));
});
try{
  let ready=false;
  for(let i=0;i<80&&!ready;i++){ready=await evaluate("document.readyState==='complete' && typeof setOpen==='function' && !!window.xx");if(!ready)await wait(100);}
  if(!ready)throw Error('测试岛未完成首屏加载');
  if(action==='state')console.log(JSON.stringify(await evaluate('({files:S.island.shelf.map(i=>i.p),dragging:shelfDragging,opened,tab,press:window.__fixturePress,display:S.island.display,displays:ENV.displays})')));
  else if(action==='pointer'){
    console.log(JSON.stringify(await evaluate("(()=>{const el=document.querySelector('#files .file'),r=el?.getBoundingClientRect(),p=window.__fixturePoint;const hit=p&&document.elementFromPoint(p.x,p.y);return {ready:!!el&&el.matches(':hover')&&hit?.closest('.file')===el&&!hit.closest('button'),x:r&&r.left+r.width/3,y:r&&r.top+r.height/2,point:p,dpi:devicePixelRatio,opened,tab};})()")));
  }
  else{
    const multiple=action==='multiple';
    await evaluate("if(!window.__fixtureListener){window.__fixtureListener=true; document.addEventListener('pointermove',e=>{window.__fixturePoint={x:e.clientX,y:e.clientY};},true);document.addEventListener('pointerdown',e=>{window.__fixturePress={file:e.target.closest('.file')?.dataset.index,button:e.target.closest('button')?.textContent,x:e.clientX,y:e.clientY};},true)} window.__fixturePress=null;window.__fixturePoint=null;setOpen(true,'shelf')");
    let settled=false;
    for(let i=0;i<70&&!settled;i++){
      await wait(80);
      settled=await evaluate("!motionFrame && opened && tab==='shelf' && !!document.querySelector('#files .file')");
    }
    if(!settled)throw Error('测试岛的中转站展开动画未完成');
    const result=await evaluate("(()=>{const el=document.querySelector('#files .file');if(!el)throw Error('未看到暂存文件');selected.clear();if("+multiple+")for(const i of S.island.shelf)selected.add(i.p);const r=el.getBoundingClientRect();const x=r.left+r.width/3,y=r.top+r.height/2;const hit=document.elementFromPoint(x,y);if(hit?.closest('.file')!==el || hit.closest('button'))throw Error('源文件未就绪');return {x,y,dpi:devicePixelRatio,count:S.island.shelf.length,display:S.island.display,displays:ENV.displays};})()");
    console.log(JSON.stringify(result));
  }
}finally{ws.close();}
