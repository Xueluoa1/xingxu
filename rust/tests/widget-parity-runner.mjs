import assert from 'node:assert/strict';
import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {copyFile,cp,mkdir,mkdtemp,readFile,rm,stat,writeFile} from 'node:fs/promises';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath,pathToFileURL} from 'node:url';

const project=fileURLToPath(new URL('../',import.meta.url));
const original=path.resolve(project,'../app');
const electron=process.env.XINGXU_TEST_ELECTRON||path.join(project,'target/widget-parity/electron/electron.exe');
const rust=process.env.XINGXU_TEST_EXE||path.join(project,'dist','星叙.exe');
const appData=process.env.APPDATA;

export async function until(fn,label,timeout=15000){
  const end=Date.now()+timeout;
  do {const result=await fn();if(result)return result;await delay(90);} while(Date.now()<end);
  throw Error(label);
}

async function freePort(){
  const listener=net.createServer();
  await new Promise((resolve,reject)=>listener.once('error',reject).listen(0,'127.0.0.1',resolve));
  const port=listener.address().port;
  await new Promise(resolve=>listener.close(resolve));
  return port;
}

// Exercise dragging on the isolated copy if the user's lyrics are covering
// controls in the FPS or launcher widget. The daily layout is never written.
export async function uncoverMeters(desk,configFile){
  const info=await desk.evaluate(`(()=>{
    const el=document.querySelector('.wg[data-t=lyrics]');
    if(!el)return null;
    const r=el.getBoundingClientRect();
    const covered=['fps','sysentry'].some(t=>{
      const b=document.querySelector('.wg[data-t='+t+']').getBoundingClientRect();
      return b.left<r.right&&b.right>r.left&&b.top<r.bottom&&b.bottom>r.top;
    });
    return covered&&{x:r.left+38,y:r.top+18,left:r.left,top:r.top,id:el.dataset.id};
  })()`);
  if(!info)return false;
  const {x,y}=info;
  const dx=480-info.left,dy=35-info.top;
  const move=(type,amount,buttons)=>desk.send('Input.dispatchMouseEvent',{
    type,x:x+dx*amount,y:y+dy*amount,button:'left',buttons,clickCount:1,modifiers:1
  });
  await move('mousePressed',0,1);
  for(const step of [.1,.5,1])await move('mouseMoved',step,1);
  await move('mouseReleased',1,0);
  await until(async()=>{
    const w=JSON.parse(await readFile(configFile,'utf8')).widgets.find(w=>w.id===info.id);
    return w.x>=479&&await desk.evaluate(`(()=>{
      const r=document.querySelector('.wg[data-t=lyrics]').getBoundingClientRect();
      return Math.abs(r.left-480)<2&&Math.abs(r.top-35)<2;
    })()`);
  },'歌词拖动后的位置或保存结果错误',4000).catch(async e=>{
    const w=JSON.parse(await readFile(configFile,'utf8')).widgets.find(w=>w.id===info.id);
    const rect=await desk.evaluate("document.querySelector('.wg[data-t=lyrics]').getBoundingClientRect().toJSON()");
    throw Error(e.message+' '+JSON.stringify({x:w.x,y:w.y,rect,dx,dy}));
  });
  console.log('测试副本已拖开重叠歌词并核对位置');
  return true;
}

