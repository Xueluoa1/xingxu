import assert from 'node:assert/strict';
import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdir,mkdtemp,readFile,rename,writeFile} from 'node:fs/promises';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';

const root=fileURLToPath(new URL('../',import.meta.url));
const exe=process.env.XINGXU_TEST_EXE||path.join(root,'dist','星叙.exe');
const controlLayout=process.argv.includes('--control-layout');
const glass=process.argv.includes('--glass');
const switchGlass=glass&&process.argv.includes('--switch-from-native');
const idle=process.argv.includes('--idle');
const readings=process.argv.includes('--desktop-readings');
const edges=process.argv.includes('--window-edges');
const inspect=process.argv.includes('--inspect-widgets');
const coverSeed=process.argv.includes('--cover-seed');
const batteryAlerts=process.argv.includes('--battery-alerts');
const rotation=process.argv.includes('--island-rotation');
const quotaIsland=process.argv.includes('--quota-island');
if(quotaIsland&&process.argv.includes('--inspect-widgets'))throw Error('双环测试仅使用独立配置');
const parity=process.argv.includes('--coach-mail-history');
const configParity=process.argv.includes('--config-parity');
const nativeTodo=process.argv.includes('--native-todo');
if((configParity||nativeTodo) && inspect)throw Error('此项验收需要新建的独立配置目录');
if(readings&&inspect)throw Error('桌面读数仅用临时配置验证');
const profile=inspect?process.env.XINGXU_ACCEPTANCE_PROFILE:await mkdtemp(path.join(os.tmpdir(),'xingxu-editor-'));
if(inspect)assert.ok(profile&&path.isAbsolute(profile),'需要指定待验证的测试配置目录');
const normalProfile=inspect&&process.argv.includes('--normal-profile');
if(normalProfile)assert.equal(path.resolve(profile),path.join(process.env.APPDATA,'XingXu-Rust'));
const profileArgs=normalProfile?[]:['--profile',profile];
const cfg=JSON.parse(await readFile(path.join(root,'assets','defaults.json'),'utf8'));
const extensions=process.argv.includes('--extensions');
const accountCheck=extensions&&process.argv.includes('--account-check');
if(accountCheck&&inspect)throw Error('只允许在隔离配置中检查组件');
const nativeLayout=process.argv.includes('--native-layout-only');
const nativeRoundtrip=nativeLayout||process.argv.includes('--native-roundtrip');
const hourlyWeather=process.argv.includes('--hourly-weather');
const quotaLayout=process.argv.includes('--quota-layout');
const liveQuota=quotaLayout&&process.argv.includes('--live-codex');
if(quotaLayout&&inspect)throw Error('额度布局测试仅使用独立配置');
if(hourlyWeather&&inspect)throw Error('逐时天气测试只使用新建的独立配置');
// These tests intentionally exercise the retained WebView fallback's DOM.
if(idle||rotation||quotaIsland||parity||batteryAlerts||glass)cfg.island.renderer='webview';
const todo=cfg.widgets.find(w=>w.type==='todo');
cfg.widgets=[{...todo,x:100,y:100},{...todo,id:'qa-folder',type:'folder',x:500,y:100,title:'验收文件夹',items:[]}];
if(readings){
  cfg.widgets=['sys','sys','clock','clock'].map((type,i)=>({...todo,id:'reading-'+i,type,
    x:100+i%2*400,y:i<2?100:370,vis:true,top:false}));
  cfg.settings.city='';
}
if(nativeTodo)cfg.widgets=[{...todo,id:'qa-desk',x:90,y:100,top:false,vis:true},{...todo,id:'qa-top',x:510,y:100,top:true,vis:true}];
Object.assign(cfg.on,{widgets:true,island:glass||idle,tb:false,tbw:false});
if(coverSeed){cfg.on.island=true;cfg.island.music=true;cfg.island.clipboardEnabled=false;}
if(rotation||quotaIsland){
  cfg.on.island=true;
  Object.assign(cfg.island,{contents:['system','battery','music','weather'],compact:'system',music:false,trigger:'click',
    autoMusic:false,autoFps:false,trackAlerts:false,alerts:false,osdAlerts:false,clipboardEnabled:false,form:'capsule',fullscreen:'show'});
}
const snapshotDir=path.join(profile,'DeviceBatteryViewer');
let revision=0;
async function snapshot(devices){
  const tmp=path.join(snapshotDir,'fixture.tmp');
  await writeFile(tmp,JSON.stringify({schema:'xingxu_periph_bridge_v1',scanned_at:++revision,threshold:20,devices}));
  await rename(tmp,path.join(snapshotDir,'xingxu_bridge_v1.json'));
}
const mouse={key:'mouse',name:'测试鼠标',kind:'mouse',level:64};
if(batteryAlerts){
  cfg.on.island=true;
  Object.assign(cfg.island,{music:false,autoMusic:false,autoFps:false,alerts:true,trigger:'click',form:'capsule',clipboardEnabled:false,osdAlerts:false,fullscreen:'show'});
  await mkdir(snapshotDir);
  await snapshot([mouse]);
}
if(rotation){cfg.island.alerts=true;await mkdir(snapshotDir);await snapshot([mouse]);}
if(parity){
  cfg.on.island=true;
  Object.assign(cfg.island,{trigger:'click',style:'workbench',form:'capsule',fullscreen:'show',music:false,
    clipboardEnabled:false,osdAlerts:false,tutorialDone:false,offset:0,otpAlerts:false,
    mailboxes:[{id:'test_mail',email:'fixture@example.invalid',host:'imap.example.invalid',port:993,enabled:false}]});
  await mkdir(path.join(profile,'fps'));
  for(let i=1;i<=2;i++){
    const id='00000000-0000-4000-8000-00000000000'+i;
    const s={id,name:'测试对局 '+i,start:1000,end:13000+i,duration:12,active:12,avg:60,max:70,min:50,low:44,
      points:[{t:0,end:1,weight:1,fps:60,ms:16.6,min:50,max:70,low:44}]};
    await writeFile(path.join(profile,'fps',id+'.json'),JSON.stringify(s));
  }
}
if(idle){
  cfg.widgets.push({...todo,id:'qa-clock',type:'clock',x:100,y:400});
  cfg.clock.sec=true;
  Object.assign(cfg.island,{trigger:'click',style:'workbench',form:'capsule',fullscreen:'show',clipboardEnabled:false,music:false});
}
if(nativeRoundtrip){
  cfg.on.island=true;
  Object.assign(cfg.island,{renderer:'native',trigger:'click',compact:'system',weatherView:'week',music:false,clipboardEnabled:false,fullscreen:'show'});
  cfg.widgets.push({...todo,id:'qa-weather',type:'weather',w:400,h:260,x:60,y:480,s:{...todo.s}});
}
if(glass)Object.assign(cfg.island,{preset:null,display:'follow'});
if(accountCheck){
  Object.assign(cfg.extensions.ai_quota,{enabled:true,consented:true,localProbe:true,codexAccount:false,cards:[],refreshMinutes:0});
  Object.assign(cfg.extensions.bilibili,{enabled:true,consented:true,autoSign:false});
  cfg.widgets=[{...todo,id:'qa-bili',type:'bilibili',w:350,h:280,x:60,y:80,vis:true,top:false}];
}
if(hourlyWeather){
  cfg.settings.wxSrc='cma';
  cfg.widgets=[{...todo,id:'qa-hourly',type:'weather',city:'上海',w:360,h:240,x:80,y:80,s:{...todo.s}}];
}
if(quotaLayout){
  cfg.preset='classic';
  Object.assign(cfg.extensions.ai_quota,{enabled:true,consented:true,localProbe:liveQuota,codexAccount:liveQuota,agyAccount:false,cards:[],pages:[],refreshMinutes:0});
  cfg.widgets=[{...todo,id:'qa-quota',type:'ai_quota',w:350,h:300,x:80,y:80,top:false,vis:true,s:{...todo.s,op:80,fs:100}}];
}
if(switchGlass){
  cfg.preset='classic';
  Object.assign(cfg.island,{renderer:'native',form:'capsule',edge:'top',music:false,clipboardEnabled:false,sticker:'none'});
}
Object.assign(cfg.settings,{city:'',fpsRecord:false,fullpause:false});
if(controlLayout){
  assert.ok(!inspect&&!hourlyWeather&&!quotaLayout&&!extensions);
  const base=JSON.parse(await readFile(path.join(root,'assets','defaults.json'),'utf8'));
  cfg.preset='mono';cfg.widgets=[...base.widgets,...cfg.widgets.slice(1)];
  Object.assign(cfg.settings,{city:'',auto:false,fpsRecord:false});
  Object.assign(cfg.island,{music:false,clipboardEnabled:false,otpAlerts:false,mailboxes:[]});
  Object.assign(cfg.on,{island:false,tb:false,tbw:false,widgets:true});
}
if(!inspect)await writeFile(path.join(profile,'config.json'),configParity?'{"v":1,':JSON.stringify(cfg));
const listener=net.createServer().listen(0,'127.0.0.1');
await new Promise(resolve=>listener.once('listening',resolve));
const port=listener.address().port;
await new Promise(resolve=>listener.close(resolve));
const env={...process.env,...(nativeRoundtrip?{XINGXU_NATIVE_PROBE:'1'}:{}),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port};
const app=spawn(exe,hourlyWeather||quotaLayout?['--hidden',...profileArgs]:profileArgs,{env,windowsHide:true,stdio:'ignore'});
const closed=new Promise(resolve=>app.once('exit',resolve));
const sockets=[];
async function until(fn,description){
  const end=Date.now()+15000;
  do{const result=await fn();if(result)return result;await delay(100);}while(Date.now()<end);
  throw Error(description);
}
async function connect(role){
  const target=await until(async()=>{
    try {
      const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
      const origin=role==='cc'?'https://xingxu.localhost':'http://xingxu.localhost';
      return pages.find(p=>new URL(p.url).origin===origin && new URL(p.url).searchParams.get('role')===role);
    }catch{return false;}
  },role+' 测试页面未创建');
  const ws=new WebSocket(target.webSocketDebuggerUrl);
  sockets.push(ws);
  await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
  let serial=0;
  const jobs=new Map();
  ws.onmessage=({data})=>{
    const msg=JSON.parse(data);
    const job=jobs.get(msg.id);
    if(!job)return;
    jobs.delete(msg.id);
    if(msg.error)job.reject(Error(JSON.stringify(msg.error)));else job.resolve(msg.result);
  };
  const send=(method,params={})=>new Promise((resolve,reject)=>{
    const id=++serial;
    jobs.set(id,{resolve,reject});
    ws.send(JSON.stringify({id,method,params}));
  });
  const evaluate=async expression=>{
    const r=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  await until(async()=>{
    try{return await evaluate("document.readyState==='complete'&&!!window.xx");}
    catch(e){if(e.message.includes('Cannot find default execution context'))return false;throw e;}
  },role+' 未就绪');
  return {send,evaluate};
}
async function checkGlass(desk,cc){
  const src=await cc.evaluate(`(async()=>{
    const c=document.createElement('canvas');c.width=80;c.height=40;
    const ctx=c.getContext('2d');ctx.fillStyle='#ef4020';ctx.fillRect(0,0,40,40);
    ctx.fillStyle='#2460f0';ctx.fillRect(40,0,40,40);
    return xx.saveImage(c.toDataURL('image/png'));
  })()`);
  assert.ok(src.startsWith('https://xingxu.localhost/image/'));
  const desktopSrc=src.replace(/^https:/,'http:');
  const change=code=>cc.evaluate(`(()=>{const s=xx.getState();${code};xx.setState(s)})()`);
  if(switchGlass){
    await cc.evaluate("go('island','performance');document.querySelector('[data-seg=\"island.renderer\"] [data-v=\"webview\"]').click()");
    await until(()=>cc.evaluate("xx.getState().island.renderer==='webview'"),'未切换兼容模式');
  }
  await change(`s.preset='glass';s.settings.frost=true;s.settings.frostImg=${JSON.stringify(src)}`);
  const island=await connect('island');
  const widget="document.querySelector('.wg[data-t=todo]')";
  const hasDeskImage=()=>desk.evaluate(`${widget}?.querySelector('.frost i')?.style.backgroundImage.includes(${JSON.stringify(desktopSrc)})`);
  const hasIslandImage=()=>island.evaluate(`document.querySelector('#frost').style.backgroundImage.includes(${JSON.stringify(desktopSrc)})`);
  async function sampleSurface(){
    const clip=await desk.evaluate(`(()=>{const r=${widget}.getBoundingClientRect();return {x:r.left+r.width*.7,y:r.bottom-20,width:5,height:5,scale:1}})()`);
    const {data}=await desk.send('Page.captureScreenshot',{format:'png',clip,captureBeyondViewport:false});
    return desk.evaluate(`(async()=>{
      const image=new Image();image.src='data:image/png;base64,'+${JSON.stringify(data)};await image.decode();
      const ctx=document.createElement('canvas').getContext('2d');ctx.drawImage(image,0,0,1,1);
      return Array.from(ctx.getImageData(0,0,1,1).data);
    })()`);
  }
  await until(hasDeskImage,'桌面插件未使用指定磨砂图');
  await until(hasIslandImage,'灵动岛未加载指定磨砂图');
  await change("s.settings.frost=false");
  await until(()=>desk.evaluate(`!${widget}.querySelector('.frost')`),'关闭磨砂后桌面仍绘制壁纸');
  await until(()=>island.evaluate("getComputedStyle(document.querySelector('#frost')).backgroundImage==='none'"),'关闭磨砂后灵动岛仍绘制壁纸');
  await change("s.settings.frost=true");
  await until(hasIslandImage,'重新开启磨砂后灵动岛未恢复图片');
  for(const preset of ['glass','glass2','amber']){
    await change(`s.preset='${preset}';const w=s.widgets.find(w=>w.type==='todo');w.s.bg='#294963';w.s.op=100`);
    await until(()=>desk.evaluate(`(()=>{
      const e=${widget};return e.classList.contains('p-${preset}')&&!e.querySelector('.frost')&&getComputedStyle(e).backgroundColor==='rgb(41, 73, 99)';
    })()`),'自定义底色仍被壁纸覆盖 '+preset);
    const [red,,blue,alpha]=await sampleSurface();
    assert.ok(blue>red+20&&alpha===255,preset+' 截图未显示不透明蓝色底色 '+[red,blue,alpha]);
    await change("s.widgets.find(w=>w.type==='todo').s.bg=null");
    await until(hasDeskImage,'使用预设后桌面未恢复壁纸 '+preset);
  }
  await change("s.preset='liquid'");
  await until(()=>desk.evaluate(`(()=>{
    const c=${widget}?.querySelector('canvas.liquid-surface');
    return c && c.getContext('2d').getImageData(c.width>>1,c.height>>1,1,1).data[3]>0;
  })()`),'液态玻璃未绘制 WebGL 纹理');
  await change("s.preset='glass';s.settings.frostImg=null");
  await until(()=>island.evaluate("(live.wall||'')===(xx.env().wall||'')&&wallSrc===(xx.env().wall||'')"),'改回系统壁纸后灵动岛仍保留自选图片');
  if(process.argv.includes('--wallpaper-engine')){
    await desk.send('Emulation.setDefaultBackgroundColorOverride',{color:{r:0,g:0,b:0,a:0}});
    const displays=await cc.evaluate('xx.env().displays');
    for(const {id} of displays){
      await change(`s.settings.deskDisp=${JSON.stringify(id)};s.preset='glass'`);
      await until(()=>desk.evaluate(`xx.env().deskDisp===${JSON.stringify(id)}&&xx.env().liveWallpaper&&!xx.env().wall&&!${widget}.querySelector('.frost')`),'未透出 '+id+' 的 Wallpaper Engine 桌面');
      await until(()=>island.evaluate('xx.env().liveWallpaper&&!live.wall&&!wallSrc'),'灵动岛仍绘制静态壁纸');
      const alpha=(await sampleSurface())[3];
      assert.ok(alpha<240,'玻璃中央像素未透明 '+alpha);
      await change("s.preset='liquid'");
      await until(()=>desk.evaluate(`${widget}.classList.contains('p-liquid')&&!${widget}.querySelector('canvas')`),'液态玻璃仍在显示静态纹理');
      await until(()=>island.evaluate("root.dataset.preset==='liquid'&&!document.querySelector('#surface canvas')"),'灵动岛液态玻璃仍在显示静态纹理');
      console.log(JSON.stringify({display:id,desktopAlpha:alpha,liveWallpaper:true}));
    }
  }
}
async function checkEditor(desk,cc){
  if(process.argv.includes('--weather')){
    const cases=[['cma','北京'],['openmeteo','Tokyo'],['wttr','London']];
    for(const [source,city] of cases){
      await cc.evaluate("(()=>{const s=xx.getState();s.settings.wxSrc="+JSON.stringify(source)+";xx.setState(s);})()");
      await until(()=>desk.evaluate("xx.getState().settings.wxSrc==="+JSON.stringify(source)),'天气源没有同步到桌面');
      const pairs=await cc.evaluate("Promise.all([xx.weatherRefresh("+JSON.stringify(city)+"),xx.weatherRefresh("+JSON.stringify(city)+")])");
      assert.ok(pairs[0]&&pairs[0].q===city,'天气调用未收到可显示的回执 '+source);
      assert.deepEqual(pairs[0],pairs[1]);
      const value=pairs[0];
      if(!value.err){assert.equal(value.source,source);assert.ok(Number.isFinite(value.temp)&&value.days.length>0);}
      console.log(JSON.stringify({source,city,matchedReplies:2,hasForecast:!value.err,error:value.err||null}));
    }
  }
  async function capture(page,name){
    const shot=await page.send('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
    await writeFile(path.join(profile,name+'.png'),Buffer.from(shot.data,'base64'));
  }
  await until(()=>cc.evaluate("!!document.querySelector('#page')?.textContent.trim()"),'控制中心首屏为空');
  await capture(cc,'控制中心');
  const editor='[data-a="todoText"] input';
  await until(()=>desk.evaluate("!!document.querySelector('[data-a=todoText]')"),'待办未显示');
  await desk.evaluate("document.querySelector('[data-a=todoText]').dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));window.qaField=document.querySelector('[data-a=todoText] input');window.qaComposition=[];for(const type of ['compositionstart','compositionend'])qaField.addEventListener(type,()=>qaComposition.push(type));qaField.focus();qaField.select()");
  await desk.send('Input.imeSetComposition',{text:'星叙验收',selectionStart:4,selectionEnd:4});
  assert.equal(await desk.evaluate("qaComposition.includes('compositionstart')"),true);
  await cc.evaluate("(()=>{const s=xx.getState();s.preset='jade';xx.setState(s);})()");
  await until(()=>desk.evaluate("S.preset==='jade'"),'跨窗口设置未广播');
  assert.equal(await desk.evaluate("qaField.isConnected && document.activeElement===qaField && qaField.value.includes('星叙验收')"),true);
  await desk.send('Input.insertText',{text:'星叙验收'});
  await until(()=>desk.evaluate("qaComposition.includes('compositionend') && qaField.value==='星叙验收'"),'输入组合未完成');
  const committed=await desk.evaluate("({value:qaField.value,events:qaComposition,active:document.activeElement===qaField,connected:qaField.isConnected})");
  assert.equal(committed.value,'星叙验收',JSON.stringify(committed));
  assert.deepEqual(committed.events,['compositionstart','compositionend']);
  await desk.send('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
  await desk.send('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
  await until(async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8')).todos.some(t=>t.t==='星叙验收'),'待办提交未落盘 '+JSON.stringify(await desk.evaluate("({connected:qaField.isConnected,active:document.activeElement===qaField,todos:S.todos})")));
  assert.equal(await desk.evaluate("qaComposition.join(',')"),'compositionstart,compositionend');
  assert.equal(await desk.evaluate('!!document.querySelector('+JSON.stringify(editor)+')'),false);
  const open=()=>desk.evaluate("requestFolder(findW('qa-folder'), document.querySelector('[data-id=qa-folder]'))");
  await open();
  const top=await connect('deskTop');
  const dialog=()=>top.evaluate("!!document.querySelector('#folderStage:not([hidden]) [role=dialog]')");
  await until(dialog,'置顶层未显示文件夹');
  await capture(top,'展开文件夹');
  const sample=path.join(profile,'验收附件.txt');
  await writeFile(sample,'星叙文件选择验收');
  await top.evaluate("document.querySelector('[data-f=add]').click()");
  const picker=['-NoProfile','-File',path.join(root,'tests','choose-file.ps1'),'-AppId',String(app.pid),'-File',sample];
  const drivePicker=(args)=>promisify(execFile)('pwsh.exe',args,{windowsHide:true,timeout:24000});
  await drivePicker(picker);
  await until(async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8')).widgets.find(w=>w.id==='qa-folder')?.items?.some(i=>i.p===sample),'选择的文件未写入收纳夹');
  assert.equal(await dialog(),true);
  await top.send('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
  await top.send('Input.dispatchKeyEvent',{type:'keyUp',key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
  await until(async()=>!(await dialog()),'Esc 未关闭文件夹');
  await open();
  await until(dialog,'文件夹无法重新打开');
  await top.evaluate("folderStage.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,button:0}))");
  await until(async()=>!(await dialog()),'外部点击未收回文件夹');
  await open();
  await until(dialog,'退出测试的文件夹未就绪');
  await top.evaluate("document.querySelector('[data-f=add]').click()");
  await drivePicker([...picker,'-WaitOnly']);
}
async function checkEdges(cc){
  const presets=await cc.evaluate('Object.keys(PRESETS)');
  assert.equal(presets.length,13);
  const results=[];
  const radius=await cc.evaluate("getComputedStyle(document.getElementById('cc'),'::before').borderTopLeftRadius");
  for(const preset of presets){
    const border=await cc.evaluate(`(async()=>{
      go('home','styles');document.querySelector('[data-pre="global"][data-v="${preset}"]').click();
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
      const el=document.getElementById('cc'),s=getComputedStyle(el,'::before'),r=el.getBoundingClientRect();
      return {preset:S.preset,corners:['TopLeft','TopRight','BottomRight','BottomLeft'].map(k=>s['border'+k+'Radius']),
        rounded:new URLSearchParams(location.search).has('rounded'),edges:['Top','Right','Bottom','Left'].map(k=>[s['border'+k+'Style'],parseFloat(s['border'+k+'Width'])]),
        color:s.borderTopColor,full:r.left===0&&r.top===0&&Math.abs(r.right-innerWidth)<1&&Math.abs(r.bottom-innerHeight)<1};
    })()`);
    assert.equal(border.preset,preset);assert.ok(border.full);
    assert.ok(border.corners.every(rad=>rad===(border.rounded?'8px':'0px')));assert.ok(border.edges.every(([s,w])=>s==='solid'&&w>0));
    // Let the compositor present the new theme and the baseline separately.
    const present=()=>cc.evaluate("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true))))");
    await present();
    const {data}=await cc.send('Page.captureScreenshot',{format:'png'});
    await cc.evaluate("document.getElementById('cc').style.setProperty('--window-edge','transparent','important')");
    await present();
    const reference=(await cc.send('Page.captureScreenshot',{format:'png'})).data;
    await cc.evaluate("document.getElementById('cc').style.removeProperty('--window-edge')");
    const painted=await cc.evaluate(`(async()=>{
      async function pixels(data){const im=new Image();im.src='data:image/png;base64,'+data;await im.decode();
        const c=document.createElement('canvas');c.width=im.width;c.height=im.height;const ctx=c.getContext('2d');ctx.drawImage(im,0,0);return ctx;}
      const [ctx,base]=await Promise.all([${JSON.stringify(data)},${JSON.stringify(reference)}].map(pixels));
      const w=ctx.canvas.width,h=ctx.canvas.height;const color=${JSON.stringify(border.color)}.match(/[\\d.]+/g).map(Number);
      const alpha=color[3]??1;
      const matches=(x,y)=>ctx.getImageData(x,y,1,1).data.slice(0,3).some((v,i)=>Math.abs(v-base.getImageData(x,y,1,1).data[i])>=2);
      const corners=[[0,0],[w-1,0],[0,h-1],[w-1,h-1]].map(([x,y])=>{
        if(!${border.rounded})return matches(x,y);
        if(matches(x,y))return false;
        const radius=Math.round(8*devicePixelRatio);
        for(let d=1;d<=radius;d++)if(matches(x?x-d:d,y?y-d:d))return true;
        return false;
      });
      const edges=[[w/2,0],[w-1,h/2],[w/2,h-1],[0,h/2]].map(([x,y])=>{
        const pixel=ctx.getImageData(Math.floor(x),Math.floor(y),1,1).data;
        const under=base.getImageData(Math.floor(x),Math.floor(y),1,1).data;
        return pixel[3]===255&&color.slice(0,3).every((v,i)=>Math.abs(v*alpha+under[i]*(1-alpha)-pixel[i])<=5)
          &&pixel.slice(0,3).some((v,i)=>Math.abs(v-under[i])>=2);
      });
      return {checks:[...edges,...corners],color,pixel:[...ctx.getImageData(Math.floor(w/2),0,1,1).data],base:[...base.getImageData(Math.floor(w/2),0,1,1).data]};
    })()`);
    assert.ok(painted.checks.every(Boolean),preset+' 截图外沿缺失 '+JSON.stringify(painted));
    results.push(preset);
  }
  if(process.argv.includes('--pixels-only'))return {themes:results,verifiedEdges:4*results.length,verifiedCorners:4*results.length,radius};
  const {stdout}=await promisify(execFile)('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File',path.join(root,'tests','window-shadow.ps1'),'-AppProcess',String(app.pid)],{windowsHide:true,encoding:'utf8',timeout:20000});
  return {themes:results,verifiedEdges:4*results.length,nativeShadow:stdout.trim()};
}
async function checkWidgets(desk){
  const state=JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
  const wanted=state.widgets.filter(w=>w.vis&&(w.type!=='lyrics'||state.on.dlyric));
  const pages=[desk];
  if(wanted.some(w=>w.top||w.type==='lyrics'&&state.ly.top))pages.push(await connect('deskTop'));
  const ids=[];let images=0,fullyVisible=0;
  for(const page of pages){
    const v=await page.evaluate(`(async()=>{
      const widgets=[...document.querySelectorAll('#layer>.wg')],images=widgets.flatMap(w=>[...w.querySelectorAll(':scope>.wimg')]);
      for(const e of images){const img=new Image();img.src=JSON.parse(e.style.backgroundImage.slice(4,-1));await img.decode();}
      const inside=widgets.filter(w=>{
        const r=w.getBoundingClientRect();
        return r.width>0&&r.height>0&&r.left>=-.1&&r.top>=-.1&&r.right<=innerWidth+.1&&r.bottom<=innerHeight+.1;
      });
      return {ids:widgets.map(w=>w.dataset.id),images:images.length,inside:inside.length};
    })()`);
    ids.push(...v.ids);images+=v.images;fullyVisible+=v.inside;
  }
  assert.deepEqual(ids.sort(),wanted.map(w=>w.id).sort());
  assert.equal(fullyVisible,ids.length,'桌面插件出现裁切');
  return {visible:ids.length,fullyVisible,decodedWidgetImages:images};
}
async function checkBattery(){
  const island=await connect('island');
  await until(()=>island.evaluate("xx.islandGet().peripherals.devices[0]?.pct===64"),'未收到初始外设数据');
  await island.evaluate(`globalThis.seenNotices=new Map();xx.onIsland(s=>{if(s.notice?.device)seenNotices.set(s.notice.id,s.notice.kind)});xx.island('compact','battery')`);
  const capsule=()=>island.evaluate("document.querySelector('#capInner').textContent");
  const percent=async n=>until(async()=>(await capsule()).includes(n+'%'),'胶囊电量未显示 '+n);
  await percent(64);
  for(const row of [{...mouse,level:63},{...mouse,level:85,charging:true},{...mouse,level:100,full:true}]){
    await snapshot([row]);await island.evaluate("xx.island('refresh')");await percent(row.level);
  }
  await snapshot([{...mouse,stale:true}]);
  await until(()=>island.evaluate("xx.islandGet().peripherals.devices[0]?.stale"),'未收到缓存样本');
  await until(async()=>(await capsule()).includes('上次 64%'),'未展示上次鼠标电量');
  assert.equal(await island.evaluate("lowDevices().length"),0);
  await snapshot([mouse]);
  await until(async()=>{const text=await capsule();return text.includes('64%')&&!text.includes('上次');},'相同电量恢复时缓存标识未清除');
  await snapshot([{...mouse,level:62}]);await percent(62);
  assert.deepEqual(await island.evaluate("Array.from(seenNotices.values())"),[]);
  async function expect(kind,devices){
    await snapshot(devices);
    await until(()=>island.evaluate("xx.islandGet().notice?.kind==="+JSON.stringify(kind)),'缺少 '+kind+' 提醒');
    await until(()=>island.evaluate("!xx.islandGet().notice"),'提醒未收回');
  }
  await snapshot([{...mouse,sleeping:true}]);
  await until(()=>island.evaluate("xx.islandGet().peripherals.devices[0]?.presence==='sleeping'"),'未记录设备休眠');
  await expect('woke',[mouse]);
  const keyboard={key:'keyboard',kind:'keyboard',level:80};
  await expect('connected',[mouse,keyboard]);
  await expect('low',[{...mouse,level:19},keyboard]);
  await snapshot([{...mouse,level:18},keyboard]);await percent(18);
  const seen=await island.evaluate("Array.from(seenNotices.values())");
  assert.deepEqual(seen,['woke','connected','low']);
  return {refreshUpdatesBattery:true,chargingAndFullSilent:true,cacheRecoverySilent:true,notices:seen};
}
async function checkRotation(cc){
  let island=await connect('island'),pid=app.pid;
  const native=async(action,item='',extra=[])=>{
    const args=['-NoProfile','-File',path.join(root,'tests','island-window.ps1'),'-AppId',String(pid),'-Action',action];
    if(item)args.push('-Item',item);
    return (await promisify(execFile)('pwsh.exe',[...args,...extra],{windowsHide:true,timeout:25000,encoding:'utf8'})).stdout.trim();
  };
  const fromIsland=async(label)=>{
    await island.evaluate("root.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));true");
    await native('Island',label);
  };
  await cc.evaluate(`document.querySelector('[data-go="island"]').click()`);
  await cc.evaluate("document.querySelector('[data-section=contents]').click()");
  await until(()=>cc.evaluate(`!!document.querySelector('[data-sw="island.autoCycle"]')`),'轮播开关缺失');
  const interval=async n=>cc.evaluate(`(()=>{const el=document.querySelector('[data-rg="island.cycleSeconds"]');el.value=${n};for(const name of ['input','change'])el.dispatchEvent(new Event(name,{bubbles:true}));})()`);
  const enabled=()=>cc.evaluate(`document.querySelector('[data-sw="island.autoCycle"]').click()`);
  const mode=()=>island.evaluate('root.dataset.mode');
  const configFile=path.join(profile,'config.json');
  await interval(2);await enabled();
  await until(()=>island.evaluate('S.island.autoCycle&&S.island.cycleSeconds===2'),'轮播设置未生效');
  const saved=await readFile(configFile,'utf8'),first=await mode();
  const sequence=['system','battery','weather'];const observed=[first];
  for(let i=0;i<3;i++){
    const prev=observed.at(-1),next=await until(async()=>{const v=await mode();return v!==prev&&v;},'没有轮播');
    assert.equal(next,sequence[(sequence.indexOf(prev)+1)%3]);observed.push(next);
  }
  assert.equal(await readFile(configFile,'utf8'),saved);
  await interval(5);
  await until(()=>island.evaluate('S.island.cycleSeconds===5'),'修改间隔未生效');
  const slow=await mode(),start=Date.now();
  await until(async()=>await mode()!==slow,'修改后轮播未前进');
  assert.ok(Date.now()-start>=4100,'新间隔过短');
  await interval(2);
  await until(()=>island.evaluate("live.peripherals.devices[0]?.pct===64"),'未收到外设测试数据');
  await snapshot([{...mouse,level:12}]);
  await until(()=>island.evaluate("live.notice?.kind==='low'&&root.dataset.state==='hud'"),'未显示低电量提醒');
  const duringNotice=await mode();await delay(2200);assert.equal(await mode(),duringNotice);
  await until(()=>island.evaluate('!live.notice'),'低电量提醒未结束');
  await island.evaluate("document.getElementById('capInner').click()");
  await until(()=>island.evaluate('opened'),'展开失败');
  const expanded=await mode();await delay(2300);
  assert.equal(await mode(),expanded);
  await fromIsland('鼠标穿透（从托盘恢复）');
  await until(()=>island.evaluate('!opened&&live.clickThrough'),'未进入鼠标穿透');
  await delay(400);
  const coords=await island.evaluate('(()=>{const r=root.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2].map(n=>Math.round(n*devicePixelRatio))})()');
  const point=['-X',String(coords[0]),'-Y',String(coords[1])];
  await native('Hit','pass',point);
  await native('Tray','恢复灵动岛鼠标交互');
  await until(()=>island.evaluate('!live.clickThrough'),'托盘未恢复交互');
  await native('Hit','interactive',point);
  await fromIsland('暂时隐藏灵动岛');
  await until(()=>island.evaluate('live.minimized'),'暂时隐藏未生效');
  await delay(1200);await native('Hidden');
  await native('Tray','恢复显示灵动岛');
  await until(()=>island.evaluate('!live.minimized'),'托盘未恢复显示');
  await delay(1100);await native('Visible');
  await enabled();
  await until(()=>island.evaluate('!S.island.autoCycle'),'关闭轮播失败');
  const fixed=await mode();await delay(2200);assert.equal(await mode(),fixed);
  const beforeRestart=await readFile(configFile,'utf8');
  const title=await native('Controller'),processes=[pid];
  for(const state of ['CCOpen','CCClosed']){
    if(state==='CCClosed'){
      await cc.evaluate("xx.win('close');true");await delay(600);
    }
    await native(state);
    await native('Tray','重启星叙');
    const old=pid;
    pid=await until(async()=>{const value=Number(await native('Owner',title));return value&&value!==old&&value;},'重启后没有新实例');
    processes.push(pid);
    await until(async()=>{try{process.kill(old,0);return false;}catch(e){return e.code==='ESRCH';}},'旧进程未退出');
    island=await connect('island');
    if(state==='CCOpen')cc=await connect('cc');
    await native(state);
    assert.equal(await readFile(configFile,'utf8'),beforeRestart);
  }
  return {observed,intervals:[2,5],expandedPaused:true,noticePaused:true,underlyingButtonClicked:true,restoredHit:true,hiddenAndRestored:true,restartPids:processes,configPreserved:true};
}
let result;
try{
  const desk=await connect('desk'), cc=hourlyWeather||quotaLayout?null:await connect('cc');
  if(controlLayout)result=await (await import('./control-layout.mjs')).check({cc,profile,until,delay});
  else if(quotaIsland){
    const island=await connect('island');
    const cases=[];
    for(const [edge,form,agent,icon,five,week,enabled] of [
      ['top','capsule','Codex','codex',82,46,['codex']],
      ['top','capsule','Codex','codex',95,37,['codex','antigravity']],
      ['left','capsule','Claude Code','claude',0,100,['claude']],
      ['top','capsule','Codex','codex',82,46],
      ['top','notch','Claude Code','claude',0,100],
      ['left','capsule','反重力 · Claude / GPT','antigravity',null,15],
      ['right','split','Codex','codex',33,null]
    ]){
      const agents=[{name:'Codex',icon:'codex',five:82,week:46},{name:'Claude Code',icon:'claude',five:0,week:100},{name:'反重力 · Claude / GPT',icon:'antigravity',five:33,week:null}].filter(a=>!enabled||enabled.includes(a.icon));
      Object.assign(agents.find(a=>a.icon===icon),{name:agent,five,week});
      await island.evaluate(`(()=>{
        Object.assign(S.island,{edge:'${edge}',form:'${form}',autoCycle:false,trigger:'click',delay:120,stickerGlobal:true,sticker:'cat'});
        live.quotas=[{agents:${JSON.stringify(agents)}}];live.notice=null;
        activeMode();manualMode='quota0';render();return true;
      })()`);
      await delay(550);
      const info=await island.evaluate(`(()=>{
        const icons=[...document.querySelectorAll('#badge .is-quota-icon')],cap=$('#cap').getBoundingClientRect();
        const fits=icons.every(el=>{const r=el.getBoundingClientRect();return r.width>=29&&r.top>=cap.top-1&&r.left>=cap.left-1&&r.right<=cap.right+1&&r.bottom<=cap.bottom+1});
        const loaded=icons.every(el=>el.querySelector('img')?.naturalWidth>0);
        root.dispatchEvent(new PointerEvent('pointerenter'));
        const inline=$('.quota-inline');
        return {mode:root.dataset.mode,count:icons.length,loaded,fits,inline:inline?.textContent,inlineVisible:inline&&inline.getBoundingClientRect().width>0&&inline.scrollWidth<=$('#second').clientWidth+1};
      })()`);
      await delay(750);
      const detail=await island.evaluate(`(()=>{
        const list=document.querySelector('.quota-list');
        const rows=[...document.querySelectorAll('.quota-list .quota-line')];
        const text=rows.map(row=>row.textContent);
        const visible=opened&&list?.getBoundingClientRect().width>0&&rows.length>0&&list.scrollHeight<=list.clientHeight+1;
        root.dispatchEvent(new PointerEvent('pointerleave'));
        return {visible,text};
      })()`);
      Object.assign(info,detail);
      assert.equal(info.mode,'quota0');
      assert.equal(info.count,agents.length);
      if(agents.length===1){assert.equal(info.inline,'5h'+five+'%周'+week+'%');assert.ok(info.inlineVisible,JSON.stringify(info));}else assert.equal(info.inline,undefined);
      assert.ok(info.loaded&&info.visible&&info.fits,JSON.stringify({edge,form,info}));
      const pct=n=>n==null?'—':n+'%';
      assert.deepEqual(info.text,agents.map(a=>a.name+pct(a.five)+pct(a.week)));
      await delay(450);
      assert.ok(await island.evaluate("!opened&&!document.querySelector('#quotaPanel')"));
      cases.push(info);
    }
    const allSources=await island.evaluate(`(()=>{
      Object.assign(S.island,{edge:'top',form:'capsule',autoCycle:false});
      live.quotas=[{agents:[{name:'Codex',icon:'codex',five:82,week:46},
        {name:'WorkBuddy',icon:'workbuddy',value:'1080 积分'},
        {name:'Cursor · 每月',icon:'summary',value:'剩余 32%'},
        {name:'DeepSeek · API',icon:'api',value:'¥12.00'}]}];
      manualMode='quota0';render();setOpen(true);
      const rows=[...document.querySelectorAll('.quota-list .quota-line')].map(e=>e.textContent);
      const buttons=[...drawer.querySelectorAll('[data-quota-tab]')];
      const shown=buttons.every(b=>!b.hidden);
      live.quotas=[];manualMode=null;render();
      return {rows,shown,hidden:buttons.length===2&&buttons.every(b=>b.hidden)&&!opened&&!document.querySelector('#quotaPanel')};
    })()`);
    assert.ok(allSources.shown&&allSources.hidden,JSON.stringify(allSources));
    assert.deepEqual(allSources.rows,['Codex82%46%','WorkBuddy1080 积分','Cursor · 每月剩余 32%','DeepSeek · API¥12.00']);
    await island.evaluate(`(()=>{
      Object.assign(S.island,{edge:'top',form:'capsule',autoCycle:false});
      live.quotas=[{agents:[
        {name:'反重力 · Gemini',icon:'antigravity',five:81,week:42,collapsed:false},
        {name:'反重力 · Claude / GPT',icon:'antigravity',five:25,week:33,collapsed:true}]}];
      manualMode='quota0';render();
      return true;
    })()`);
    await delay(550);
    const preferred=await island.evaluate(`(()=>{
      const compact=$('.quota-inline')?.textContent;
      setOpen(true);
      const expanded=[...document.querySelectorAll('.quota-list .quota-line')].map(e=>e.textContent);
      setOpen(false);
      return {compact,expanded};
    })()`);
    assert.deepEqual(preferred,{compact:'5h25%周33%',expanded:['反重力 · Gemini81%42%','反重力 · Claude / GPT25%33%']});
    result={cases,allSources,preferred};
  }
  else if(readings){
    await until(()=>desk.evaluate("document.querySelectorAll('.wg[data-t=sys]').length===2"),'缺少系统挂件');
    result=await desk.evaluate(`(()=>{
      LIVE.sys={cpu:38,mem:67,disk:90,down:1048576,up:4096};
      updateSystem();
      const texts=k=>Array.from(qa('[data-k='+k+']'),e=>e.textContent);
      const cpu=texts('cpu'),times=texts('time');
      const mo=new MutationObserver(()=>{});
      mo.observe(L,{childList:true,attributes:true,subtree:true});
      for(let i=0;i<40;i++)updateSystem();
      const writes=mo.takeRecords().length;
      mo.disconnect();
      const previous=structuredClone(S);
      S.widgets[0].vis=false;
      S.widgets[2].vis=false;
      S.sysItems.disk=false;
      renderWidgets(previous);
      LIVE.sys.cpu=57;
      onDesktopLive('sys');
      const changed={cpu:texts('cpu'),disk:texts('disk'),clocks:texts('time').length};
      const before=structuredClone(S);
      S.sysItems.disk=true;
      S.widgets[0].vis=true;
      renderWidgets(before);
      return {cpu,validClocks:times.length===2&&times.every(t=>t&&t===times[0]),
              writes,changed,restored:texts('disk')};
    })()`);
    assert.deepEqual(result,{cpu:['38%','38%'],validClocks:true,writes:0,
                             changed:{cpu:['57%'],disk:[],clocks:1},restored:['90%','90%']});
  }else if(quotaLayout){
    result=await (await import('./quota.mjs')).check({desk,until,root,profile,delay,liveQuota});
  }else if(hourlyWeather){
    result=await desk.evaluate(`(async()=>{
      const root=document.querySelector('[data-id="qa-hourly"]');
      const [a,b]=await Promise.all([xx.weatherRefresh('上海'),xx.weatherRefresh('上海')]);
      if(!a||a.err||a.at!==b?.at)throw Error('未收到同一份上海天气');
      const views=[],credit=[];
      for(const key of ['week','hourly','details','hourly']){
        root.querySelector('[data-a="wx-'+key+'"]').click();
        const area=root.querySelector('[data-k=wxdays]');
        views.push(area.childElementCount);
        credit.push(root.querySelector('[data-a=wx-source]').getBoundingClientRect().width>0);
        if(key==='hourly' && !a.hourly.slice(0,6).every(h=>area.textContent.includes(h.time.slice(11,16))))throw Error('逐时卡片时间不匹配');
      }
      return {source:a.source,days:a.days.length,hours:a.hourly.length,
        supplemented:a.hourly.slice(0,6).some(h=>h.source==='openmeteo'),views,credit,
        sameSnapshot:LIVE.wx['上海'].at===a.at};
    })()`);
    assert.equal(result.source,'cma');assert.equal(result.days,7);assert.ok(result.hours>=6);
    assert.deepEqual(result.views,[7,6,6,6]);assert.ok(result.sameSnapshot);
    assert.deepEqual(result.credit,[false,result.supplemented,false,result.supplemented]);
  }
  else if(extensions)result=await (await import('./extensions.mjs')).check({cc,desk,profile,until,delay});
  else if(nativeRoundtrip){
    const status=async()=>JSON.parse((await promisify(execFile)('pwsh.exe',['-NoProfile','-File',path.join(root,'tests/native-status.ps1'),'-AppId',String(app.pid)],{windowsHide:true})).stdout);
    const initial=await status();assert.ok(initial.frames>0&&initial.visible);
    const interaction=nativeLayout?null:JSON.parse((await promisify(execFile)('pwsh.exe',['-NoProfile','-File',path.join(root,'tests/native-interaction.ps1'),'-AppId',String(app.pid)],{windowsHide:true})).stdout);
    const saved=async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8')).island;
    if(!nativeLayout)await until(async()=>(await saved()).weatherView==='hourly','原生天气页点击未切换到逐时预报');
    await cc.evaluate("go('island','performance')");
    const choose=async(k,v)=>{
      await cc.evaluate(`document.querySelector('[data-seg="island.${k}"] [data-v="${v}"]').click()`);
      await until(async()=>(await saved())[k]===v,'设置未保存 '+k);
    };
    for(const cap of [30,60,120,165,'auto'])await choose('fpsCap',cap);
    await cc.evaluate("go('island','place')");
    const displays=await cc.evaluate('xx.env().displays');
    const placements=[];
    for(const d of displays){
      await cc.evaluate(`(()=>{const el=document.querySelector('select[data-sel="island.display"]');el.value=${JSON.stringify(d.id)};el.dispatchEvent(new Event('change',{bubbles:true}))})()`);
      await until(async()=>(await saved()).display===d.id,'显示器未保存 '+d.id);
      const w=await status();
      assert.ok(w.frames>0&&w.visible);
      assert.deepEqual(w.bounds,w.visualBounds);
      assert.ok(w.dpi>0&&w.dpi===w.visualDpi);
      placements.push({hz:d.hz,dpi:w.dpi,bounds:w.bounds});
    }
    assert.equal(new Set(placements.map(p=>String(p.bounds))).size,displays.length);
    await cc.evaluate("go('island','performance')");
    await choose('renderer','webview');
    const fallback=await connect('island');
    await fallback.evaluate("setOpen(true,'focus')");
    await until(()=>fallback.evaluate("root.dataset.state==='expanded'"),'回退展开失败');
    assert.equal((await status()).frames,0);
    await choose('renderer','native');
    await until(async()=>{const current=await status();return current.frames>0&&current.visible},'未恢复原生窗口');
    const targets=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
    assert.ok(!targets.some(p=>new URL(p.url).searchParams.get('role')==='island'),'回退窗口未释放');
    const views=await desk.evaluate(`(async()=>{
      const root=document.querySelector('[data-id="qa-weather"]');
      const observed=[];
      const city='';
      LIVE.wx[city]={city,code:1,temp:18,hum:61,sunrise:'06:40',sunset:'18:20',days:Array.from({length:7},(_,i)=>({d:'2026-12-2'+i,weekday:'周一',min:5,max:21,code:1})),hourly:Array.from({length:6},(_,i)=>({time:'2026-12-20T1'+i+':00',code:0,temp:18}))};
      updateWeather();
      for(const key of ['week','hourly','details','week']){
        root.querySelector('[data-a="wx-'+key+'"]').click();
        observed.push(root.querySelector('[data-k=wxdays]').childElementCount);
      }
      return observed;
    })()`);
    assert.deepEqual(views,[7,6,6,7]);
    result={interaction,placements,frames:initial.frames,capSettings:true,fallback:true,release:true,views};
  }
  else if(nativeTodo){
    const script=path.join(root,'tests','todo-input.ps1');
    const saved=async text=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8')).todos.some(t=>t.t===text);
    for(const [role,page] of [['desk',desk],['deskTop',await connect('deskTop')]]){
      const name='原生待办'+role;
      await page.evaluate("window.todoInputEvents=[];for(const k of ['focusin','focusout','keydown','input','pointerdown'])document.addEventListener(k,e=>todoInputEvents.push([k,e.target.dataset?.k||e.target.tagName,e.key||e.data||'']),true);window.addEventListener('error',e=>todoInputEvents.push(['error',e.message]))");
      for(const edit of [false,true]){
        const selector=edit?'[data-a=todoText]':'[data-k=tin]';
        const pos=await until(()=>page.evaluate(`(()=>{
          const el=Array.from(document.querySelectorAll(${JSON.stringify(selector)})).find(el=>${edit?'el.textContent==='+JSON.stringify(name):'true'});
          if(!el)return null;
          const r=el.getBoundingClientRect(),x=r.left+Math.min(12,r.width/2),y=r.top+r.height/2;
          if(!el.contains(document.elementFromPoint(x,y)))return null;
          return [x,y].map(v=>Math.round(v*devicePixelRatio));
        })()`),role+' 待办输入区域未就绪');
        const args=['-NoProfile','-ExecutionPolicy','Bypass','-File',script,'-AppId',String(app.pid),'-Role',role,'-X',String(pos[0]),'-Y',String(pos[1]),'-Text',name+(edit?'修改':'')];
        if(edit)args.push('-DoubleClick');
        try{
          await promisify(execFile)('powershell.exe',args,{windowsHide:true,timeout:30000});
          await until(()=>saved(name+(edit?'修改':'')),role+' 输入或回车保存失败');
        }
        catch(error){throw Error(error.message+' '+JSON.stringify(await page.evaluate("({active:document.activeElement.outerHTML.slice(0,130),value:document.activeElement.value,focused:document.hasFocus(),events:todoInputEvents.filter(e=>!e[0].startsWith('focus')).slice(-24),items:S.todos.map(row=>row.t)})")));}
        if(edit)assert.equal(await saved(name),false);
      }
    }
    result={desktopAdd:true,desktopEdit:true,pinnedAdd:true,pinnedEdit:true,nativeKeyboard:true};
  }
  else if(configParity)result=await (await import('./config-parity.mjs')).check({cc,profile,cfg,appId:app.pid,until});
  else if(edges)result=await checkEdges(cc);
  else if(parity)result=await (await import('./coach-mail-history.mjs')).check({cc,island:await connect('island'),until,profile});
  else if(rotation)result=await checkRotation(cc);
  else if(batteryAlerts)result=await checkBattery();
  else if(coverSeed){
    const hasArt=await until(()=>desk.evaluate("xx.env().media?.artist==='XingXu fixture' && xx.env().media.thumbUrl"),'未收到测试播放器封面');
    const colors=await Promise.all([desk,cc].map(page=>page.evaluate('xx.coverSeed('+JSON.stringify(hasArt)+')')));
    assert.match(colors[0],/^#[0-9a-f]{6}$/i);
    assert.equal(colors[0],colors[1]);
    assert.equal(await cc.evaluate('xx.coverSeed('+JSON.stringify(hasArt)+')'),colors[0]);
    result={coverSeed:colors[0],twoWindowsAgree:true};
  }
  else if(inspect)result=await checkWidgets(desk);
  else if(idle){
    const island=await connect('island');
    await delay(12000);
    const currentTime=()=>desk.evaluate("document.querySelector('[data-k=time]').textContent");
    const before=await currentTime();
    assert.ok(before);
    await until(async()=>await currentTime()!==before,'空闲后时钟停止更新');
    await island.evaluate("document.getElementById('capInner').click()");
    await until(()=>island.evaluate("root.dataset.state==='expanded'"),'空闲后灵动岛未展开');
    await island.evaluate("document.querySelector('button[data-tab=focus]').click()");
    await until(()=>island.evaluate("!document.getElementById('focus').hidden"),'灵动岛展开后专注面板不可用');
    await island.evaluate("document.getElementById('fold').click()");
    await until(()=>island.evaluate("root.dataset.state==='collapsed'"),'灵动岛未收起');
    console.log(JSON.stringify({clockAfterIdle:true,islandExpandFocusFold:true}));
  }
  if(!controlLayout&&!readings&&!quotaLayout&&!hourlyWeather&&!extensions&&!nativeRoundtrip&&!edges&&!inspect&&!coverSeed&&!batteryAlerts&&!rotation&&!parity&&!configParity&&!nativeTodo){
    if(glass)await checkGlass(desk,cc);
    else await checkEditor(desk,cc);
  }
}catch(error){
  console.error(error.message);
  throw error;
}finally{
  for(const ws of sockets)ws.close();
  const stop=spawn(exe,['--quit',...profileArgs],{windowsHide:true,stdio:'ignore'});
  await new Promise(resolve=>stop.once('exit',resolve));
  const timer=delay(15000,'timeout',{ref:false});
  if(await Promise.race([closed,timer])!==0){
    if(app.exitCode===null)app.kill();
    throw Error('编辑测试实例未正常退出');
  }
}
console.log(JSON.stringify(result??(glass?{customFrostSource:true,globalFrostToggle:true,customWidgetColor:true,systemWallpaperReset:true,profile}:{webViewComposition:true,crossWindowUpdate:true,todoSaved:true,nativeFilePicker:true,folderEscape:true,folderOutsidePress:true,quitWithOpenDialog:true,profile})));
