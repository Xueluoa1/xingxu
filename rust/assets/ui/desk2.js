/* =================== 桌面插件：实时数据 =================== */
const qa=s=>L.querySelectorAll(s);
let curLine=-2;
function updateDynamic(){
  updateClock();updateSystem();updateMedia();updateWeather();updateFpsWidgets();
}
function updateClock(){
  if(!L.querySelector('[data-k=time],[data-k=date]'))return;
  const now=new Date();
  const hh=S.clock.h24?pad(now.getHours()):pad((now.getHours()%12)||12);
  const tstr=`${hh}:${pad(now.getMinutes())}${S.clock.sec?':'+pad(now.getSeconds()):''}${S.clock.h24?'':(now.getHours()<12?' AM':' PM')}`;
  const date=`${now.getFullYear()}年${now.getMonth()+1}月${now.getDate()}日 星期${WK[now.getDay()]}`;
  for(const e of qa('[data-k=time]'))if(e.textContent!==tstr)e.textContent=tstr;
  for(const e of qa('[data-k=date]'))if(e.textContent!==date)e.textContent=date;
}
function setReading(el,value){
  const text=String(value);
  if(el.textContent!==text)el.textContent=text;
}
function updateSystem(){
  if(!L.querySelector('.wg[data-t=sys]'))return;
  const y=LIVE.sys;
  const sv={cpu:[y.cpu,Math.round(y.cpu)+'%'],mem:[y.mem,Math.round(y.mem)+'%'],disk:[y.disk,Math.round(y.disk)+'%'],net:[Math.min(100,y.down/1048576*10),'↓'+fmtRate(y.down)]};
  for(const [k,[percent,text]] of Object.entries(sv)){
    qa(`[data-k=${k}]`).forEach(e=>setReading(e,text));
    const width=percent.toFixed(1).replace(/\.0$/,'')+'%';
    qa(`[data-k=${k}b]`).forEach(e=>{if(e.style.width!==width)e.style.width=width;});
  }
  const title='↑ '+fmtRate(y.up)+'/s · ↓ '+fmtRate(y.down)+'/s';
  qa('[data-a=net]').forEach(e=>{if(e.title!==title)e.title=title;});
}
function updateMedia(){
  const m=LIVE.media;
  qa('[data-k=title]').forEach(e=>e.textContent=m?m.title:'未在播放');
  qa('[data-k=artist]').forEach(e=>e.textContent=m?(m.artist||'未知歌手'):'打开任意音乐软件开始播放');
  qa('[data-k=vlbl]').forEach(e=>{e.style.background=m&&m.thumbUrl?`center/cover url("${m.thumbUrl}")`:'linear-gradient(135deg,#ff6b9a,#6c5ce7 60%,#2ec5ff)'});
  qa('[data-k=vinyl]').forEach(e=>e.classList.toggle('play',!!(m&&m.playing)));
  qa('[data-a=play]').forEach(e=>e.textContent=m&&m.playing?IC.pause:IC.play);
  tickProgress();
}
function tickProgress(){
  const m=LIVE.media,p=mediaPos(),pct=m&&m.dur>0?p/m.dur*100:0;
  qa('[data-k=prog]').forEach(e=>e.style.width=pct+'%');
  qa('[data-k=ptime]').forEach(e=>e.textContent=m&&m.dur>0?fmt(p)+' / '+fmt(m.dur):'');
}
function updateWeather(){
  L.querySelectorAll('.wg[data-t=weather]').forEach(el=>{
    const g=S.widgets.find(o=>o.id===el.dataset.id),w=wxFor(g),q=s=>el.querySelector(s);
    const details=q('[data-k=wxd]');if(w?.err){details.dataset.a='retryWeather';details.title='点击重试';}else{delete details.dataset.a;details.title='';}
    if(!w||w.err||w.temp==null){q('[data-k=wxe]').textContent='';q('[data-k=wxt]').textContent='—';q('[data-k=wxdays]').textContent='';}
    if(!w){q('[data-k=wxd]').textContent=cityOf(g)?'正在获取天气…':'请在设置中选择城市';return}
    if(w.err){q('[data-k=wxd]').textContent=w.err;return}
    if(w.temp==null)return;
    const c=wx(w.code);
    q('[data-k=wxe]').textContent=c.e;
    q('[data-k=wxt]').textContent=Math.round(w.temp)+'°';
    q('[data-k=wxd]').innerHTML=`${esc(w.city)} · ${esc(w.text||c.t)}<br>湿度 ${w.hum??"—"}% · 风速 ${w.wind==null?"—":Math.round(w.wind)}km/h`;
    q('[data-k=wxdays]').innerHTML=w.days.slice(1,6).map(d=>`<div>${WEEK(d.d)}<b>${wx(d.code).e}</b>${d.min==null?'—':Math.round(d.min)}~${d.max==null?'—':Math.round(d.max)}°</div>`).join('');
  });
}
function onLine(force){
  const i=LIVE.lines.length?curLyricIndex():-1;
  const previous=curLine;curLine=i;
  qa('[data-k=lyl]').forEach(l=>{
    const ps=l.children,box=l.parentElement,active=ps[i]?.querySelector('.ly-main');
    if(i===previous&&!force){if(active)karaoke(active,LIVE.lines[i]);return;}
    if(!LIVE.lines.length){l.style.transform=`translateY(${(box.clientHeight-(ps[0]?.offsetHeight||0))/2}px)`;return;}
    const md=S.ly.mode;
    // Only the old and new active rows change during continuous playback.
    const changed=force||previous===-2?[...ps].keys():new Set([previous,i,Math.max(previous,0),Math.max(previous,0)+1,Math.max(i,0),Math.max(i,0)+1]);
    for(const k of changed){
      const p=ps[k];if(!p)continue;
      p.classList.toggle('cur',k===i);
      p.style.display=md==='full'||k===Math.max(i,0)||md==='double'&&k===Math.max(i,0)+1?'':'none';
      if(k!==i){const text=p.querySelector('.ly-main');if(text?._lyric)karaoke(text,null);}
    }
    if(active)karaoke(active,LIVE.lines[i]);
    if(md==='full'){const cur=ps[Math.max(i,0)];if(cur)l.style.transform=`translateY(${box.clientHeight/2-cur.offsetTop-cur.offsetHeight/2}px)`}
    else l.style.transform=`translateY(${(box.clientHeight-l.offsetHeight)/2}px)`;
  });
}
const barH=new Array(16).fill(.2);
function tickBars(){const pl=!!(LIVE.media&&LIVE.media.playing);
  for(let i=0;i<16;i++){const tgt=pl?(.25+Math.random()*.75)*(1-Math.abs(i-6)/16):.12;barH[i]+=(tgt-barH[i])*.5}
  qa('.bars').forEach(b=>[...b.children].forEach((x,i)=>x.style.height=Math.round(barH[i%16]*100)+'%'))}
