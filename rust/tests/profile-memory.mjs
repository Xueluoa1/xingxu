import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {execFile,spawn} from 'node:child_process';
import {cp,copyFile,readFile,writeFile,mkdir,mkdtemp,realpath,rm,stat} from 'node:fs/promises';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {promisify} from 'node:util';

const run=promisify(execFile);
const project=fileURLToPath(new URL('../',import.meta.url));
const electron=process.argv[2], rust=process.argv[3];
assert.ok(electron&&rust,'用法：node tests/profile-memory.mjs <electron.exe> <星叙.exe> [--probe Electron|Rust]');
const single=process.argv.includes('--engine')&&process.argv[process.argv.indexOf('--engine')+1];
if(single)assert.ok(['Electron','Rust'].includes(single));
const effects=process.argv.includes('--isolate-effects');
const idle=process.argv.includes('--idle');
const installedCheck=process.argv.includes('--installed-check');
const cpuSamples=installedCheck||idle;
const diagnose=process.argv.includes('--diagnose');
const baseline=process.argv.includes('--baseline')&&process.argv[process.argv.indexOf('--baseline')+1];
const {measure,observe,observations}=await import('./idle-profile.mjs');
const controlOnly=process.argv.includes('--control-only');
const quick=process.argv.includes('--short');
const probe=process.argv.includes('--probe')&&process.argv[process.argv.indexOf('--probe')+1];
const resume=process.argv.includes('--resume')&&process.argv[process.argv.indexOf('--resume')+1];
const profileRoot=path.join(process.env.APPDATA,'XingXu-Rust');
const tempParent=await realpath(os.tmpdir());
const temp=await mkdtemp(path.join(tempParent,'xingxu-profile-benchmark-'));
const orig=path.join(temp,'app'), snapshot=path.join(temp,'snapshot'), playerDir=path.join(temp,'XingXu-Memory-Test');
const working={cwd:project,windowsHide:true};
const title=path.basename(playerDir)+'-A', artist='XingXu fixture';
const rows=[];
const result=path.join(project,'target',path.basename(temp)+'.json');
const hash=async file=>createHash('sha256').update(await readFile(file)).digest('hex');
const metadata={rounds:probe?1:3,seconds:probe?0:quick?15:30,warmupMs:quick?18000:60000,settleMs:quick?12000:16000,isolatedMailAndClipboard:true};
if(idle){assert.ok((!resume||!diagnose)&&!controlOnly&&!probe);Object.assign(metadata,{idle,diagnose,rounds:diagnose?1:3,seconds:diagnose?16:30,warmupMs:15000,settleMs:5000});}
if(effects){assert.ok(idle&&diagnose&&single==='Rust');metadata.rounds=4;metadata.seconds=14;metadata.warmupMs=10500;}
if(installedCheck){
  assert.ok(!probe&&!idle&&!diagnose&&!effects&&!baseline);
  Object.assign(metadata,{installedCheck:true,warmupMs:14000,settleMs:6000,seconds:16});
}
if(process.argv.includes('--single-round')){
  assert.ok(installedCheck&&!resume,'单轮抽测仅用于已安装版本的新测试');
  metadata.rounds=1;
}
if(process.argv.includes('--two-rounds')){
  assert.ok(installedCheck&&!single&&!controlOnly&&!process.argv.includes('--single-round'));
  metadata.rounds=2;
}
if(controlOnly){assert.ok(!resume,'控制中心场景需单独采样');metadata.controlOnly=true;}
const save=()=>writeFile(result,JSON.stringify({metadata,rows},null,2));
const ps=(args,timeout=90000)=>run('pwsh.exe',['-NoProfile',...args],{...working,timeout});
async function until(fn,label,timeout=25000){
  const end=Date.now()+timeout;
  do{if(await fn())return;await sleep(350);}while(Date.now()<end);
  throw Error(label);
}
async function portNumber(){
  const s=net.createServer().listen(0,'127.0.0.1');
  await new Promise(resolve=>s.once('listening',resolve));
  const port=s.address().port;await new Promise(resolve=>s.close(resolve));return port;
}
async function connect(port,role){
  let target;
  await until(async()=>{
    try{
      const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list',{signal:AbortSignal.timeout(1500)})).json();
      target=pages.find(p=>new URL(p.url).searchParams.get('role')===role);
      return !!target;
    }catch{return false;}
  },'未找到测试页面 '+role);
  const ws=new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
  const pending=new Map();let serial=0;
  ws.onmessage=({data})=>{
    const msg=JSON.parse(data),job=pending.get(msg.id);if(!job)return;
    pending.delete(msg.id);clearTimeout(job.timer);
    if(msg.error||msg.result.exceptionDetails)job.reject(Error(msg.error?.message||msg.result.exceptionDetails.exception?.description||'页面脚本错误'));
    else job.resolve(job.raw?msg.result:msg.result.result.value);
  };
  return {role,close:()=>ws.close(),send:method=>new Promise((resolve,reject)=>{
    const id=++serial, timer=setTimeout(()=>{pending.delete(id);reject(Error(method))},10000);
    pending.set(id,{resolve,reject,timer,raw:true});ws.send(JSON.stringify({id,method}));
  }),eval:expression=>new Promise((resolve,reject)=>{
    const id=++serial;
    const timer=setTimeout(()=>{pending.delete(id);reject(Error('页面状态读取超时'));},10000);
    pending.set(id,{resolve,reject,timer});
    ws.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,awaitPromise:true,returnByValue:true}}));
  })};
}
async function prepare(){
  await mkdir(path.dirname(result),{recursive:true});
  await mkdir(snapshot);
  const sourceConfig=await readFile(path.join(profileRoot,'config.json'),'utf8');
  const safe=JSON.parse(sourceConfig);
  Object.assign(safe.island,{mailboxes:[],otpAlerts:false,clipboardEnabled:false});
  await writeFile(path.join(snapshot,'config.json'),JSON.stringify(safe));
  metadata.sourceConfigSha256=createHash('sha256').update(sourceConfig).digest('hex');
  for(const name of ['img','icons','fps','lyrics']){
    const from=path.join(profileRoot,name);
    if(await stat(from).catch(()=>null))await cp(from,path.join(snapshot,name),{recursive:true});
  }
  const source=path.resolve(project,'../app');
  await cp(source,orig,{recursive:true});
  await stat(path.join(orig,'node_modules/koffi')).catch(()=>{throw Error('请先在 app 目录安装依赖');});
  // Exercise the original appearance calculation without reconfiguring the
  // user's shared helper, changing the system theme or acquiring global hotkeys.
  const main=path.join(orig,'main.js'), js=await readFile(main,'utf8');
  const line="const ttb = new TTB(path.join(__dirname, 'ttb'), path.join(UD, 'ttb-backup.json'));";
  assert.ok(js.includes(line));
  await writeFile(main,js.replace(line,line+'\n'+[
    'if(app.isPackaged||!process.env.XX_UD||UD!==process.env.XX_UD)throw Error("benchmark profile required");',
    'Object.assign(ttb,{available:()=>true,resolve:()=>({}),backupExternal(){},writeCfg(){},ensureRunning(){},restore(){},reapply(tb,opt){return this.apply(tb,opt)}});',
    'tbc.set=()=>{};tbc.setThemeOnly=async()=>{};',
  ].join('\n')).replace('function shortcuts() {','function shortcuts() { return;'));
  await writeFile(path.join(temp,'driver.cjs'),"module.exports=()=>{const fs=require('fs'),p=require('path'),a=require('electron').app;const f=p.join(a.getPath('userData'),'quit-test');const timer=setInterval(()=>{if(fs.existsSync(f)){clearInterval(timer);a.quit()}},200)}");
  await mkdir(playerDir);
  const fx=path.join(process.env.SystemRoot,'Microsoft.NET/Framework64/v4.0.30319');
  const refs=['Windows.Foundation','Windows.Media','Windows.Storage'].map(n=>path.join(process.env.SystemRoot,'System32/WinMetadata',n+'.winmd'));
  refs.push(...['System.Runtime.WindowsRuntime.dll','System.Runtime.dll','System.Runtime.InteropServices.WindowsRuntime.dll'].map(n=>path.join(fx,n)));
  await run(path.join(fx,'csc.exe'),['/nologo','/target:winexe','/platform:x64','/out:'+path.join(playerDir,'MediaFixture.exe'),...refs.map(f=>'/r:'+f),path.join(project,'tests/MediaFixture.cs')],working);
  const wave=Buffer.alloc(44+8000*2*240);
  wave.write('RIFF');wave.writeUInt32LE(wave.length-8,4);wave.write('WAVEfmt ',8);wave.writeUInt32LE(16,16);
  wave.writeUInt16LE(1,20);wave.writeUInt16LE(1,22);wave.writeUInt32LE(8000,24);wave.writeUInt32LE(16000,28);
  wave.writeUInt16LE(2,32);wave.writeUInt16LE(16,34);wave.write('data',36);wave.writeUInt32LE(wave.length-44,40);
  await writeFile(path.join(playerDir,'silence.wav'),wave);await copyFile(path.join(project,'assets/logo.png'),path.join(playerDir,'cover.png'));
  metadata.configSha256=await hash(path.join(snapshot,'config.json'));
  metadata.hashes={Electron:await hash(electron),Rust:single==='Electron'?null:await hash(rust)};
  if(baseline){assert.ok(idle&&!single);metadata.hashes.Baseline=await hash(baseline);}
  const shared=await ps(['-Command',"$p=@(Get-Process -Name TranslucentTB -ErrorAction Stop);if($p.Count -ne 1){throw '需要唯一的现有任务栏助手'};$p[0].Id"]);
  metadata.helperId=Number(shared.stdout.trim());assert.ok(metadata.helperId>0);
}
async function cloneProfile(profile){
  await cp(snapshot,profile,{recursive:true});
  const cfg=JSON.parse(await readFile(path.join(snapshot,'config.json'),'utf8'));
  // No mailbox logins, authorizations or system clipboard history in test instances.
  Object.assign(cfg.island,{mailboxes:[],otpAlerts:false,clipboardEnabled:false});
  const remapped=JSON.stringify(cfg,(key,value)=>{
    if(typeof value!=='string'||!value.startsWith('file:///'))return value;
    const url=new URL(value),file=fileURLToPath(url);
    let sub=path.relative(profileRoot,file);
    if(sub.startsWith('..'))sub=path.relative(path.join(process.env.APPDATA,'XingXu'),file);
    if(!/^(img|icons)[\\/]/i.test(sub))return value;
    const out=pathToFileURL(path.join(profile,sub));out.search=url.search;out.hash=url.hash;return out.href;
  });
  await writeFile(path.join(profile,'config.json'),remapped);
  const lrc=Array.from({length:80},(_,i)=>'['+String(Math.floor(i*3/60)).padStart(2,'0')+':'+String(i*3%60).padStart(2,'0')+'.00]星叙内存测试 '+(i+1)).join('\n');
  await mkdir(path.join(profile,'lyrics'),{recursive:true});
  for(const track of [title,path.basename(playerDir)+'-B']){
    const key=Buffer.from(track+'|'+artist).toString('base64url').slice(0,120);
    await writeFile(path.join(profile,'lyrics',key+'.lrc'),lrc);
  }
  return cfg.widgets.filter(w=>w.vis&&(!['lyrics'].includes(w.type)||cfg.on.dlyric)).map(w=>w.id);
}
function child(exe,args,options={}){
  const proc=spawn(exe,args,{...working,stdio:'ignore',...options});
  const done=new Promise((resolve,reject)=>{proc.once('error',reject);proc.once('exit',resolve)});
  return {proc,done};
}
async function endChild(instance,request){
  if(!instance||instance.proc.exitCode!==null)return;
  await request();
  if(await Promise.race([instance.done.then(()=>true),sleep(12000,false,{ref:false})]))return;
  instance.proc.kill();await instance.done;throw Error('测试子进程没有按时退出');
}
async function recoverLaunches(){
  if(!resume)return;
  assert.match(resume,/^xingxu-profile-benchmark-[A-Za-z0-9]+\.json$/);
  const old=JSON.parse(await readFile(path.join(project,'target',resume),'utf8'));
  // Extend a complete installed-check pass with a second, reversed pass.
  if(metadata.rounds===2&&old.metadata.rounds===1){
    assert.ok(old.metadata.installedCheck&&old.rows.length===8);
  }else assert.equal(old.metadata.rounds,metadata.rounds);
  for(const key of ['seconds','configSha256','hashes','helperId','warmupMs','settleMs','isolatedMailAndClipboard'])assert.deepEqual(old.metadata[key],metadata[key]);
  if(installedCheck){
    assert.ok(old.metadata.installedCheck&&!controlOnly&&!old.metadata.controlOnly);
    assert.equal(metadata.sourceConfigSha256,old.metadata.sourceConfigSha256);
  }
  if(idle){
    assert.ok(old.metadata.idle&&!old.metadata.diagnose);
    assert.equal(old.metadata.sourceConfigSha256,metadata.sourceConfigSha256);
    for(const row of old.rows){
      assert.ok(row.cpu?.changes===0&&row.cpu.seconds>=metadata.seconds&&!row.expanded&&!row.music);
      assert.ok(!rows.some(r=>r.round===row.round&&r.engine===row.engine));
      rows.push(row);
    }
    metadata.widgets=old.metadata.widgets;metadata.imageCounts=old.metadata.imageCounts;
    metadata.reusedLaunches=rows.length;
    return;
  }
  for(const engine of ['Electron','Rust']){
    for(let round=1;round<=metadata.rounds;round++){
      const batch=old.rows.filter(r=>r.engine===engine&&r.round===round);
      const states=new Set(batch.map(r=>r.music+'/'+r.expanded));
      if(batch.length===4&&states.size===4&&(!installedCheck||batch.every(r=>r.cpu?.changes===0)))rows.push(...batch);
    }
  }
  metadata.widgets=old.metadata.widgets;metadata.imageCounts=old.metadata.imageCounts;
  metadata.reusedLaunches=rows.length/4;
}
async function test(engine,round,trial=1){
  const profile=path.join(temp,engine+'-'+round+'-'+trial);
  const ids=await cloneProfile(profile),port=await portNumber(),isRust=engine!=='Electron', binary=engine==='Baseline'?baseline:rust;
  const env={...process.env};
  const flags=['--remote-debugging-address=127.0.0.1','--remote-debugging-port='+port];
  // Keep both control-center renderers active if the operator covers a test window.
  if(controlOnly)flags.push('--disable-backgrounding-occluded-windows','--disable-features=CalculateNativeWinOcclusion');
  if(isRust)env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=flags.join(' ');
  else Object.assign(env,{XX_DEBUG:'1',XX_UD:profile,XX_DRIVE:path.join(temp,'driver.cjs'),NODE_PATH:path.resolve(project,'../app/node_modules')});
  const visibility=controlOnly?[]:['--hidden'];
  const app=child(isRust?binary:electron,isRust?[...visibility,'--profile',profile]:[orig,...visibility,...flags],{env,stdio:['ignore','pipe','pipe']});
  let startupError='';
  for(const stream of [app.proc.stdout,app.proc.stderr])stream.on('data',chunk=>{
    const line=String(chunk).split(/\r?\n/).find(v=>/Error:|Cannot find module|uncaught exception/i.test(v));
    if(line)startupError=line.slice(0,240);
  });
  const pages=[];let player;
  try{
    const island=await connect(port,'island');pages.push(island);
    const roles=['desk'];
    const cfg=JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
    if(cfg.widgets.some(w=>ids.includes(w.id)&&(w.top||w.type==='lyrics'&&cfg.ly.top)))roles.push('deskTop');
    const observed=[];
    for(const role of roles){
      const page=await connect(port,role);pages.push(page);
      await until(()=>page.eval("document.readyState==='complete'&&typeof S==='object'"),'桌面未加载');
      const view=await page.eval("(async()=>{const all=[...document.querySelectorAll('#layer>.wg')];const imgs=all.map(e=>e.querySelector(':scope>.wimg')).filter(Boolean);for(const el of imgs){const im=new Image();im.src=JSON.parse(el.style.backgroundImage.slice(4,-1));await im.decode()}return {ids:all.map(e=>e.dataset.id),images:imgs.length}})()");
      observed.push(...view.ids);
      metadata.imageCounts??={};metadata.imageCounts[role]=view.images;
    }
    assert.deepEqual(observed.sort(),ids.sort(),'渲染插件与原配置不一致');metadata.widgets=ids.length;
    if(cfg.on.tbw){const bar=await connect(port,'bar');pages.push(bar);await until(()=>bar.eval("!!document.querySelector('.tw')"),'任务栏挂件未显示');}
    if(effects){
      await until(()=>island.eval("document.readyState==='complete'&&typeof opened==='boolean'"),'灵动岛未初始化');
      const apply=async (role,css)=>pages.find(p=>p.role===role).eval("document.head.appendChild(document.createElement('style')).textContent="+JSON.stringify(css));
      if([2,4].includes(round))await apply('desk','.sysrow .bar>i{transition:none!important}');
      if(round>=3)await apply('island','#island .sticker-art{animation:none!important}');
    }
    const snapshotState=()=>island.eval("({expanded:opened,state:root.dataset.state,mode:root.dataset.mode,tab,visible:!document.hidden&&!LIVE.paused,playing:!!LIVE.media?.playing,fixture:LIVE.media?.artist==='XingXu fixture'&&LIVE.media?.title==="+JSON.stringify(title)+",cover:!!LIVE.media?.thumbUrl,rawThumb:!!LIVE.media?.thumb,coverDecoded:document.querySelector('#recordCover')?.naturalWidth>0,lyrics:LIVE.lines.length,position:mediaPos(),pageVisible:!opened||!!document.querySelector('#deck article[data-page=music]:not([hidden])')})");
    await until(()=>island.eval("document.readyState==='complete'&&typeof opened==='boolean'"),'岛未加载');
    const cc=controlOnly?await connect(port,'cc'):null;
    const visibleHome=()=>cc.eval("document.readyState==='complete'&&!document.hidden&&!!document.querySelector('[data-go=home]')&&document.body.innerText.length>30");
    if(cc){pages.push(cc);await until(visibleHome,'未显示控制中心');}
    await sleep(probe?3000:metadata.warmupMs);
    for(const music of idle||controlOnly?[false]:[false,true]){
      if(music){
        await rm(path.join(playerDir,'stop'),{force:true});
        for(let attempt=1;attempt<=2;attempt++){
          player=child(path.join(playerDir,'MediaFixture.exe'),['--benchmark']);
          try{
            await until(async()=>{const s=await snapshotState();return s.playing&&s.fixture&&s.cover&&s.lyrics===80;},'未识别测试媒体',25000);
            break;
          }catch(e){
            if(attempt===2)throw Error(engine+' 未识别测试曲目、封面或歌词 '+JSON.stringify(await snapshotState()),{cause:e});
            await endChild(player,()=>writeFile(path.join(playerDir,'stop'),'1'));
            await sleep(2500);await rm(path.join(playerDir,'stop'),{force:true});
          }
        }
      }
      for(const expanded of idle||controlOnly?[false]:round===2?[true,false]:[false,true]){
        let accepted=false;
        for(let attempt=1;attempt<=4&&!accepted;attempt++){
          await island.eval(expanded?"setOpen(true,'music')":"setOpen(false)");
          const valid=s=>s.visible&&(!idle||s.mode===cfg.island.compact)&&s.expanded===expanded&&s.state===(expanded?'expanded':'collapsed')&&(!expanded||s.tab==='music'&&s.pageVisible)
            &&(music?s.playing&&s.fixture&&s.cover&&s.lyrics===80&&(!expanded||s.coverDecoded):!s.playing);
          await until(async()=>valid(await snapshotState()),engine+' 窗口或媒体未进入目标状态');
          await sleep(probe?1200:metadata.settleMs);
          const first=await snapshotState();
          if(!valid(first)||cc&&!(await visibleHome())){
            if(cc)console.log(engine,'重新等待',first.state,first.playing,first.visible,await visibleHome());
            continue;
          }
          const expected=idle?{'data-state':first.state,'data-mode':first.mode}:{'data-state':first.state};
          await island.eval(`(()=>{
            window.benchmarkStateChanged=false;
            const expected=${JSON.stringify(expected)};
            window.benchmarkObserver=new MutationObserver(records=>{
              if(records.some(r=>r.oldValue!==expected[r.attributeName]||root.getAttribute(r.attributeName)!==expected[r.attributeName]))window.benchmarkStateChanged=true;
            });
            window.benchmarkObserver.observe(root,{attributes:true,attributeFilter:Object.keys(expected),attributeOldValue:true});
          })()`);
          const before=diagnose?await observe(pages):null;
          let sample;
          try{sample=await ps(['-File',path.join(project,'tests/profile-sample.ps1'),'-AppId',String(app.proc.pid),'-HelperId',String(metadata.helperId),'-Seconds',String(metadata.seconds),...(cpuSamples?['-Breakdown']:[])]);}
          catch(e){
            await island.eval('window.benchmarkObserver.disconnect()');
            if(!cpuSamples||diagnose||attempt===4)throw e;
            console.warn('采样中断，重测',e.message.slice(0,200));continue;
          }
          const diag=diagnose?await observations(pages,before):null;
          const last=await snapshotState();
          const changed=await island.eval("window.benchmarkObserver.disconnect();window.benchmarkStateChanged");
          if(changed||!valid(last)||cc&&!(await visibleHome())){if(cc)console.log(engine,changed,last.state,last.playing,last.visible,await visibleHome());console.log(engine+' 第 '+round+' 轮面板或播放状态改变，丢弃该段并重测');continue;}
          if(music&&!probe)assert.ok(last.position-first.position>metadata.seconds/2,'播放进度未前进');
          const points=sample.stdout.trim().split(/\r?\n/).map(s=>JSON.parse(s));
          const mean=fn=>points.reduce((a,p)=>a+fn(p),0)/points.length;
          const row={engine,round,music,expanded,cover:last.cover,coverDecoded:last.coverDecoded,lyricLines:last.lyrics,positionDelta:last.position-first.position,resident:mean(p=>p.treeMiB+p.helperMiB),commit:mean(p=>p.committedMiB),helper:mean(p=>p.helperMiB),points};
          if(cpuSamples){
            row.mode=last.mode;
            row.cpu=measure(points);
            if(effects)row.suppressed=['none','width','sticker','both'][round-1];
            if(diag)row.diag=diag;
            console.log('CPU',JSON.stringify(row.cpu));
            if(row.cpu.changes&&!diagnose){console.warn('进程数变动，重测');continue;}
          }
          if(cc)row.controlCenter=true;
          if(installedCheck)row.measuredAt=new Date().toISOString();
          rows.push(row);await save();console.log(JSON.stringify({engine,round,music,expanded,MiB:+row.resident.toFixed(2),commit:+row.commit.toFixed(2)}));
          accepted=true;
        }
        assert.ok(accepted,'该场景连续无法保持目标窗口和播放状态');
      }
    }
  }catch(e){
    console.error(engine,e.message,startupError);throw e;
  }finally{
    for(const page of pages)page.close();
    try{await endChild(player,()=>writeFile(path.join(playerDir,'stop'),'1'));}
    finally{await endChild(app,()=>isRust?run(binary,['--quit','--profile',profile],{...working,timeout:18000}):writeFile(path.join(profile,'quit-test'),'1'));}
  }
}
try{
  await prepare();await recoverLaunches();console.log('数据文件 '+result);await save();
  for(let round=1;round<=metadata.rounds;round++){
    const engines=baseline?[['Electron','Baseline','Rust'],['Baseline','Rust','Electron'],['Rust','Electron','Baseline']][round-1]:probe?[probe]:single?[single]:round===2?['Rust','Electron']:['Electron','Rust'];
    for(const engine of engines){
      if(rows.some(r=>r.engine===engine&&r.round===round))continue;
      for(let trial=1;trial<=3;trial++){
        const priorCount=rows.length;
        try{await test(engine,round,trial);break;}
        catch(e){
          if(installedCheck&&trial<3&&/未找到测试页面|未进入目标状态|无法保持目标窗口|页面状态读取超时/.test(e.message)){
            rows.length=priorCount;await save();
            console.log('窗口未稳定，重启测试副本',engine,round);await sleep(1000);continue;
          }
          if(!idle||trial===3||rows.some(r=>r.engine===engine&&r.round===round)||!/未找到测试页面|未进入目标状态|未按时|无法保持目标窗口|页面状态读取超时|采样中断/.test(e.message))throw e;
          console.log('窗口未稳定，重启测试副本',engine,round);await sleep(1000);
        }
      }
    }
  }
}finally{
  const resolved=await realpath(temp);
  assert.equal(path.dirname(resolved),tempParent);assert.ok(path.basename(resolved).startsWith('xingxu-profile-benchmark-'));
  await rm(resolved,{recursive:true,force:true,maxRetries:6,retryDelay:500});
}
