import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import path from 'node:path';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {prepareMediaFixture} from './media-fixture.mjs';
import {runBoth,until,uncoverMeters} from './widget-parity-runner.mjs';

const root=fileURLToPath(new URL('../',import.meta.url));
const artist='XingXu fixture';
const roundId='00000000-0000-4000-8000-000000000072';
const wg=type=>'.wg[data-t="'+type+'"]';
const waitFor=(page,expr,label)=>until(()=>page.evaluate(expr),label);
const element=selector=>'document.querySelector('+JSON.stringify(selector)+')';
const scenarios=new Map();
async function clickSetting(cc,selector){
  await cc.evaluate(element(selector)+".scrollIntoView({block:'center',behavior:'instant'})");
  await cc.click(selector);
}

async function prepare({engine,profile,cfg}){
  const folder=path.join(profile,'widget-player-'+engine);
  await mkdir(folder);
  const player=await prepareMediaFixture(folder);
  const label=path.basename(folder);
  scenarios.set(engine,{player,folder,label});
  const lyrics=path.join(profile,'lyrics');
  await mkdir(lyrics,{recursive:true});
  for(const suffix of ['-A','-B']){
    const key=Buffer.from(label+suffix+'|'+artist).toString('base64url').slice(0,120);
    await writeFile(path.join(lyrics,key+'.lrc'),[
      '[00:00.00]开始','[00:12.00]第二行','[00:24.00]第三行','[00:36.00]第四行',
      '[00:48.00]第五行','[00:55.00]结束',
    ].join('\n'));
  }
  const now=Date.now();
  const record={id:roundId,name:'插件验收测试对局',start:now-12000,end:now,duration:12,active:12,
    avg:60,max:70,min:50,low:44,points:[{t:0,end:1,weight:1,fps:60,ms:16.6,min:50,max:70,low:44},
      {t:1,end:2,weight:1,fps:58,ms:17.2,min:52,max:64,low:45}]};
  const fpsFolder=path.join(profile,'fps');
  await mkdir(fpsFolder,{recursive:true});
  await writeFile(path.join(fpsFolder,roundId+'.json'),JSON.stringify(record));
  cfg.settings.fpsRecord=false;
}

async function checkMeters({desk,page,configFile}){
  const cc=await page('cc');
  const sys=wg('sys'),fps=wg('fps');
  await waitFor(desk,`Number.parseInt(${element(sys+' [data-k=mem]')}?.textContent)>0`,'系统监测未收到真实内存采样');
  const metrics=await desk.evaluate(`Object.fromEntries(['cpu','mem','disk','net'].map(k=>[k,document.querySelector('${sys} [data-k='+k+']').textContent]))`);
  for(const k of ['cpu','mem','disk'])assert.match(metrics[k],/^\d+%$/);
  assert.match(metrics.net,/↓/);
  await waitFor(desk,element(sys+' [data-a=net]')+"?.title.includes('↑')",'网络行没有接收上行采样');
  await desk.click(sys+' [data-k=net]');
  await waitFor(desk,"document.querySelector('#toast')?.textContent.includes('↑') && document.querySelector('#toast')?.textContent.includes('↓')",'点击网络行没有显示上下行速率');
  await desk.click(sys+' .ttl',{button:'right'});
  await desk.click('#ctx [data-c=edit]');
  const diskToggle='[data-ck="sysItems.disk"]';
  await waitFor(cc,'!!'+element(diskToggle),'系统插件未打开编辑页');
  await clickSetting(cc,diskToggle);
  await waitFor(desk,'!'+element(sys+' [data-k=disk]'),'关闭磁盘显示未同步至插件');
  await clickSetting(cc,diskToggle);
  await waitFor(desk,'!!'+element(sys+' [data-k=disk]'),'恢复磁盘显示未同步至插件');

  const readConfig=async()=>JSON.parse(await readFile(configFile,'utf8'));
  const modes=['display','foreground','game'];
  let hz;
  for(const mode of modes){
    await desk.click(fps+' .ttl',{button:'right'});
    await desk.click('#ctx [data-c=fpsMode][data-v='+mode+']');
    await until(async()=>(await readConfig()).widgets.find(w=>w.type==='fps'&&w.vis)?.fpsMode===mode,'采集内容未保存 '+mode);
    if(mode==='display'){
      await waitFor(desk,element(fps+' [data-k=fpsunit]')+".textContent==='Hz'",'刷新率单位错误');
      hz=Number(await desk.evaluate(element(fps+' [data-k=fps]')+'.textContent'));
      assert.ok(hz>0);
    }
  }
  await desk.click(fps+' .ttl',{button:'right'});
  await desk.click('#ctx [data-c=fpsPage]');
  const row='[data-record="'+roundId+'"]';
  await waitFor(cc,'!!'+element(row),'帧率插件右键未打开对局记录');
  await clickSetting(cc,row);
  await waitFor(cc,"document.querySelector('#fps-chart-title')?.textContent.includes('插件验收测试对局') && !!document.querySelector('#fps-plot polyline')",'选择记录后没有加载曲线');
  await clickSetting(cc,'[data-fps=live]');
  await waitFor(cc,"document.querySelector('#fps-chart-title')?.textContent.includes('实时')",'无法从历史返回实时');
  return {system:{fourMetrics:true,networkDetail:true,displayToggle:true},fps:{modes,displayHz:hz,historyWithCurve:true,backToLive:true}};
}

