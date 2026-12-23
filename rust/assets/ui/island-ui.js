const root=$('#island'),stage=$('#stage'),drawer=$('#drawer');
const capCycle=$('#capCycle');
const workbenchTabs=Array.from(drawer.querySelectorAll('nav [data-tab]'),button=>button.dataset.tab);
const deviceGlyph={mouse:'\uE962',keyboard:'\uE765',headset:'\uE7F6',gamepad:'\uE7FC',device:'\uE772'};
const ico=g=>'<i class="i">'+g+'</i>';
const selected=new Set();
let live=X.islandGet()||{peripherals:{devices:[]}},opened=false,tab='music';
let savedCoach=null,volumeRead=null;
const tutorialText=['','按当前手势展开','切换分页或滚轮调音量','按 Alt 拖动灵动岛','右键菜单或点击收起'];
function coachHint(){
  const e=$('#coachHint');e.hidden=!live.coach;
  if(!e.hidden){e.querySelector('span').textContent=live.coach+'/4 · '+(live.coach===1?({hover:'悬停展开',click:'单击展开',double:'双击展开'})[S.island.trigger]:tutorialText[live.coach]);
    const r=root.getBoundingClientRect(),z=S.island.scale/100;
    e.style.left=Math.max(0,Math.min((innerWidth/z-e.offsetWidth),(r.left+r.width/2)/z-e.offsetWidth/2))+'px';
    e.style.top=Math.min(innerHeight/z-e.offsetHeight,Math.max(0,r.bottom/z+2))+'px';}
}
function updateCoach(step){
  if(step&&!savedCoach){savedCoach={opened,tab,manualMode};setOpen(false);}
  if(!step&&savedCoach){const old=savedCoach;savedCoach=null;manualMode=old.manualMode;setOpen(old.opened,old.tab);}
  coachHint();report();
}
X.on('coachDone',()=>message('引导完成 ✓'));
$('#coachSkip').onclick=()=>X.island('coach-skip');
let menuOpened=false,fileFocus=false;
let shelfDragging=false;
let hovering=false,dragging=false,overFiles=false,editing=false,skipClick=false,focusTicket=0;
let hover,leave,clickTimer,feedback,coolUntil=0,lastHit='',held=0;
let manualMode=null,priorityKey='',minutes=25,wallSrc='',wallSize=null;
const compactNames={music:'音乐',fps:'游戏帧率',weather:'天气',system:'网速与系统状态',battery:'外设电量'};
let pendingMode=null,tileTimer,tileMode=null;
let rotationMode=null,rotationTimer=null,rotationSchedule='';
function put(id,v){const e=$(id),s=String(v??'');if(e.textContent!==s)e.textContent=s;}
function html(id,s){const e=$(id);if(e._html!==s){e.innerHTML=s;e._html=s;}}
function art(src,glyph){return typeof src==='string'&&(src.startsWith('http://xingxu.localhost/image/')||src.startsWith('data:image/x-icon;base64,')||src.startsWith('data:image/png;base64,'))?'<img draggable="false" src="'+esc(src)+'" alt="">':ico(glyph);}
function lowDevices(includeLast=false){
  return live.peripherals.devices.filter(d=>Number.isFinite(d.pct)&&d.presence!=='disconnected'&&(includeLast||!d.stale))
    .sort((a,b)=>Number(!!a.stale)-Number(!!b.stale)||a.pct-b.pct);
}
function batteryText(d){return (d.stale?'上次 ':'')+d.pct+'%';}
function level(d){return d.stale?'#adb3c4':d.charging?'#34d399':d.pct!=null&&d.pct<=live.peripherals.threshold?'#f87171':'var(--ac)';}
function ring(d){return '<span class="ring" style="--level:'+level(d)+'"><svg viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="15"/><circle cx="17" cy="17" r="15" pathLength="100" stroke-linecap="round" stroke-dasharray="'+(d.pct??0)+' 100"/></svg>'+ico(deviceGlyph[d.type]||deviceGlyph.device)+'</span>';}
function setWall(src){
  if(src===wallSrc)return;wallSrc=src;wallSize=null;const f=$('#frost');f.style.backgroundImage='none';
  if(!src||!src.startsWith('http://xingxu.localhost/image/'))return;
  const img=new Image();img.onload=()=>{if(src!==wallSrc)return;wallSize=[img.naturalWidth,img.naturalHeight];f.style.backgroundImage='url('+JSON.stringify(src)+')';report();};img.src=src;
}
function report(){
  if(motionFrame)return;
  coachHint();
  const r=root.getBoundingClientRect(),rects=[hitEnvelope(r)];
  addStripHit(rects);
  if(live.coach){const h=$('#coachHint').getBoundingClientRect();rects.push([h.x,h.y,h.width,h.height]);}
  const key=JSON.stringify(rects);
  if(key!==lastHit){lastHit=key;X.hit({capture:false,rects});}
  const s=S.island,dims=live.screen;
  const surface=s.form==='notch'&&(wallSize||live.wall&&(s.preset||S.preset)==='liquid')?$('#surface').getBoundingClientRect():r;
  LiquidGlass.update($('#surface'),(s.preset||S.preset)==='liquid'&&!s.bg?live.wall:null,dims&&[dims.x+surface.x,dims.y+surface.y,surface.width,surface.height,dims.width,dims.height,parseFloat(root.style.getPropertyValue('--radius'))*s.scale/100||1,root.style.getPropertyValue('--ac')||PRESET_AC.liquid,devicePixelRatio,s.form==='notch'?s.edge:null]);
  if(!wallSize||!live.screen)return;
  const d=live.screen,z=S.island.scale/100,cover=Math.max(d.width/wallSize[0],d.height/wallSize[1]);
  const w=wallSize[0]*cover,h=wallSize[1]*cover,f=$('#frost');
  f.style.backgroundSize=w/z+'px '+h/z+'px';
  f.style.backgroundPosition=((d.width-w)/2-d.x-surface.x)/z+12+'px '+(((d.height-h)/2-d.y-surface.y)/z+12)+'px';
}
const axes=new Map(),reduceMotion=matchMedia('(prefers-reduced-motion: reduce)');
let motionFrame=0,motionGoal='',motionState='';
function drawMotion(t){
  let moving=false;
  for(const [key,a] of axes){
    const alpha=key==='mix'||key==='capAlpha';
    let [v,speed]=a.sample(t);
    if(t<a.time)moving=true;
    else if(reduceMotion.matches||(Math.abs(v-a.goal)<(alpha ? .002 : .11)&&Math.abs(speed)<(alpha ? .02 : .8))){a.settle();v=a.goal;}
    else moving=true;
    if(!alpha){root.style.setProperty('--'+key,Math.max(0,v)+'px');continue;}
    const layer=key==='mix'?drawer:$('#cap'),other=axes.get(key==='mix'?'capAlpha':'mix');
    const waiting=a.goal===1&&other?.goal===0&&other.sample(t)[0]>.15;
    const n=waiting?0:Math.max(0,Math.min(1,a.goal===0?(v-.15)/.85:v));
    layer.hidden=n<=0&&a.goal===0;layer.style.opacity=n;
    layer.style.filter=n>0&&n<.999?'blur('+2.5*(1-n)+'px)':'';
    layer.style.scale=n>0&&n<.999?String(1-(key==='mix' ? .05 : .07)*(1-n)):'';
    const step=(1-n)*(S.island.edge==='top'?-6:S.island.edge==='left'?-8:8);
    layer.style.translate=key==='mix'&&n>0&&n<.999?(S.island.edge==='top'?'0 '+step+'px':step+'px 0'):'';
  }
  paintNotch();
  motionFrame=moving?requestAnimationFrame(drawMotion):0;if(!moving)report();
}
function squash(strength){
  if(reduceMotion.matches||!axes.has('w'))return;
  const now=performance.now();axes.get('w').impulse(-strength,now);axes.get('h').impulse(strength*.8,now);
  if(!motionFrame)motionFrame=requestAnimationFrame(drawMotion);
}
function morph(values,state,hideCap){
  const now=performance.now(),key=Object.values(values).join('/')+state+S.island.form+S.island.edge+S.island.scale;
  if(key===motionGoal)return;motionGoal=key;
  const first=!axes.size,snap=first||reduceMotion.matches,compact=motionState===state&&state==='collapsed';
  motionState=state;
  for(const [k,v] of Object.entries(values)){
    if(!axes.has(k))axes.set(k,new SpringAxis(v));
    const axis=axes.get(k),alpha=k==='mix'||k==='capAlpha',leaving=alpha&&v===0;
    const expand=state==='expanded'||state==='hud';
    axis.retarget(v,now,alpha ? 1 : compact ? .95 : expand ? .82 : .98,alpha?(leaving?52:38):compact?26:expand?30:34);
    if(alpha&&!leaving&&!snap)axis.time+=k==='mix'?65:88;
    if(snap){axis.time=now;axis.settle();}
  }
  $('#cap').inert=opened||state==='breath';drawer.inert=!opened;
  if(hideCap)axes.get('capAlpha').settle();
  cancelAnimationFrame(motionFrame);if(!snap)reserveHit(values);
  drawMotion(now);
}
reduceMotion.addEventListener('change',()=>{motionGoal='';render();});
new ResizeObserver(report).observe(root);
function message(s){put('#feedback',s);clearTimeout(feedback);feedback=setTimeout(()=>put('#feedback',''),2200);}
function availableModes(){const s=S.island;return [...(live.quotas||[]).map((_,i)=>"quota"+i),...new Set(s.contents.filter(k=>Object.hasOwn(compactNames,k)&&(k!=='music'||s.music)))];}
function resetRotation(){
  clearTimeout(rotationTimer);rotationTimer=null;rotationSchedule='';
}
function scheduleRotation(){
  const s=S.island,modes=availableModes();
  if(!s.autoCycle||modes.length<2)rotationMode=null;
  const paused=!s.autoCycle||modes.length<2||opened||document.hidden||LIVE.paused||live.minimized||
    live.notice||live.coach||(live.full&&s.fullscreen!=='show')||menuOpened||dragging||shelfDragging;
  if(paused||(hovering&&quotaActive())){resetRotation();return;}
  const key=[s.cycleSeconds,...modes].join('|');
  if(rotationTimer!==null&&rotationSchedule===key)return;
  resetRotation();rotationSchedule=key;
  rotationTimer=setTimeout(()=>{
    rotationTimer=null;
    rotationMode=modes[(modes.indexOf(activeMode())+1)%modes.length];
    render();
  },s.cycleSeconds*1000);
}
function activeMode(){
  const s=S.island,choices=availableModes();
  if(live.full&&s.fullscreen==='mini')return 'fps';
  const key=[!!LIVE.media?.playing,!!LIVE.fps.game,s.autoFps,s.autoMusic].join('|');
  if(key!==priorityKey){manualMode=null;priorityKey=key;}
  if(s.autoCycle&&choices.includes(rotationMode))return rotationMode;
  if(manualMode&&(choices.includes(manualMode)||manualMode===pendingMode))return manualMode;
  if(s.autoFps&&LIVE.fps.game&&choices.includes('fps'))return 'fps';
  if(s.autoMusic&&LIVE.media?.playing&&choices.includes('music'))return 'music';
  return choices.includes(s.compact)?s.compact:choices.includes('system')?'system':choices[0]||'system';
}
const beats='<span class="beats" aria-hidden="true"><i></i><i></i><i></i><i></i></span>';
function fpsInfo(){const g=LIVE.fps.game;return {g,n:g?Math.round(g.fps):fpsDisplay(S.island.display).hz,unit:g?'FPS':'Hz'};}
function quotaIcon(item){
  const ring=(key,n)=>Number.isFinite(n)&&n>=0&&n<=100?'<i class="'+key+'" style="--remaining:'+n+'%"></i>':'';
  const icon=['codex','claude','antigravity'].includes(item.icon)?'<img alt="" src="agent-'+item.icon+'.png">':'AI';
  return '<span class="is-quota-icon">'+ring('q-five',item.five)+ring('q-week',item.week)+icon+'</span>';
}
function quotaHead(item){
  if(!item?.agents)return [ico(WTYPES.ai_quota.ic),esc(item||'AI 额度'),''];
  const icons=['codex','claude','antigravity'].map(id=>item.agents.find(a=>a.icon===id&&a.collapsed!==false)).filter(Boolean);
  if(!icons.length){const a=item.agents[0];return [ico(WTYPES.ai_quota.ic),item.agents.length===1&&a.icon!=="api"?esc(a.name+"  "+a.value):"AI 额度 · "+item.agents.length+" 项",""];}
  if(icons.length===1){
    const a=icons[0],name={codex:'Codex',claude:'Claude',antigravity:'Antigravity'}[a.icon];
    const pct=n=>!Number.isFinite(n)?'—':n>0&&n<1?'&lt;1%':n<100&&n>99?'&gt;99%':Math.round(n)+'%';
    return [quotaIcon(a),name,'<span class="quota-inline"><b class="q-five">5h</b>'+pct(a.five)+'<b class="q-week">周</b>'+pct(a.week)+'</span>'];
  }
  return [icons.map(quotaIcon).join(''),'',''];
}
let quotaOpen=false;
function quotaActive(){
  const mode=activeMode();
  return mode.startsWith('quota')&&live.quotas?.[Number(mode.slice(5))]?.agents?.length;
}
function paintQuotas(){
  let panel=$('#quotaPanel');
  if(!panel){
    panel=document.createElement('div');panel.id='quotaPanel';drawer.append(panel);
    panel.addEventListener('click',e=>{e.stopPropagation();if(e.target.closest('[data-quota-back]')){quotaOpen=false;render();}else if(e.target.closest('button'))fold();});
  }
  const rows=live.quotas?.find(q=>q?.agents)?.agents||[];
  const pct=n=>Number.isFinite(n)?n+'%':'—';
  html('#quotaPanel','<div class="quota-line"><strong><button data-quota-back aria-label="返回">‹</button>AI 剩余额度</strong><b class="q-five">5 小时</b><b class="q-week">每周</b><button aria-label="收起">×</button></div><div class="quota-list">'+
    rows.map(a=>a.value!=null?'<div class="quota-line quota-extra"><strong>'+esc(a.name)+'</strong><b class="q-five">'+esc(a.value)+'</b></div>':'<div class="quota-line"><strong>'+quotaIcon(a)+esc(a.name)+'</strong><b class="q-five">'+pct(a.five)+'</b><b class="q-week">'+pct(a.week)+'</b></div>').join('')+'</div>');
}
function batteryHead(){
  // As in the native panel, reserve space for live readings and keep monitor order.
  const rows=live.peripherals.devices.filter(d=>Number.isInteger(d.pct)&&d.pct>=0&&d.pct<=100&&d.presence!=='disconnected');
  let cachedSlots=3;
  for(const d of rows)if(!d.stale&&--cachedSlots===0)break;
  const indicators=[];
  for(const d of rows){
    if(d.stale){
      if(!cachedSlots)continue;
      cachedSlots--;
    }
    const title=esc(d.name+' · '+batteryText(d));
    const icon=deviceGlyph[d.type]||deviceGlyph.device;
    indicators.push('<span class="indicator" title="'+title+'" aria-label="'+title+'" style="--level:'+level(d)+'">'+ico(icon)+'<span>'+(d.stale?'<small>上次 </small>':'')+d.pct+'%</span></span>');
    if(indicators.length===3)break;
  }
  return ['',indicators.join('')||'暂无电量',''];
}
function compact(mode,side){
  if(mode.startsWith('quota'))return quotaHead(live.quotas?.[Number(mode.slice(5))]);
  if(mode==='battery')return batteryHead();
  const m=LIVE.media,s=LIVE.sys,t=new Date(),w=wxFor();
  if(mode==='music')return [art(m?.thumbUrl,WTYPES.music.ic),esc(m?.title||'暂无播放'),m?.playing?beats:''];
  if(mode==='fps'){const {g,n,unit}=fpsInfo(),low=LIVE.fps.round?.low;
    return ['<span class="tag">'+unit+'</span>',String(n),g?'Low '+(Number.isFinite(low)?Math.round(low):'—')+(side?'':' · '+Number(g.ms||0).toFixed(1)+'ms'):'刷新率'];}
  if(mode==='weather')return [ico(WTYPES.weather.ic),w&&!w.err?w.temp+'° '+esc(cityOf()):esc(cityOf()||'天气'),t.toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit'})];
  return [side?ico(WTYPES.sys.ic):'','↓ '+fmtRate(s.down)+'/s',side?'CPU '+Math.round(s.cpu)+'%':'· CPU '+Math.round(s.cpu)+'% / 内存 '+Math.round(s.mem)+'%'];
}
function noticeView(n){
  if(n.kind==='bilibili')return [/^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/.test(n.avatar)?'<img alt="" src="'+n.avatar+'">':ico(WTYPES.bilibili.ic),esc(n.title)+' · '+esc(n.detail),'<span data-bili-read>已读</span>'];
  if(['privacy','notify','translate','bilibili','ai_quota'].includes(n.kind))return [ico('\uE7F4'),esc(n.title),esc(n.detail)];
  if(n.kind==='osd'){
    const glyph=n.control==='mic'?(n.muted?'\uF781':'\uE720'):n.control==='caps'||n.control==='num'?'\uE765':n.muted?'\uE74F':'\uE767';
    return [ico(glyph),esc(n.label),n.pct!=null?'<progress max="100" value="'+n.pct+'"></progress> '+n.pct+'%':esc(n.value)];
  }
  if(n.kind==='clipboard')return [ico(n.ok?'\uE77F':'\uE7BA'),n.ok?'复制成功 ✓':'复制失败',esc(n.detail)];
  if(n.kind==='otp')return [ico('\uE8C8'),n.copied?'已复制验证码 ✓':'<code>'+esc(n.code)+'</code>',n.copied?esc(n.source||'已写入剪贴板'):'<span class="otp-sub">'+esc(n.source||'邮箱验证码')+'</span><span class="copy-hint">点击灵动岛复制</span>'];
  if(n.kind==='track')return [art(n.cover,WTYPES.music.ic),esc(n.title),esc(n.artist)];
  if(n.kind==='timer')return [ico(WTYPES.clock.ic),'专注完成',n.minutes+' 分钟'];
  const d=n.device;return [ring(d),({low:'外设低电量',connected:'设备已连接',woke:'设备已唤醒'})[n.kind],esc(d.name)+' · '+(d.pct==null?esc(d.label||'电量未知'):d.pct+'%')];
}
function layout(){
  const s=S.island,p=s.preset||S.preset,ac=s.ac||musicAccent(s.bg||PRESET_BASE[p],s.coverColor)||PRESET_AC[p],z=s.scale/100,side=s.edge!=='top';
  const mini=live.full&&s.fullscreen==='mini',mode=activeMode();
  const rotating=s.autoCycle&&availableModes().length>1;
  const state=opened?'expanded':live.notice?'hud':s.form==='strip'&&!rotating&&!mini&&!s.timer?.end?'breath':'collapsed';
  const prevState=root.dataset.state,gap=s.form==='notch'?0:s.gap,ends=['notch','split'].includes(s.form)&&state==='collapsed'&&mode!=='battery'&&!mode.startsWith('quota');
  const stripSpan=side?96:108;
  $('#stripBridge').hidden=!(opened&&s.form==='strip'&&s.trigger==='hover'&&gap>0);
  root.style.setProperty('--strip-span',stripSpan+'px');
  root.style.setProperty('--strip-reach',Math.max(s.thickness,gap+1)+'px');
  root.dataset.form=s.form;root.dataset.style=s.style;root.dataset.pixels=s.stickerPixelated;
  root.classList.toggle('ends',ends);
  capCycle.hidden=state!=='collapsed'||s.form==='strip'||mini||availableModes().length<2;
  root.classList.toggle('show-countdown',!!(ends&&(manualMode||rotating)&&s.timer?.end));
  const ink=s.bg?CoverColor.ink(s.bg):null;
  const light=ink?ink==='#161310':LIGHT_PRESETS.includes(p);
  root.dataset.tone=light?'light':'dark';
  root.toggleAttribute('data-custom-bg',!!s.bg);
  root.style.setProperty('--pet-scale',s.stickerScale/100);
  let dots=document.getElementById('privacyDots');
  if(live.privacyDots&&!dots){
    dots=document.createElement('span');dots.id='privacyDots';dots.style.cssText='position:absolute;left:15px;bottom:3px;display:flex;gap:2px;pointer-events:none';
    $('#cap').append(dots);
  }
  if(dots)dots.innerHTML=state==='collapsed'?['#49e58a','#ff9f37','#48aaff'].map((c,i)=>live.privacyDots&(1<<i)?'<i style="background:'+c+';border-radius:50%;width:6px;height:6px"></i>':'').join(''):'';
  root.dataset.state=state;root.dataset.preset=p;root.dataset.edge=s.edge;root.dataset.mode=mode;
  root.classList.toggle('side',side);root.classList.toggle('drop',overFiles);
  stage.style.width=innerWidth/z+'px';stage.style.height=innerHeight/z+'px';stage.style.transform='scale('+z+')';
  const drawerWidth=Math.min(isDeck()?398:side?332:424,innerWidth/z-(side?gap:0));
  const drawerHeight=Math.min(quotaOpen?204:isDeck()?160:side?276:204,innerHeight/z-(side?0:gap));
  const sizes=state==='breath'?(side?[s.thickness,stripSpan]:[stripSpan,s.thickness]):state==='expanded'?[drawerWidth,drawerHeight]:state==='hud'?[316,56]:
    mode==='battery'?(side?[78,154]:[s.timer?.end?252:232,36]):
    ends?(side?(s.form==='notch'?[38,212]:[40,208]):s.form==='notch'?[236,35]:[232,36]):side?[40,154]:[((mode.startsWith('quota')?258:{fps:232,music:244,system:250,weather:200}[mode]))+(s.timer?.end?20:0),36];
  const width=Math.min(sizes[0],state==='collapsed'&&!side?260:Infinity,innerWidth/z-(side&&state!=='breath'?gap:0));
  const height=Math.min(sizes[1],innerHeight/z-(!side&&state!=='breath'?gap:0));
  const radius=state==='expanded'?(s.r??PRESET_R[p]??22):s.form==='notch'?18:Math.min(width,height)/2;
  const vars={'--dw':drawerWidth+'px','--dh':drawerHeight+'px','--ac':ac,'--on-ac':CoverColor.ink(ac),'--iop':s.op/100,'--font':s.font};
  for(const [k,v] of Object.entries(vars))root.style.setProperty(k,v);
  if(s.bg){
    root.style.setProperty('--custom-bg',s.bg);
    root.style.setProperty('--ink',ink);
    root.style.setProperty('--sub',hexA(ink,.76));
    root.style.setProperty('--feedback-text',light?'#fff':'#161310');
  }else for(const name of ['--custom-bg','--ink','--sub','--feedback-text'])root.style.removeProperty(name);
  if(state==='collapsed'||state==='hud')refreshHead(mode,side,state);
  syncPixelPet();
  const direct=prevState==='breath'&&state==='expanded'||prevState==='expanded'&&state==='breath';
  morph({w:width,h:height,radius,inset:state==='breath'?0:gap,mix:opened?1:0,capAlpha:opened||state==='breath'?0:1},state,direct);
  setWall(!s.bg&&['glass','glass2','amber'].includes(p)?live.wall||'':'');
  report();
}
// A pixel sticker travels only three pixels over half of its 1.8 s cycle.
// Move it on pixel boundaries instead of scheduling 144 compositor frames/s.
let pixelPet=null,petTimer=null;
function syncPixelPet(){
  const active=root.dataset.state==='collapsed'&&S.island.stickerPixelated
    &&!live.minimized&&!LIVE.paused&&!document.hidden&&!reduceMotion.matches;
  const next=active?$('#badge .sticker-art'):null;
  if(next===pixelPet)return;
  clearTimeout(petTimer);
  if(pixelPet)pixelPet.style.removeProperty('transform');
  pixelPet=next;
  if(next)stepPixelPet();
}
function stepPixelPet(){
  if(!pixelPet?.isConnected){pixelPet=null;return;}
  const ms=performance.now()%1800;
  const frame=Math.floor(ms/300);
  pixelPet.style.transform='translateY('+(Math.abs(3-frame)-2)+'px)';
  petTimer=setTimeout(stepPixelPet,Math.ceil(300-ms%300));
}
function refreshHead(mode,side,state){
  const n=live.notice;
  switchContent($('#capInner'),state+'/'+mode+'/'+(n?.kind||'')+'/'+(n?.id||0)+'/'+(n?.control||'')+'/'+!!n?.copied,()=>updateHead(mode,side,state));
}
function updateHead(mode,side,state){
  const n=live.notice,hud=state==='hud',v=hud?noticeView(n):compact(mode,side);
  if(hud&&n.kind==='otp')$('#cap').setAttribute('aria-label',n.copied?'已复制验证码':'复制验证码 '+n.code);else $('#cap').removeAttribute('aria-label');
  const ownIcons=state==='collapsed'&&(mode==='battery'||mode.startsWith('quota'));
  if(side&&state==='collapsed'&&!ownIcons&&mode!=='music'&&LIVE.media?.thumbUrl)v[0]=art(LIVE.media.thumbUrl,WTYPES.music.ic);
  const s=S.island;
  if(state==='collapsed'&&!ownIcons){
    const pet=(s.stickerGlobal||s.style==='pixel')&&s.sticker!=='none'&&s.form!=='strip'?stickerArt(s.sticker,s.customStickers):'';
    if(root.classList.contains('ends')){
      const f=fpsInfo(),w=wxFor(),m=LIVE.media;
      v[0]=mode==='music'?art(m?.thumbUrl,WTYPES.music.ic):ico(mode==='weather'?WTYPES.weather.ic:WTYPES.sys.ic);
      const br=side?'\n':' ';
      v[1]=s.timer?.end&&!manualMode&&!root.classList.contains('show-countdown')?fmt(Math.max(0,Math.ceil((s.timer.end-Date.now())/1000))):
        mode==='music'?(m?.playing?beats:'已暂停'):mode==='weather'?(w&&!w.err?w.temp+'°':'—')+br+new Date().toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit'}):
        mode==='fps'?f.n+br+f.unit:Math.round(LIVE.sys.cpu)+'%'+br+(f.g?f.n+' FPS':'CPU');
      v[2]='';
    }
    if(pet)v[0]=pet;
  }
  html('#badge',v[0]);syncPixelPet();html('#first',v[1]);html('#second',v[2]);$('#badge').classList.toggle('playing',!ownIcons&&!!LIVE.media?.playing);
  const t=s.timer,backup=side&&state==='collapsed'&&mode!=='battery'?lowDevices()[0]:null;
  const chip=$('#timerChip'),hidden=state!=='collapsed'||!t?.end&&!backup;
  if(chip.hidden!==hidden)chip.hidden=hidden;
  if(!chip.hidden)put('#timerChip',t?.end?Math.max(0,Math.ceil((t.end-Date.now())/60000))+'′':backup.pct+'%');
}
function music(){
  const m=LIVE.media,sys=LIVE.sys,d=lowDevices()[0],w=wxFor(),f=fpsInfo();
  const audio=live.audio||volumeRead;
  html('#volume',ico(audio?.muted?'\uE74F':'\uE767'));$('#volume').title=audio?'系统音量 '+audio.pct+'% · 点击静音 / 滚轮调节':'系统音量不可用';
  html('#album',art(m?.thumbUrl,WTYPES.music.ic));$('#album').classList.toggle('playing',!!m?.playing);
  put('#song',m?.title||(S.island.music?'暂无播放':'音乐已关闭'));put('#artist',m?.artist||'');
  html('#play',ico(m?.playing?IC.pause:IC.play));animatePlay($('#play'),!!m?.playing);$('#play').title=m?.playing?'暂停':'播放';
  document.querySelectorAll('[data-media]').forEach(b=>b.disabled=!m);
  $('#position').value=m?.dur?mediaPos()/m.dur:0;put('#times',m?fmt(mediaPos())+' / '+fmt(m.dur||0):'—');
  const row=LIVE.lines[curLyricIndex()];
  const line=$('#line');if(!row)line.textContent=m?'等待歌词':'';
  karaoke(line,row);put('#translation',S.ly.trans&&row?.tr||'');
  put('#fpsValue',f.n+' '+f.unit);put('#weatherLabel',cityOf()||'天气');put('#weatherValue',w&&!w.err?w.temp+'° '+wx(w.code).t:'—');
  put('#netValue',fmtRate(sys.down)+'/s');put('#deviceLabel',d?'最低电量':'内存');put('#deviceValue',d?d.pct+'%':Math.round(sys.mem)+'%');
  $('.player-pick').disabled=!S.island.music;
}
function shelf(){
  const items=S.island.shelf;$('#emptyShelf').disabled=!items.length;
  for(const p of selected)if(!items.some(i=>i.p===p))selected.delete(p);
  html('#files',items.map((i,n)=>'<div class="bento file" data-index="'+n+'" tabindex="0" title="'+esc(i.p)+'">'+art(i.icon48||i.icon,IC.file)+'<span>'+esc(i.n)+'</span><button data-remove="'+n+'" aria-label="移除">×</button></div>').join('')||'<p class="empty">将文件或文件夹拖到这里</p>');
  document.querySelectorAll('#files .file').forEach(el=>el.classList.toggle('sel',selected.has(items[+el.dataset.index]?.p)));
  if(fileFocus&&!selected.size)releaseFocus();
}
function focusView(){
  const t=S.island.timer,seconds=t?.end?Math.max(0,Math.ceil((t.end-Date.now())/1000)):t?.left??minutes*60;
  put('#remaining',fmt(seconds));put('#startTimer',t?.end?'暂停':t?'继续':'开始');
  document.querySelectorAll('[data-min]').forEach(b=>b.setAttribute('aria-pressed',Number(b.dataset.min)===(t?.minutes??minutes)));
  $('#clearDone').hidden=!S.todos.some(t=>t.d);
  html('#todos',S.todos.map((t,i)=>'<div class="todo-line"><button class="todoRow '+(t.d?'done':'')+'" data-todo="'+i+'" data-key="'+esc(t.id)+'" aria-pressed="'+!!t.d+'"><i>'+(t.d?'✓':'')+'</i>'+esc(t.t)+'</button><button class="deleteTodo" data-del-todo="'+i+'" aria-label="删除待办">×</button></div>').join('')||'<p class="empty">暂无待办</p>');
}
function devices(){
  const p=live.peripherals;put('#connection',!p.installed?'未检测到监视器':p.online?'实时联动中':p.collecting?'星叙按需静默采集中':p.canCollect?'星叙按需采集 · 待命':'离线缓存');
  $('#refresh').disabled=!(p.online||p.canCollect)||p.collecting;$('#monitor').disabled=!p.installed;
  html('#devicesList',(p.error?'<p class="empty">'+esc(p.error)+'</p>':'')+(p.devices.map(d=>{
    const state=d.presence==='sleeping'?'休眠':d.presence==='disconnected'?'已断开':d.stale?'':d.full?'已充满':d.charging?'⚡':'';
    const status=[d.connection,d.pct==null?d.label||'电量未知':batteryText(d),state].filter(Boolean).join(' · ');
    const detail=status+(d.stale&&d.at?' '+new Date(d.at).toLocaleString('zh-CN'):'');
    return '<button class="bento device" data-compact="battery" title="'+esc(d.name+' · '+detail+' · 收起后显示外设电量')+'">'+ring(d)+'<span><b>'+esc(d.name)+'</b><small>'+esc(status)+'</small></span></button>';
  }).join('')||'<p class="empty">'+(p.installed?'暂无设备读数':'安装无线外设电量监视器后可查看电量')+'</p>'));
}
function render(){
  if(quotaOpen&&!live.quotas?.some(q=>q?.agents?.length)){setOpen(false);return;}
  scheduleRotation();
  layout();
  for(const b of drawer.querySelectorAll("[data-quota-tab]"))b.hidden=!live.quotas?.some(q=>q?.agents?.length);
  if(quotaOpen&&opened){paintQuotas();return;}
  $('#quotaPanel')?.remove();
  $('#deck').hidden=!isDeck();
  if(!opened)return;
  if(isDeck()){
    switchContent($('#deck'),S.island.style+'/'+tab,()=>{const changed=deckPage!==semanticPage(tab);paintDeck();if(changed)revealPage();});return;
  }
  movePill($('#navPill'),document.querySelector('nav [data-tab="'+tab+'"]'));
  switchContent($('#workPages'),tab,paintWorkbench);
}
function paintWorkbench(){
  $('#shelf footer small').textContent=S.island.shelfAutoRemove?'拖入暂存 · 投递成功后移除':'拖入暂存 · 投递后保留';
  put('#count',S.island.shelf.length||'');
  document.querySelectorAll('[data-tab]').forEach(b=>{b.setAttribute('aria-selected',b.dataset.tab===tab);$('#'+b.dataset.tab).hidden=b.dataset.tab!==tab;});
  ({music,shelf,focus:focusView,devices,clipboard:paintClipboard})[tab]();
  if(tab==='music'||tab==='devices')for(const card of $('#'+tab).querySelectorAll('[data-compact]')){
    const selected=card.dataset.compact===root.dataset.mode;
    const button=card.matches('button')?card:card.querySelector('.player-pick');
    if(selected)button.setAttribute('aria-current','true');else button.removeAttribute('aria-current');
    card.classList.toggle('active-compact',selected);
  }
}
function hold(yes){
  const id=hovering&&!opened&&live.notice?.id;
  if(yes&&id&&held!==id){clearTimeout(hover);held=id;X.island('notice-hover',{id,hold:true});}
  if(!yes&&held){X.island('notice-hover',{id:held,hold:false});held=0;}
}
function setOpen(value,page){
  if(!value)$('#translationPanel')?.remove();
  if(shelfDragging)return;
  if(value&&(live.clickThrough||live.minimized))return;
  clearTimeout(hover);clearTimeout(leave);clearTimeout(clickTimer);
  if(value&&live.full&&S.island.fullscreen!=='show'&&!live.notice)return;
  quotaOpen=!!(value&&!page&&!live.notice&&(opened?quotaOpen:quotaActive()));
  if(value&&!isDeck()&&!page&&tab==='weather')page='music';
  if(value&&isDeck()&&!page&&!opened)page=panelPage(semanticPage(activeMode()));
  if(value&&isDeck()&&page==='shelf'&&tab!=='shelf')shelfReturn=semanticPage(opened?tab:activeMode());
  if(opened!==value||(page&&page!==tab)){
    finishTilePick(true);
    const panel=value?page||tab:null;
    X.island('panel-tab',panel);
    if(panel==='clipboard')X.island('clips-list').then(receiveClips);
    else if(tab==='clipboard')forgetClips();
  }
  const entering=value&&(page||tab)==='devices'&&(!opened||tab!=='devices');
  if(page&&page!==tab){releaseFocus();tab=page;}
  if(!value&&isDeck()&&tab==='shelf')tab=panelPage(shelfReturn);
  if(value)hold(false);else{
    clearToasts();
    if(opened){clearTimeout(feedback);put('#feedback','');X.island('panel-closed');}
    overFiles=false;releaseFocus();
  }
  const wasOpen=opened;opened=value;render();report();
  if(opened&&!wasOpen&&isDeck())revealPage();
  if(value&&!wasOpen&&live.coach===1)X.island('coach-step',1);
  if(value&&tab==='music')X.island('volume-read').then(a=>{volumeRead=a;if(opened&&tab==='music')music();});
  if(entering)X.island('panel');
}
const hasUndo=()=>undoPending>0||!!$('#toast button:not(:disabled)');
window.onToastChange=()=>{if(opened&&!hovering&&!hasUndo())later();};
function later(){clearTimeout(leave);leave=setTimeout(()=>{if(!live.coach&&!shelfDragging&&!dragging&&!editing&&!overFiles&&!menuOpened&&!hasUndo())setOpen(false);},180);}
function releaseFocus(){focusTicket++;if(editing||fileFocus){editing=false;fileFocus=false;document.activeElement?.blur();X.island('focus',false);}}
async function chooseCompact(mode,announce){
  if(mode==='music'&&!S.island.music)return;
  resetRotation();rotationMode=null;
  activeMode(); // 先记下当前播放和游戏状态，手选内容优先到下次状态变化。
  manualMode=pendingMode=mode;
  render();
  if(announce&&opened)message('收起后显示：'+compactNames[mode]);
  if(mode.startsWith("quota")){pendingMode=null;return}
  const saved=await X.island('compact',mode).catch(()=>false);
  if(pendingMode!==mode)return;
  pendingMode=null;
  if(!saved){manualMode=null;if(opened)message('未能保存收起显示内容');}
  render();
}
function finishTilePick(commit){
  clearTimeout(tileTimer);
  const mode=tileMode;tileMode=null;
  if(commit&&mode)chooseCompact(mode,true);
}
function jumpTo(page){
  finishTilePick(false);
  if(page==='fps'){fold();X.send('main','cc','fps');}
  else if(page==='devices')setOpen(true,'devices');
}
function cycle(dir){
  squash(65);
  clearTimeout(hover);
  if(!opened&&S.island.trigger==='hover')coolUntil=performance.now()+S.island.delay;
  const modes=availableModes();if(!modes.length)return;
  chooseCompact(modes[(modes.indexOf(activeMode())+dir+modes.length)%modes.length],false);
}
function fold(){coolUntil=performance.now()+400;setOpen(false);}
root.addEventListener('mousedown',e=>{
  if(e.detail===2&&tileMode&&e.target.closest('[data-compact]')?.dataset.compact===tileMode)clearTimeout(tileTimer);
});
function scheduleHoverOpen(){
  clearTimeout(hover);
  if(!opened&&!dragging&&!menuOpened&&!live.notice&&(quotaActive()||S.island.trigger==='hover')){
    hover=setTimeout(()=>{if(!live.notice&&!capCycle.matches(':hover'))setOpen(true);},Math.max(S.island.delay,coolUntil-performance.now()));
  }
}
root.addEventListener('pointerenter',()=>{
  hovering=true;clearTimeout(leave);if(menuOpened)return;if(live.notice){hold(true);return;}
  if(quotaActive())resetRotation();
  scheduleHoverOpen();
});
capCycle.addEventListener('pointerenter',()=>clearTimeout(hover));
capCycle.addEventListener('pointerleave',e=>{
  if(root.contains(e.relatedTarget))scheduleHoverOpen();
});
root.addEventListener('pointerleave',()=>{hovering=false;hold(false);clearTimeout(hover);scheduleRotation();later();});
root.addEventListener('contextmenu',async e=>{
  e.preventDefault();if(menuOpened)return;
  const el=e.target.closest('.file,.fan-file'),p=el&&(el.dataset.path||S.island.shelf[+el.dataset.index]?.p);
  clearTimeout(hover);clearTimeout(leave);clearTimeout(clickTimer);menuOpened=true;resetRotation();
  try{
    const action=await X.island('menu',p||null);
    if(live.coach===4)X.island('coach-step',4);
    if(action==='remove')await removeWithUndo('shelf',{paths:[p]},'已从中转站移除');
    if(action==='open'||action==='reveal')await fileAction(p,action==='reveal');
  }finally{menuOpened=false;scheduleRotation();if(!root.matches(':hover'))later();}
});
root.addEventListener('pointerdown',async e=>{
  if(e.altKey&&e.button===0&&e.isPrimary){e.preventDefault();dragging=true;resetRotation();skipClick=true;root.classList.add('moving');offsetMessage(live.offset);clearTimeout(hover);root.setPointerCapture(e.pointerId);X.islandOffset('begin',[e.screenX,e.screenY]);return;}
  const clip=e.target.closest('.clip-image .clip-copy');
  if(clip&&opened&&tab==='clipboard'&&e.isPrimary&&e.button===0){
    const item=clipData.images.find(i=>i.id===clip.dataset.copy);
    if(item&&!shelfDragging){
      const result=await beginFilePress([item.p],e.clientX,e.clientY);
      if(result?.ok&&!result.started&&!result.cancelled&&clip.matches(':hover'))copyClip(clip);
    }
    return;
  }
  const fan=e.target.closest('.fan-file,#dragStack');
  if(fan&&opened&&tab==='shelf'&&e.isPrimary&&e.button===0&&!e.target.closest('[data-remove]')){
    if(!shelfDragging)beginFilePress(fan.id==='dragStack'?S.island.shelf.map(i=>i.p):[fan.dataset.path],e.clientX,e.clientY);
    return;
  }
  const file=e.target.closest('.file');
  if(file&&opened&&tab==='shelf'&&e.isPrimary&&e.button===0&&!e.target.closest('button')){
    const p=S.island.shelf[+file.dataset.index]?.p;
    if(p&&!shelfDragging)beginFilePress(selected.has(p)?[...selected]:[p],e.clientX,e.clientY);
    return;
  }
  if(editing&&!e.target.matches('input')&&e.target.closest('button'))e.preventDefault();
  if(e.target.matches('input')&&!editing){e.preventDefault();const field=e.target,ticket=++focusTicket;editing=true;
    if(await X.island('focus',true)&&ticket===focusTicket&&opened)field.focus();}
});
root.addEventListener('pointermove',e=>{if(dragging&&e.isPrimary)X.islandOffset('update',[e.screenX,e.screenY]);});
function offsetMessage(n){message(n===0?'已居中 0%':'偏移 '+(n>0?'+':'')+n+'%');}
function endMove(e){if(!dragging)return;dragging=false;root.classList.remove('moving');X.islandOffset('end',e?.type==='pointerup'?[e.screenX,e.screenY]:null);scheduleRotation();setTimeout(()=>skipClick=false,0);}
root.addEventListener('lostpointercapture',endMove);root.addEventListener('pointerup',endMove);
window.addEventListener('blur',()=>{if(menuOpened||shelfDragging||live.coach)return;hold(false);releaseFocus();endMove();if(opened&&!hasUndo())setOpen(false);});
root.addEventListener('focusout',()=>setTimeout(()=>{if(editing&&!document.activeElement.matches('input')){releaseFocus();if(!hovering)later();}},0));
async function volume(cmd,arg){
  const a=await X.island(cmd,arg);if(a){volumeRead=a;message(a.muted?'已静音 · '+a.pct+'%':'音量 '+a.pct+'%');if(opened&&tab==='music')music();}else message('未找到可用音频设备');
}
root.addEventListener('wheel',e=>{
  if(!e.deltaY)return;
  if(quotaOpen){const list=$('.quota-list');if(list&&!list.contains(e.target)){list.scrollTop+=e.deltaY;e.preventDefault();}return;}
  if(opened&&(shelfDragging||overFiles||dragging||menuOpened)){e.preventDefault();return;}
  if((opened&&tab==='music'&&e.target.closest('.player,#deckVolume'))||(!opened&&e.ctrlKey&&activeMode()==='music')){
    e.preventDefault();if(performance.now()>(root._volumeAt||0)){root._volumeAt=performance.now()+75;volume('volume-step',e.deltaY>0?-2:2);if(live.coach===2)X.island('coach-step',2);}return;
  }
  if(opened){
    if(e.target.closest('input,textarea'))return;
    const list=e.target.closest('.scroll');
    if(list&&(e.deltaY<0?list.scrollTop>1:list.scrollTop+list.clientHeight<list.scrollHeight-1))return;
    e.preventDefault();
    const now=performance.now();if(now-lastWheel<220)return;
    deltaWheel+=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?160:1);
    if(Math.abs(deltaWheel)<12)return;
    const step=Math.sign(deltaWheel);deltaWheel=0;lastWheel=now;
    const deck=isDeck(),pages=deck?cardOrder:workbenchTabs;
    const index=pages.indexOf(deck?semanticPage(tab):tab);
    const next=pages[(index+step+pages.length)%pages.length];
    if(deck){showDeckPage(next);showPageDots();}
    else{setOpen(true,next);if(live.coach===2)X.island('coach-step',2);}
    squash(65);return;
  }
  if(!opened&&!live.notice&&!live.full){e.preventDefault();if(performance.now()>(root._wheel||0)){root._wheel=performance.now()+200;cycle(e.deltaY>0?1:-1);}}},{passive:false});
