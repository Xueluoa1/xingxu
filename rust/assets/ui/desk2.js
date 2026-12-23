/* =================== 桌面插件：实时数据 =================== */
const qa=s=>L.querySelectorAll(s);
let curLine=-2;
// Rebuild the bindings on mount/remount, including changes to sysItems.
// One page may have several clocks and system widgets.
let clocks=[],dates=[],meters=[],hasSystem=false;
function updateDynamic(){
  clocks=qa('[data-k=time]');
  dates=qa('[data-k=date]');
  hasSystem=!!L.querySelector('.wg[data-t=sys]');
  meters=Array.from(qa('.wg[data-t=sys] .sysrow'),row=>{
    const label=row.lastElementChild;
    return {key:label.dataset.k,label,bar:row.querySelector('.bar>i'),row};
  });
  updateClock();updateSystem();updateMedia();updateWeather();updateFpsWidgets();
  scheduleDesktop();
}
function updateClock(){
  if(!clocks.length&&!dates.length)return;
  const now=new Date();
  const hh=S.clock.h24?pad(now.getHours()):pad((now.getHours()%12)||12);
  const tstr=`${hh}:${pad(now.getMinutes())}${S.clock.sec?':'+pad(now.getSeconds()):''}${S.clock.h24?'':(now.getHours()<12?' AM':' PM')}`;
  const date=`${now.getFullYear()}年${now.getMonth()+1}月${now.getDate()}日 星期${WK[now.getDay()]}`;
  for(const e of clocks)if(e.textContent!==tstr)e.textContent=tstr;
  for(const e of dates)if(e.textContent!==date)e.textContent=date;
}
function setReading(el,value){
  const text=String(value);
  if(el.textContent!==text)el.textContent=text;
}
function updateSystem(){
  if(!meters.length)return;
  const y=LIVE.sys;
  for(const {key,label,bar,row} of meters){
    const network=key==='net';
    const percent=network?Math.min(100,y.down/1048576*10):y[key];
    setReading(label,network?'↓'+fmtRate(y.down):Math.round(percent)+'%');
    const width=percent.toFixed(1).replace(/\.0$/,'')+'%';
    if(bar.style.width!==width)bar.style.width=width;
    if(network){
      const title='↑ '+fmtRate(y.up)+'/s · ↓ '+fmtRate(y.down)+'/s';
      if(row.title!==title)row.title=title;
    }
  }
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
    const controls=q('[data-k=wxviews]');
    controls.hidden=!w||!!w.err||w.temp==null;
    const details=q('[data-k=wxd]');if(w?.err){details.dataset.a='retryWeather';details.title='点击重试';}else{delete details.dataset.a;details.title='';}
    if(!w||w.err||w.temp==null){q('[data-k=wxe]').textContent='';q('[data-k=wxt]').textContent='—';q('[data-k=wxdays]').textContent='';}
    if(!w){q('[data-k=wxd]').textContent=cityOf(g)?'正在获取天气…':'请在设置中选择城市';return}
    if(w.err){q('[data-k=wxd]').textContent=w.err;return}
    if(w.temp==null)return;
    const c=wx(w.code);
    q('[data-k=wxe]').textContent=c.e;
    q('[data-k=wxt]').textContent=Math.round(w.temp)+'°';
    q('[data-k=wxd]').innerHTML=`${esc(w.city)} · ${esc(w.text||c.t)}<br>湿度 ${w.hum??"—"}% · 风速 ${w.wind==null?"—":Math.round(w.wind)}km/h`;
    const view=g?.s?.weatherView||'week',area=q('[data-k=wxdays]');
    const source=controls.querySelector('[data-a=wx-source]');
    source.hidden=w.source!=='openmeteo'&&!(view==='hourly'&&w.hourly?.slice(0,6).some(h=>h.source==='openmeteo'));
    source.title=w.source==='openmeteo'?'天气预报来自 Open-Meteo':'缺失的逐时预报由 Open-Meteo 补充';
    controls.querySelectorAll('button:not([data-a=wx-source])').forEach(b=>b.setAttribute('aria-pressed',b.dataset.a==='wx-'+view));
    const val=(x,unit='')=>x==null?'—':esc(String(x))+unit;
    const rain=d=>d.precipProb!=null?val(d.precipProb,'%'):val(d.precipMm,'mm');
    const temp=x=>x==null?'—':Math.round(x)+'°';
    area.classList.toggle('wx-detail',view==='details');
    area.title=view==='details'?'返回预报':'查看气象详情';
    if(view==='details'){
      area.innerHTML=[['体感',temp(w.feelsLike)],['湿度',val(w.hum,'%')],['风向',val(w.windDir,typeof w.windDir==='number'?'°':'')],['日出',val(w.sunrise)],['日落',val(w.sunset)],['紫外线',val(w.uv)]].map(([key,v])=>'<span>'+key+' '+v+'</span>').join('');
    }else{
      const hours=view==='hourly',items=(hours?w.hourly:w.days)||[];
      area.innerHTML=items.slice(0,hours?6:7).map((d,i)=>{
        const when=hours?String(d.time).slice(11,16):i===0?'今天':d.weekday||WEEK(d.d);
        const range=hours?temp(d.temp):temp(d.max)+' / '+temp(d.min);
        const hint=String(d.date||d.time||d.d)+(d.source==='openmeteo'?' · Open-Meteo':'');
        return '<div title="'+esc(hint)+'">'+esc(when)+'<b>'+wx(d.code).e+'</b>'+range+'<small>'+rain(d)+'</small></div>';
      }).join('')||'<span>当前来源暂无逐时预报</span>';
    }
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
let desktopTimer,nextBars=0,nextProgress=0;
function scheduleDesktop(){
  clearTimeout(desktopTimer);
  if(LIVE.paused||document.hidden)return;
  const playing=LIVE.media?.playing;
  const bars=playing&&L.querySelector('.bars');
  const progress=playing&&L.querySelector('[data-k=prog],[data-k=lyl]');
  const clock=clocks.length||dates.length;
  if(!clock&&!bars&&!progress)return;
  const n=performance.now();
  let wait=Infinity,clockDue=Infinity;
  if(clock){
    const period=S.clock.sec?1000:60000;
    const now=Date.now();
    // Telemetry slows down on an idle desktop. Keep the clock aligned to
    // wall time, including the seconds display, without a second timer.
    wait=clockDue=period-now%period;
  }
  if(bars){
    if(n>=nextBars){nextBars=n+90;tickBars();}
    wait=Math.min(wait,nextBars-n);
  }
  if(progress){
    if(n>=nextProgress){nextProgress=n+250;tickProgress();onLine();}
    wait=Math.min(wait,nextProgress-n);
  }
  desktopTimer=setTimeout(()=>{
    if(wait===clockDue&&!LIVE.paused&&!document.hidden)updateClock();
    scheduleDesktop();
  },Math.ceil(wait));
}
document.addEventListener('visibilitychange',()=>{
  if(!document.hidden)updateClock();
  scheduleDesktop();
});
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
  if(k==='pause'||k==='media'||(k==='sys'&&hasSystem)){
    if(!LIVE.paused&&!document.hidden)updateClock();
    scheduleDesktop();
  }
  if(k==='weather')updateWeather();
  if(k==='env'){
    const next=desktopEnvironment();
    if(next!==lastDesktopEnvironment){lastDesktopEnvironment=next;refreshDesktopLayout()}
  }
};