async function connection(target){
  const ws=new WebSocket(target.webSocketDebuggerUrl),jobs=new Map();let serial=0;
  await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
  ws.onmessage=({data})=>{
    const msg=JSON.parse(data),job=jobs.get(msg.id);
    if(!job)return;
    clearTimeout(job.timer);jobs.delete(msg.id);
    if(msg.error)job.reject(Error(msg.error.message));else job.resolve(msg.result);
  };
  const send=(method,params={})=>new Promise((resolve,reject)=>{
    const id=++serial,timer=setTimeout(()=>{jobs.delete(id);reject(Error(method+' timeout'));},15000);
    jobs.set(id,{resolve,reject,timer});ws.send(JSON.stringify({id,method,params}));
  });
  const evaluate=async expression=>{
    const r=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);
    return r.result.value;
  };
  const click=async(selector,{button='left',count=1}={})=>{
    const position=await until(()=>evaluate('(()=>{const el=document.querySelector('+JSON.stringify(selector)+');if(!el)return false;const r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)return false;const x=r.left+r.width/2,y=r.top+r.height/2;return el.contains(document.elementFromPoint(x,y))&&{x,y}})()'),'点击目标未就绪 '+selector).catch(async e=>{
      const hit=await evaluate('(()=>{const el=document.querySelector('+JSON.stringify(selector)+');if(!el)return null;const r=el.getBoundingClientRect(),p=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return {rect:r.toJSON(),viewport:[innerWidth,innerHeight],at:p?.tagName,cls:p?.className?.toString(),pointer:getComputedStyle(el).pointerEvents}})()');
      throw Error(e.message+' '+JSON.stringify(hit));
    });
    const buttons=button==='right'?2:1;
    await send('Input.dispatchMouseEvent',{type:'mouseMoved',...position});
    for(let clickCount=1;clickCount<=count;clickCount++){
      await send('Input.dispatchMouseEvent',{type:'mousePressed',...position,button,buttons,clickCount});
      await send('Input.dispatchMouseEvent',{type:'mouseReleased',...position,button,buttons:0,clickCount});
    }
  };
  return {send,evaluate,click,isOpen:()=>ws.readyState===WebSocket.OPEN,close:()=>ws.close()};
}

async function copyLayout(profile){
  const current=JSON.parse(await readFile(path.join(appData,'XingXu-Rust/config.json'),'utf8'));
  // Only the 15 visible widget instances and their appearance belong in the fixture.
  const cfg=JSON.parse(await readFile(path.join(project,'assets/defaults.json'),'utf8'));
  for(const key of ['clock','ly','preset','sysItems','widgets','settings'])cfg[key]=current[key];
  cfg.widgets=cfg.widgets.filter(w=>w.vis);
  assert.equal(cfg.widgets.length,15,'当前可见插件数已变化');
  Object.assign(cfg.on,{tb:false,tbw:false,island:false,dlyric:current.on.dlyric,widgets:true});
  Object.assign(cfg.settings,{auto:false,fpsRecord:false,fullpause:false});
  cfg.todos=[];
  const sources=new Set();
  let data=JSON.stringify(cfg,(key,value)=>{
    if(typeof value!=='string'||!value.startsWith('file:///'))return value;
    const url=new URL(value),file=fileURLToPath(url);
    for(const dir of ['XingXu','XingXu-Rust']){
      const rel=path.relative(path.join(appData,dir),file);
      if(!/^(img|icons)[\\/][^\\/]+$/i.test(rel))continue;
      sources.add(file);
      const dest=pathToFileURL(path.join(profile,rel));dest.search=url.search;dest.hash=url.hash;
      return dest.href;
    }
    return value;
  });
  for(const file of sources){
    const sub=path.basename(path.dirname(file)),dir=path.join(profile,sub);
    await mkdir(dir,{recursive:true});await copyFile(file,path.join(dir,path.basename(file)));
  }
  return JSON.parse(data);
}

async function originalApp(scratch){
  const dir=path.join(scratch,'original');
  await cp(original,dir,{recursive:true});
  await stat(path.join(dir,'node_modules/koffi')).catch(()=>{throw Error('请先在 app 目录安装依赖');});
  // Isolate Windows taskbar integration and global hotkeys. Keep the original
  // desktop, preload, IPC and persistence code intact.
  const main=path.join(dir,'main.js'),src=await readFile(main,'utf8');
  const marker="const ttb = new TTB(path.join(__dirname, 'ttb'), path.join(UD, 'ttb-backup.json'));";
  assert.ok(src.includes(marker)&&src.includes('function shortcuts() {'));
  await writeFile(main,src.replace(marker,marker+"\nif(app.isPackaged||!process.env.XX_UD||UD!==process.env.XX_UD)throw Error('isolated test profile required');\nObject.assign(ttb,{available:()=>true,resolve:()=>({}),backupExternal(){},writeCfg(){},ensureRunning(){},restore(){},reapply(tb,opt){return this.apply(tb,opt)}}); tbc.set=()=>{};tbc.setThemeOnly=async()=>{};").replace('function shortcuts() {','function shortcuts() { return;'));
  return dir;
}