root.addEventListener('click',async e=>{
  if(skipClick)return;
  const b=e.target.closest('button'),ds=b?.dataset||{};
  if(!opened){
    if(live.notice){const n=live.notice;if(n.kind==='bilibili'&&e.target.closest('[data-bili-read]')){X.island('extension-read',n.id);return;}if(['privacy','notify','translate','bilibili','ai_quota'].includes(n.kind)){X.island('extension-open',n.id);return;}if(n.kind==='clipboard'){setOpen(true,'clipboard');X.island('notice-open',n.id);return;}if(n.kind==='otp'){if(!n.copied&&await X.island('copy-code',n.id))squash(70);return;}setOpen(true,['track','osd'].includes(n.kind)?'music':n.kind==='timer'?'focus':'devices');X.island('notice-open',n.id);return;}
    if(b===capCycle){clearTimeout(clickTimer);cycle(1);return;}
    if(quotaActive()||S.island.trigger==='click')setOpen(true);
    else if(S.island.trigger==='double'){clearTimeout(clickTimer);if(e.detail<2)clickTimer=setTimeout(()=>cycle(1),300);}
    else cycle(1);return;
  }
  if(b?.hasAttribute('data-quota-tab')){quotaOpen=true;render();return;}
  if(ds.clipDelete){await X.island('clips-remove',ds.clipDelete);return;}
  if(ds.copy){if(!b.closest('.clip-image')||!e.detail)await copyClip(b);return;}
  if(b?.id==='clipClear'||(b?.id==='dockLink'&&tab==='clipboard')){
    if(await X.island('clips-clear')){message('已清空剪贴板');squash(65);}
    else message('系统剪贴板清空失败');
    return;
  }
  if(b?.id==='deckResetTimer'){await X.island('timer',0);squash(75);return;}
  if(b?.id==='dockLink'){showDeckPage(tab==='shelf'?shelfReturn:'shelf');return;}
  if(b?.id==='keepShelf'){await X.island('shelf-auto-remove',!S.island.shelfAutoRemove);return;}
  if(ds.quick){minutes=Number(ds.quick);await X.island('timer',minutes);squash(95);return;}
  if(b?.id==='deckTimer'){await X.island(S.island.timer?'timer-toggle':'timer',minutes);squash(95);return;}
  if(b?.id==='volume'||b?.id==='deckVolume'){volume('volume-mute');return;}
  if(b?.id==='fold'){if(live.coach===4)X.island('coach-step',4);fold();return;}
  if(ds.tab){if(live.coach===2&&ds.tab!==tab)X.island('coach-step',2);setOpen(true,ds.tab);return;}
  if(ds.media){X.media(ds.media);if(ds.media==='play')squash(75);return;}
  if(ds.jump){e.stopPropagation();jumpTo(ds.jump);return;}
  const card=e.target.closest('[data-compact]');
  if(card&&!e.target.closest('[data-seek],.controls')){
    finishTilePick(false);
    if(e.detail&&card.closest('.tile-actions')){
      if(e.detail===1){tileMode=card.dataset.compact;tileTimer=setTimeout(()=>finishTilePick(true),live.doubleClickMs||500);}
    }else chooseCompact(card.dataset.compact,true);
    return;
  }
  if(ds.remove!==undefined){await removeWithUndo('shelf',{paths:[S.island.shelf[+ds.remove]?.p]},'已从中转站移除');return;}
  if(b?.id==='emptyShelf'||b?.id==='deckEmptyShelf'){await removeWithUndo('shelf',{},'已清空中转站');return;}
  const el=e.target.closest('.file');
  if(el){const p=S.island.shelf[+el.dataset.index]?.p;if(!p)return;
    if(!e.ctrlKey)selected.clear();
    if(e.ctrlKey&&selected.has(p))selected.delete(p);else selected.add(p);
    shelf();
    if(selected.size){fileFocus=true;el.focus();}
    return;}
  if(b?.id==='clearDone'){await removeWithUndo('completed',{},'已清理完成的待办');return;}
  if(ds.delTodo!==undefined){const i=+ds.delTodo;await removeWithUndo('todo',{i,t:S.todos[i]?.t,id:S.todos[i]?.id},'已删除待办');return;}
  if(ds.todo!==undefined){await X.island('todo-toggle',{id:ds.key,done:b.getAttribute('aria-pressed')!=='true'});return;}
  if(ds.min){minutes=Number(ds.min);$('#minutes').value='';if(S.island.timer)await X.island('timer',0);focusView();return;}
  if(b?.id==='startTimer'){
    squash(85);
    if(S.island.timer)await X.island('timer-toggle');
    else{const n=$('#minutes').value===''?minutes:Number($('#minutes').value);
      if(!Number.isInteger(n)||n<1||n>1440){message('请输入 1 至 1440 分钟');return;}minutes=n;await X.island('timer',n);}return;
  }
  if(b?.id==='resetTimer'){minutes=S.island.timer?.minutes||minutes;await X.island('timer',0);return;}
  if(b?.id==='monitor'||b?.id==='refresh')message(await X.island(b.id));
});
$('#newTodo').onsubmit=async e=>{e.preventDefault();const input=$('#newTodo input');if(await X.island('todo-add',input.value))input.value='';};
document.addEventListener('keydown',e=>{
  if(opened&&isDeck()&&!shelfDragging&&!e.target.closest('input,textarea')){
    if(e.key==='Enter'&&e.target.matches('.fan-file')){e.preventDefault();fileAction(e.target.dataset.path);return;}
    if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();showDeckPage(cardOrder[(cardOrder.indexOf(semanticPage(tab))+(e.key==='ArrowRight'?1:-1)+cardOrder.length)%cardOrder.length]);return;}
  }
  if(live.coach&&e.key==='Escape'){X.island('coach-skip');return;}if(shelfDragging){if(e.key==='Escape')X.islandRelease(true);return;}if(opened&&e.key==='Escape')fold();
  if(tab==='shelf'&&opened&&fileFocus&&!e.target.closest('input,textarea,[contenteditable=true]')&&['Delete','Backspace'].includes(e.key)&&selected.size){e.preventDefault();removeWithUndo('shelf',{paths:[...selected]},'已从中转站移除');}});