function updateFpsWidgets(){
  const status=LIVE.fps;
  for(const el of qa('.wg[data-t="fps"]')){
    const w=S.widgets.find(item=>item.id===el.dataset.id);
    const hz=fpsDisplay(w?.fpsDisp).hz||ENV.hz||60;
    const mode=w?.fpsMode||'game', live=mode==='display'?null:status[mode];
    const history=live?.recent||[], fromRound=mode==='game'&&live&&live.pid===status.round?.pid;
    const min=fromRound?status.round.min:history.length?Math.min(...history):0;
    const avg=fromRound?status.round.avg:history.length?history.length/history.reduce((a,n)=>a+1/n,0):0;
    const fields={fps:Math.round(live?.fps||hz),fpsunit:live?'FPS':'Hz',fpsms:(live?.ms||1000/hz).toFixed(1)+' ms',
      fpsmin:min?Math.round(min):'—',fpsavg:avg?Math.round(avg):'—'};
    for(const [k,v] of Object.entries(fields))setReading(el.querySelector(`[data-k=${k}]`),v);
    const max=Math.max(1,...history),pts=history.map((v,i)=>`${i*100/39},${30-v*28/max}`).join(' ');
    const line=el.querySelector('[data-k=fpsl]');
    if(line.getAttribute('points')!==pts){
      line.setAttribute('points',pts);
      el.querySelector('[data-k=fpsa]').setAttribute('points',pts?`0,30 ${pts} ${(history.length-1)*100/39},30`:'');
    }
  }
}
let clockSecond=-1,nextBars=0,nextProgress=0;
function loop(n){
  const playing=!LIVE.paused&&LIVE.media?.playing;
  const bars=playing&&L.querySelector('.bars');
  const progress=playing&&L.querySelector('[data-k=prog],[data-k=lyl]');
  if(!LIVE.paused){
    const second=Math.floor(Date.now()/1000);
    if(second!==clockSecond){clockSecond=second;updateClock();}
    if(bars&&n>=nextBars){nextBars=n+90;tickBars();}
    if(progress&&n>=nextProgress){nextProgress=n+250;tickProgress();onLine();}
  }
  const wait=bars?90:progress?250:1000;
  setTimeout(()=>loop(performance.now()),Math.min(wait,1000-Date.now()%1000));
}
document.body.classList.toggle('fps-fullscreen',ROLE==='deskTop'&&LIVE.paused);
const desktopEnvironment=()=>JSON.stringify([ENV.wa,ENV.bounds,ENV.wall,ENV.liveWallpaper,devicePixelRatio]);
let lastDesktopEnvironment=desktopEnvironment();
function refreshDesktopLayout(){
  fitDesktop();
  for(const w of S.widgets)if(mine(w)&&w.vis&&drag?.w.id!==w.id)styleWidget(w);
  reportHit();
}
function onDesktopLive(k){
  if(k==='fps'||k==='env'||k==='pause')updateFpsWidgets();
  if(k==='pause'){if(LIVE.paused&&ROLE==='deskTop'){hideCtx();if(cropOpen)closeCrop();}document.body.classList.toggle('fps-fullscreen',ROLE==='deskTop'&&LIVE.paused);reportHit(true)}
  if(k==='env'||k==='pause')syncFolderEnvironment();
  if(k==='lyrics'){qa('.wg').forEach(fillLyrics);onLine(true)}
  if(k==='media'||k==='cover'){for(const e of qa('.wg[data-t=lyrics]')){const w=findW(e.dataset.id),p=effPreset(w);e.style.setProperty('--lh',lyH(LIGHT_PRESETS.includes(p),p,w.s.bg));}updateMedia();if(!LIVE.lines.length){qa('.wg').forEach(fillLyrics);onLine(true)}else onLine()}
  if(k==='sys')updateSystem();
  if(k==='weather')updateWeather();
  if(k==='env'){
    const next=desktopEnvironment();
    if(next!==lastDesktopEnvironment){lastDesktopEnvironment=next;refreshDesktopLayout()}
  }
};