async function checkMedia({desk,engine}){
  const {player,folder,label}=scenarios.get(engine);
  const playerApp=spawn(player,['--benchmark'],{windowsHide:true,stdio:'ignore'});
  const stopped=new Promise(resolve=>playerApp.once('exit',resolve));
  const observer=spawn(process.env.XINGXU_TEST_EXE||path.join(root,'dist','星叙.exe'),['--media-worker','--profile',folder],
    {windowsHide:true,stdio:['pipe','pipe','ignore']});
  const ended=new Promise(resolve=>observer.once('exit',resolve));
  const lines=createInterface({input:observer.stdout});
  let state;
  lines.on('line',line=>{state=JSON.parse(line).media;});
  const isTarget=(m,suffix)=>m?.artist===artist&&m?.title===label+'-'+suffix;
  const seen=async(suffix,predicate,label)=>until(()=>isTarget(state,suffix)&&predicate(state),label);
  const guardedClick=async(suffix,selector,options)=>{
    const shown=await desk.evaluate("({artist:LIVE.media?.artist,title:LIVE.media?.title})");
    assert.ok(isTarget(shown,suffix)&&isTarget(state,suffix),'当前媒体已切换，停止对非测试播放器发送控制');
    await desk.click(selector,options);
  };
  const title=element(wg('music')+' [data-k=title]'), button=a=>wg('music')+' [data-a='+a+']';
  const widgetTrack=async suffix=>waitFor(desk,title+'.textContent==='+JSON.stringify(label+'-'+suffix),'播放器曲名未同步 '+suffix);
  try{
    await until(()=>isTarget(state,'A')&&state.playing&&state.dur>50,'未找到静音测试播放器',24000);
    await widgetTrack('A');
    const coverLoaded=await until(()=>desk.evaluate(`(async()=>{
      if(!LIVE.media?.thumbUrl || !document.querySelector('[data-k=vlbl]').style.backgroundImage.includes('url('))return false;
      const image=new Image();image.src=LIVE.media.thumbUrl;
      try {await image.decode();return image.naturalWidth>0;}catch{return false;}
    })()`),'音乐插件封面未解码',6000).catch(()=>false);
    if(engine==='Rust')assert.ok(coverLoaded,'Rust 音乐封面未解码');
    await guardedClick('A',button('play'));
    await seen('A',s=>!s.playing,'音乐插件暂停未传到播放器');
    const seekBar=wg('music')+' [data-seek]';
    await guardedClick('A',seekBar);
    await seen('A',s=>Math.abs(s.pos-s.dur/2)<2,'音乐插件点击进度条未改变播放器位置');
    const line=wg('lyrics')+' [data-line="3"] .ly-main';
    await waitFor(desk,element(line)+"?.textContent==='第四行'",'歌词插件未载入本地绑定');
    await guardedClick('A',line,{count:2});
    await seen('A',s=>Math.abs(s.pos-36)<1.5,'歌词双击未改变真实播放时间');
    await waitFor(desk,element(wg('lyrics')+' [data-line="3"]')+".classList.contains('cur')",'跳转后歌词未高亮');
    await guardedClick('A',button('play'));
    await seen('A',s=>s.playing,'音乐插件恢复播放未传到播放器');
    await guardedClick('A',button('next'));
    await seen('B',()=>true,'音乐插件下一首无效');await widgetTrack('B');
    await guardedClick('B',button('prev'));
    await seen('A',()=>true,'音乐插件上一首无效');await widgetTrack('A');
    return {music:{cover:coverLoaded,pause:true,seek:true,resume:true,next:true,previous:true},
      lyrics:{boundLines:6,doubleClickSeekSeconds:36,highlightMoved:true}};
  } finally {
    await writeFile(path.join(folder,'stop'),'1');
    observer.stdin.end();
    await Promise.all([stopped,ended]);lines.close();
  }
}

await runBoth({name:'media-system',prepare,async check(context){
  await uncoverMeters(context.desk,context.configFile);
  const meters=await checkMeters(context);
  return {...meters,...await checkMedia(context)};
}});