root.addEventListener('dblclick',async e=>{
  if(e.target===capCycle)return;
  if(!opened&&live.notice?.kind==='otp')return;
  if(!opened&&S.island.trigger==='double'){setOpen(true);return;}
  const fan=e.target.closest('.fan-file');if(fan&&!e.target.closest('button')){await fileAction(fan.dataset.path);return;}
  const tile=e.target.closest('.tile-actions .tile');
  if(opened&&tile){jumpTo(tile.parentElement.querySelector('[data-jump]').dataset.jump);return;}
  const el=e.target.closest('.file');if(el&&!e.target.closest('button')){await fileAction(S.island.shelf[+el.dataset.index]?.p);}
});
window.addEventListener('pointerup',e=>{if(shelfDragging&&e.isPrimary&&e.button===0)X.islandRelease();},true);
async function beginFilePress(paths,x,y){
  shelfDragging=true;clearTimeout(leave);overFiles=false;root.classList.remove('drop');
  try{
    const result=await X.islandDrag(paths,x,y);
    if(typeof result?.hover==='boolean')hovering=result.hover;
    if(result?.started){skipClick=true;setTimeout(()=>{skipClick=false;},120);}
    if(!result?.ok)message(result?.message||'无法拖出文件，请重试');
    return result;
  }catch{message('无法拖出文件，请重试');}
  finally{
    shelfDragging=false;
    if(live.full&&S.island.fullscreen!=='show'&&!live.notice)setOpen(false);
    else if(!hovering)later();
  }
}
for(const type of ['dragenter','dragover'])root.addEventListener(type,e=>{
  if(shelfDragging){e.preventDefault();e.dataTransfer.dropEffect='none';return;}
  if(!Array.from(e.dataTransfer.types).includes('Files'))return;
  e.preventDefault();e.dataTransfer.dropEffect='copy';if(!overFiles){externalOrigin={opened,tab};overFiles=true;setOpen(true,'shelf');}clearTimeout(leave);
});
root.addEventListener('dragleave',e=>{if(!shelfDragging&&(!e.relatedTarget||!root.contains(e.relatedTarget))){overFiles=false;root.classList.remove('drop');if(externalOrigin&&isDeck()){setOpen(externalOrigin.opened,externalOrigin.tab);externalOrigin=null;}else later();}});
root.addEventListener('drop',async e=>{e.preventDefault();if(shelfDragging)return;externalOrigin=null;overFiles=false;root.classList.remove('drop');clearTimeout(leave);squash(150);
  const paths=Array.from(e.dataTransfer.files).slice(0,256).map(f=>X.pathOf(f));if(paths.length){const n=await X.island('shelf-add',paths);message([n.count&&'已暂存 '+n.count+' 项',n.duplicates&&n.duplicates+' 项已在暂存区',n.full&&'暂存区已满 24 项',n.invalid&&'无法读取 '+n.invalid+' 项'].filter(Boolean).join(' · '));}});