export async function runBoth({name,prepare,check}){
  const engines=process.env.XINGXU_PARITY_ENGINE?[process.env.XINGXU_PARITY_ENGINE]:['Electron','Rust'];
  for(const engine of engines){
    assert.ok(['Electron','Rust'].includes(engine));
    const scratch=await mkdtemp(path.join(os.tmpdir(),'xingxu-widget-parity-'));
    const profile=path.join(scratch,'profile'),configFile=path.join(profile,'config.json');
    await mkdir(profile);
    let app,done;const pages=new Map();
    try {
      const cfg=await copyLayout(profile);
      await prepare?.({engine,profile,cfg});
      await writeFile(configFile,JSON.stringify(cfg));
      const port=await freePort(),flags=['--remote-debugging-address=127.0.0.1','--remote-debugging-port='+port];
      const env={...process.env};let args;
      if(engine==='Rust'){
        env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=flags.join(' ');
        args=['--profile',profile];
      }else{
        Object.assign(env,{XX_DEBUG:'1',XX_UD:profile,NODE_PATH:path.resolve(project,'../app/node_modules')});
        args=[await originalApp(scratch),...flags];
      }
      app=spawn(engine==='Rust'?rust:electron,args,{env,cwd:project,windowsHide:true,stdio:['ignore','pipe','pipe']});
      let startup='';let targets=[];
      for(const stream of [app.stdout,app.stderr])stream.on('data',chunk=>{
        for(const line of String(chunk).split(/\r?\n/))if(/uncaught|error:|module not found|cannot find|devtools listening|failed to load/i.test(line))startup=(startup+' '+line).slice(-1200);
      });
      done=new Promise(resolve=>{app.once('exit',resolve);app.once('error',resolve);});
      const page=async role=>{
        if(pages.get(role)?.isOpen())return pages.get(role);
        const target=await until(async()=>{
          if(app.exitCode!==null)throw Error(engine+' 启动失败 '+app.exitCode);
          try{
            const list=await (await fetch('http://127.0.0.1:'+port+'/json/list',{signal:AbortSignal.timeout(1200)})).json();
            targets=list.filter(p=>p.type==='page').map(p=>new URL(p.url).pathname.split('/').pop());
            return list.find(p=>p.type==='page'&&new URL(p.url).searchParams.get('role')===role);
          }catch{return false;}
        },engine+' '+role+' 窗口未创建',30000).catch(e=>{throw Error(e.message+' '+JSON.stringify(targets)+' '+startup);});
        const client=await connection(target);pages.set(role,client);
        await until(()=>client.evaluate("document.readyState==='complete'&&!!window.xx"),role+' 未就绪');
        return client;
      };
      const desk=await page('desk');
      await until(()=>desk.evaluate("!!document.querySelector('#layer>.wg')"),engine+' 桌面未显示');
      const result=await check({engine,profile,cfg,desk,page,app,configFile});
      console.log(JSON.stringify({name,engine,result}));
    }catch(error){
      console.error(engine,error.message);
      throw error;
    }finally{
      if(app?.pid&&app.exitCode===null){
        if(engine==='Rust'){
          await promisify(execFile)(rust,['--quit','--profile',profile],{windowsHide:true,timeout:18000}).catch(()=>{});
        }else{
          const ui=pages.values().next().value;
          if(ui)await ui.evaluate('window.xx.quit();true').catch(()=>{});
        }
        if(!await Promise.race([done.then(()=>true),delay(6500,false,{ref:false})])){
          app.kill();await done;
          throw Error(engine+' 测试进程未能正常退出');
        }
      }
      for(const ui of pages.values())ui.close();
      await rm(scratch,{force:true,recursive:true,maxRetries:8,retryDelay:200}).catch(error=>{
        if(error.code!=='EBUSY')throw error;
        console.warn('临时目录仍被系统占用',scratch);
      });
    }
  }
}