X.onState(s=>{
  if(S.island.music&&!s.island.music){LIVE.media=null;LIVE.lines=[];}
  else if(!S.island.music&&s.island.music){const env=X.env();LIVE.media=env.media;LIVE.lines=parseLrc(env.lyrics?.lrc,env.lyrics?.tr);}
  if(!pendingMode&&(S.island.compact!==s.island.compact&&manualMode!==s.island.compact||!s.island.contents.includes(manualMode)))manualMode=null;
  const previousStyle=S.island.style;S=s;if(previousStyle!==s.island.style&&opened)setOpen(true,isDeck()?panelPage(semanticPage(activeMode())):'music');else render();
});
X.onIsland(data=>{
  const becameFull=data.full&&!live.full,lastCoach=live.coach;
  live=data;updateTranslation();
  if(live.coach!==lastCoach)updateCoach(live.coach);
  if(dragging)offsetMessage(data.offset);
  if(live.clickThrough||live.minimized){hovering=false;clearTimeout(hover);hold(false);}
  if((becameFull||live.clickThrough||live.minimized)&&opened)setOpen(false);else render();
  hold(hovering&&!opened&&!!live.notice);report();
});
function showTranslation(){
  setOpen(true,'music');if(!opened)return;
  let panel=$('#translationPanel');
  if(!panel){
    panel=document.createElement('div');panel.id='translationPanel';
    panel.style.cssText='position:absolute;inset:5px 14px 12px;background:#18191e;color:white;border-radius:20px;padding:15px;display:flex;flex-direction:column;gap:10px;z-index:22;pointer-events:auto';
    panel.innerHTML='<header style="display:flex;gap:14px"><strong style="flex:1">划词翻译</strong><button>复制译文</button><button>收起</button></header><div style="flex:1;overflow:auto;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text"><small style="opacity:.65"></small><p></p></div>';
    panel.addEventListener('wheel',e=>e.stopPropagation());
    panel.addEventListener('pointerdown',e=>e.stopPropagation());
    panel.onclick=async e=>{e.stopPropagation();const b=panel.querySelectorAll('button');if(e.target===b[1])setOpen(false);if(e.target===b[0])b[0].textContent=await X.island('copy-translation')?'已复制':'复制失败'};
    drawer.append(panel);
  }
  updateTranslation();
}
function updateTranslation(){
  const p=$('#translationPanel');if(!p)return;
  const v=live.translation;if(!v){p.remove();return}
  p.querySelector('small').textContent=v.source||'';
  p.querySelector('p').textContent=v.warning||(v.busy?'正在翻译…':v.text||'');
  p.querySelector('button').disabled=!v.text;
}
X.on('nativeDetail',page=>page==='translate'?showTranslation():setOpen(true,page));
X.on('focusTodos',()=>{live.full=false;setOpen(true,'focus');});
window.onLive=k=>{
  if(k==='pause'){scheduleRotation();syncPixelPet();}
  if(k==='sys'){
    if(Number.isFinite(LIVE.sys.cpu)){
      historyCPU.push(LIVE.sys.cpu);if(historyCPU.length>18)historyCPU.shift();
    }
    // System readings never change the compact mode or its geometry. Keep the
    // clock and countdown current even when there is no active media session.
    if(!opened){
      const {mode,state}=root.dataset;
      if(!document.hidden&&state==='collapsed'&&(mode==='system'||mode==='weather'||S.island.timer?.end))
        refreshHead(mode,S.island.edge!=='top',state);
      return;
    }
  }
  if(!document.hidden&&['sys','fps','media','lyrics','weather','env','cover'].includes(k))render();
};
document.addEventListener('visibilitychange',()=>{scheduleRotation();syncPixelPet();});
installIslandMotion();
window.addEventListener('resize',()=>{render();report();});render();if(live.coach)updateCoach(live.coach);report();
