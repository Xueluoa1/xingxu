const root=$('#island'),stage=$('#stage'),drawer=$('#drawer'),content=$('#content');
const deviceGlyph={mouse:'\uE962',keyboard:'\uE765',headset:'\uE7F6',gamepad:'\uE7FC',device:'\uE772'};
const ico=g=>'<i class="i">'+g+'</i>';
const selected=new Set();
let live=X.islandGet()||{peripherals:{devices:[]}},opened=false,tab='music',shape='',geometryKey='';
let menuOpened=false,fileFocus=false;
let shelfDragging=false;
let hovering=false,dragging=false,overFiles=false,editing=false,skipClick=false,focusTicket=0;
let hover,leave,clickTimer,feedback,coolUntil=0,frame=0,until=0,lastHit='',held=0;
let manualMode=null,priorityKey='',minutes=25,wallSrc='',wallSize=null;
function put(id,v){const e=$(id),s=String(v??'');if(e.textContent!==s)e.textContent=s;}
function html(id,s){const e=$(id);if(e._html!==s){e.innerHTML=s;e._html=s;}}
function art(src,glyph){return typeof src==='string'&&src.startsWith('file:///')?'<img draggable="false" src="'+esc(src)+'" alt="">':ico(glyph);}
function lowDevices(){return live.peripherals.devices.filter(d=>!d.stale&&d.pct!==null).sort((a,b)=>a.pct-b.pct);}
function level(d){return d.charging?'#34d399':d.pct!=null&&d.pct<=live.peripherals.threshold?'#f87171':'var(--ac)';}
function ring(d){return '<span class="ring" style="--level:'+level(d)+'"><svg viewBox="0 0 34 34" aria-hidden="true"><circle cx="17" cy="17" r="15"/><circle cx="17" cy="17" r="15" pathLength="100" stroke-linecap="round" stroke-dasharray="'+(d.pct??0)+' 100"/></svg>'+ico(deviceGlyph[d.type]||deviceGlyph.device)+'</span>';}
function setWall(src){
  if(src===wallSrc)return;wallSrc=src;wallSize=null;const f=$('#frost');f.style.backgroundImage='none';
  if(!src||!src.startsWith('file:///'))return;
  const img=new Image();img.onload=()=>{if(src!==wallSrc)return;wallSize=[img.naturalWidth,img.naturalHeight];f.style.backgroundImage='url('+JSON.stringify(src)+')';report();};img.src=src;
}
function report(){
  const r=root.getBoundingClientRect(),rect=[r.left,r.top,r.width,r.height],key=rect.join(',');
  if(key!==lastHit){lastHit=key;X.hit({capture:false,rects:[rect]});}
  if(!wallSize||!live.screen)return;
  const d=live.screen,z=S.island.scale/100,cover=Math.max(d.width/wallSize[0],d.height/wallSize[1]);
  const w=wallSize[0]*cover,h=wallSize[1]*cover,f=$('#frost');
  f.style.backgroundSize=w/z+'px '+h/z+'px';
  f.style.backgroundPosition=((d.width-w)/2-d.x-r.x)/z+12+'px '+(((d.height-h)/2-d.y-r.y)/z+12)+'px';
}
function followMotion(){
  until=performance.now()+450;if(frame)return;
  function tick(){report();frame=performance.now()<until?requestAnimationFrame(tick):0;}
  frame=requestAnimationFrame(tick);
}
new ResizeObserver(report).observe(root);
function message(s){put('#feedback',s);clearTimeout(feedback);feedback=setTimeout(()=>put('#feedback',''),2200);}
function availableModes(){const s=S.island;return s.contents.filter(k=>k!=='music'||s.music);}
function activeMode(){
  const s=S.island,choices=availableModes();
  if(live.full&&s.fullscreen==='mini')return 'fps';
  const key=[!!LIVE.media?.playing,!!LIVE.fps.game,s.autoFps,s.autoMusic,choices.join(',')].join('|');
  if(key!==priorityKey){manualMode=null;priorityKey=key;}
  if(choices.includes(manualMode))return manualMode;
  if(s.autoFps&&LIVE.fps.game&&choices.includes('fps'))return 'fps';
  if(s.autoMusic&&LIVE.media?.playing&&choices.includes('music'))return 'music';
  return choices.includes(s.compact)?s.compact:choices.includes('system')?'system':choices[0]||'system';
}
const beats='<span class="beats" aria-hidden="true"><i></i><i></i><i></i><i></i></span>';
function fpsInfo(){const g=LIVE.fps.game;return {g,n:g?Math.round(g.fps):fpsDisplay(S.island.display).hz,unit:g?'FPS':'Hz'};}
function compact(mode,side){
  const m=LIVE.media,s=LIVE.sys,d=lowDevices(),t=new Date(),w=wxFor();
  if(mode==='music')return [art(m?.thumbUrl,WTYPES.music.ic),esc(m?.title||'暂无播放'),m?.playing?beats:''];
  if(mode==='fps'){const {g,n,unit}=fpsInfo(),low=LIVE.fps.round?.low;
    return ['<span class="tag">'+unit+'</span>',String(n),g?'Low '+(Number.isFinite(low)?Math.round(low):'—')+(side?'':' · '+Number(g.ms||0).toFixed(1)+'ms'):'刷新率'];}
  if(mode==='weather')return [ico(WTYPES.weather.ic),w&&!w.err?w.temp+'° '+esc(cityOf()):esc(cityOf()||'天气'),t.toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit'})];
  if(mode==='battery')return ['',d.length?d.slice(0,side?1:3).map(i=>'<span class="indicator" title="'+esc(i.name)+'" style="--level:'+level(i)+'">'+ico(deviceGlyph[i.type]||deviceGlyph.device)+i.pct+'%</span>').join(''):'暂无电量',''];
  return [side?ico(WTYPES.sys.ic):'','↓ '+fmtRate(s.down)+'/s',side?'CPU '+Math.round(s.cpu)+'%':'· CPU '+Math.round(s.cpu)+'% / 内存 '+Math.round(s.mem)+'%'];
}
function noticeView(n){
  if(n.kind==='track')return [art(n.cover,WTYPES.music.ic),esc(n.title),esc(n.artist)];
  if(n.kind==='timer')return [ico(WTYPES.clock.ic),'专注完成',n.minutes+' 分钟'];
  const d=n.device;return [ring(d),({low:'外设低电量',charging:'正在充电',full:'电池已充满',connected:'设备已连接'})[n.kind],esc(d.name)+' · '+(d.pct==null?esc(d.label||'电量未知'):d.pct+'%')];
}
function layout(){
  const s=S.island,p=s.preset||S.preset,ac=s.ac||PRESET_AC[p],z=s.scale/100,side=s.edge!=='top';
  const mini=live.full&&s.fullscreen==='mini',mode=activeMode();
  const state=opened?'expanded':live.notice?'hud':s.form==='strip'&&!mini&&!s.timer?.end?'breath':'collapsed';
  root.dataset.state=state;root.dataset.preset=p;root.dataset.edge=s.edge;root.dataset.mode=mode;
  root.classList.toggle('side',side);root.classList.toggle('drop',overFiles);
  stage.style.width=innerWidth/z+'px';stage.style.height=innerHeight/z+'px';stage.style.transform='scale('+z+')';
  const sizes=state==='breath'?(side?[s.thickness,96]:[108,s.thickness]):state==='expanded'?(side?[332,276]:[424,204]):state==='hud'?[316,56]:side?[40,154]:[({fps:232,music:244,system:250,battery:218,weather:200})[mode]+(s.timer?.end?20:0),36];
  const width=Math.min(sizes[0],state==='collapsed'&&!side?260:Infinity,innerWidth/z-(side&&state!=='breath'?s.gap:0));
  const height=Math.min(sizes[1],innerHeight/z-(!side&&state!=='breath'?s.gap:0));
  const radius=state==='expanded'?(s.r??(p==='mono'?14:26))+'px':state==='breath'?({top:'0 0 99px 99px',left:'0 99px 99px 0',right:'99px 0 0 99px'})[s.edge]:state==='hud'?'28px':'999px';
  const vars={'--w':width+'px','--h':height+'px','--radius':radius,'--inset':(state==='breath'?0:s.gap)+'px','--ac':ac,'--on-ac':lum(ac)>145?'#161310':'#fff','--iop':s.op/100,'--font':s.font,'--feedback-text':LIGHT_PRESETS.includes(p)?'#fff':'#161310'};
  for(const [k,v] of Object.entries(vars))root.style.setProperty(k,v);
  if(s.bg)root.style.setProperty('--custom-bg',hexA(s.bg,s.op/100));else root.style.removeProperty('--custom-bg');
  setWall(!s.bg&&['glass','glass2','amber'].includes(p)?live.wall||'':'');
  const key=[width,height,s.edge,s.gap,z,state].join('|');if(geometryKey!==key){geometryKey=key;followMotion();}
  const shapeKey=state+'|'+(opened?tab:'');
  if(shape!==shapeKey){shape=shapeKey;content.classList.remove('arriving');void content.offsetWidth;content.classList.add('arriving');}
  return {mode,side,state};
}
function updateHead(mode,side,state){
  const n=live.notice,hud=state==='hud',v=hud?noticeView(n):compact(mode,side);
  if(side&&state==='collapsed'&&mode!=='music'&&LIVE.media?.thumbUrl)v[0]=art(LIVE.media.thumbUrl,WTYPES.music.ic);
  html('#badge',v[0]);html('#first',v[1]);html('#second',v[2]);$('#badge').classList.toggle('playing',!!LIVE.media?.playing);
  const s=S.island,t=s.timer,backup=side&&state==='collapsed'&&mode!=='battery'?lowDevices()[0]:null;
  const chip=$('#timerChip');chip.hidden=state!=='collapsed'||!t?.end&&!backup;
  if(!chip.hidden)put('#timerChip',t?.end?Math.max(0,Math.ceil((t.end-Date.now())/60000))+'′':backup.pct+'%');
}
function music(){
  const m=LIVE.media,sys=LIVE.sys,d=lowDevices()[0],w=wxFor(),f=fpsInfo();
  html('#album',art(m?.thumbUrl,WTYPES.music.ic));$('#album').classList.toggle('playing',!!m?.playing);
  put('#song',m?.title||(S.island.music?'暂无播放':'音乐已关闭'));put('#artist',m?.artist||'');
  html('#play',ico(m?.playing?IC.pause:IC.play));$('#play').title=m?.playing?'暂停':'播放';
  document.querySelectorAll('[data-media]').forEach(b=>b.disabled=!m);
  $('#position').value=m?.dur?mediaPos()/m.dur:0;put('#times',m?fmt(mediaPos())+' / '+fmt(m.dur||0):'—');
  put('#line',LIVE.lines[curLyricIndex()]?.x||(m?'等待歌词':''));
  put('#fpsValue',f.n+' '+f.unit);put('#weatherLabel',cityOf()||'天气');put('#weatherValue',w&&!w.err?w.temp+'° '+wx(w.code).t:'—');
  put('#netValue',fmtRate(sys.down)+'/s');put('#deviceLabel',d?'最低电量 ↗':'内存 ↗');put('#deviceValue',d?d.pct+'%':Math.round(sys.mem)+'%');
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
  html('#todos',S.todos.map((t,i)=>'<div class="todo-line"><button class="todoRow '+(t.d?'done':'')+'" data-todo="'+i+'" aria-pressed="'+!!t.d+'"><i>'+(t.d?'✓':'')+'</i>'+esc(t.t)+'</button><button class="deleteTodo" data-del-todo="'+i+'" aria-label="删除待办">×</button></div>').join('')||'<p class="empty">暂无待办</p>');
}
function devices(){
  const p=live.peripherals;put('#connection',!p.installed?'未检测到监视器':p.online?'实时联动中':p.collecting?'星叙按需静默采集中':p.canCollect?'星叙按需采集 · 待命':'离线缓存');
  $('#refresh').disabled=!(p.online||p.canCollect)||p.collecting;$('#monitor').disabled=!p.installed;
  html('#devicesList',(p.error?'<p class="empty">'+esc(p.error)+'</p>':'')+(p.devices.map(d=>{
    const status=[d.connection,d.pct==null?d.label||'电量未知':d.pct+'%',d.full?'已充满':d.charging?'⚡':'',d.stale?'休眠缓存':''].filter(Boolean).join(' · ');
    const detail=status+(d.stale&&d.at?' '+new Date(d.at).toLocaleString('zh-CN'):'');
    return '<article class="bento device" title="'+esc(d.name+' · '+detail)+'">'+ring(d)+'<div><b>'+esc(d.name)+'</b><small>'+esc(status)+'</small></div></article>';
  }).join('')||'<p class="empty">'+(p.installed?'暂无设备读数':'安装无线外设电量监视器后可查看电量')+'</p>'));
}
function render(){
  const {mode,side,state}=layout();$('#cap').hidden=opened;drawer.hidden=!opened;
  if(!opened){if(state!=='breath')updateHead(mode,side,state);return;}
  put('#count',S.island.shelf.length||'');
  document.querySelectorAll('[data-tab]').forEach(b=>{b.setAttribute('aria-selected',b.dataset.tab===tab);$('#'+b.dataset.tab).hidden=b.dataset.tab!==tab;});
  ({music,shelf,focus:focusView,devices})[tab]();
}
function hold(yes){
  const id=hovering&&!opened&&live.notice?.id;
  if(yes&&id&&held!==id){clearTimeout(hover);held=id;X.island('notice-hover',{id,hold:true});}
  if(!yes&&held){X.island('notice-hover',{id:held,hold:false});held=0;}
}
function setOpen(value,page){
  if(shelfDragging)return;
  clearTimeout(hover);clearTimeout(leave);clearTimeout(clickTimer);
  if(value&&live.full&&S.island.fullscreen!=='show'&&!live.notice)return;
  const shelf=value&&(page||tab)==='shelf';
  if(shelf!==(opened&&tab==='shelf'))X.island('shelf-focusable',shelf);
  const entering=value&&(page||tab)==='devices'&&(!opened||tab!=='devices');
  if(page&&page!==tab){releaseFocus();tab=page;}
  if(value)hold(false);else{clearToasts();if(opened)X.island('panel-closed');overFiles=false;releaseFocus();}
  opened=value;render();report();if(entering)X.island('panel');
}
const hasUndo=()=>undoPending>0||!!$('#toast button:not(:disabled)');
window.onToastChange=()=>{if(opened&&!hovering&&!hasUndo())later();};
function later(){clearTimeout(leave);leave=setTimeout(()=>{if(!shelfDragging&&!dragging&&!editing&&!overFiles&&!menuOpened&&!hasUndo())setOpen(false);},180);}
function releaseFocus(){focusTicket++;if(editing||fileFocus){editing=false;fileFocus=false;document.activeElement?.blur();X.island('focus',false);}}
function cycle(dir){
  clearTimeout(hover);
  const modes=availableModes();if(!modes.length)return;
  manualMode=modes[(modes.indexOf(activeMode())+dir+modes.length)%modes.length];X.island('compact',manualMode);render();
}
function fold(){coolUntil=performance.now()+400;setOpen(false);}
root.addEventListener('pointerenter',()=>{
  hovering=true;clearTimeout(leave);if(menuOpened)return;if(live.notice){hold(true);return;}
  if(!opened&&!dragging&&S.island.trigger==='hover'&&performance.now()>=coolUntil)hover=setTimeout(()=>setOpen(true),S.island.delay);
});
root.addEventListener('pointerleave',()=>{hovering=false;hold(false);clearTimeout(hover);later();});
root.addEventListener('contextmenu',async e=>{
  e.preventDefault();if(menuOpened)return;
  const el=e.target.closest('.file'),p=el&&S.island.shelf[+el.dataset.index]?.p;
  clearTimeout(hover);clearTimeout(leave);clearTimeout(clickTimer);menuOpened=true;
  try{
    const action=await X.island('menu',p||null);
    if(action==='remove')await removeWithUndo('shelf',{paths:[p]},'已从中转站移除');
    if(action==='open'||action==='reveal')await fileAction(p,action==='reveal');
  }finally{menuOpened=false;if(!root.matches(':hover'))later();}
});
root.addEventListener('pointerdown',async e=>{
  if(e.altKey&&e.button===0){e.preventDefault();dragging=true;skipClick=true;root.classList.add('moving');offsetMessage(S.island.offset);clearTimeout(hover);root.setPointerCapture(e.pointerId);X.islandOffset('begin');return;}
  const file=e.target.closest('.file');
  if(file&&opened&&tab==='shelf'&&e.isPrimary&&e.button===0&&!e.target.closest('button')){
    const p=S.island.shelf[+file.dataset.index]?.p;
    if(p&&!shelfDragging)beginFilePress(p,e.clientX,e.clientY);
    return;
  }
  if(editing&&!e.target.matches('input')&&e.target.closest('button'))e.preventDefault();
  if(e.target.matches('input')&&!editing){e.preventDefault();const field=e.target,ticket=++focusTicket;editing=true;
    if(await X.island('focus',true)&&ticket===focusTicket&&opened)field.focus();}
});
root.addEventListener('pointermove',()=>{if(dragging)X.islandOffset('update');});
function offsetMessage(n){message(n===0?'已居中 0%':'偏移 '+(n>0?'+':'')+n+'%');}
function endMove(){if(!dragging)return;dragging=false;root.classList.remove('moving');X.islandOffset('end');setTimeout(()=>skipClick=false,0);}
root.addEventListener('lostpointercapture',endMove);root.addEventListener('pointerup',endMove);
window.addEventListener('blur',()=>{if(menuOpened||shelfDragging)return;hold(false);releaseFocus();endMove();if(opened&&!hasUndo())setOpen(false);});
root.addEventListener('focusout',()=>setTimeout(()=>{if(editing&&!document.activeElement.matches('input')){releaseFocus();if(!hovering)later();}},0));
root.addEventListener('wheel',e=>{if(!opened&&!live.notice&&!live.full){e.preventDefault();if(performance.now()>(root._wheel||0)){root._wheel=performance.now()+200;cycle(e.deltaY>0?1:-1);}}},{passive:false});
root.addEventListener('click',async e=>{
  if(skipClick)return;
  const b=e.target.closest('button'),ds=b?.dataset||{};
  if(!opened){
    if(live.notice){const n=live.notice;setOpen(true,n.kind==='track'?'music':n.kind==='timer'?'focus':'devices');X.island('notice-open',n.id);return;}
    if(S.island.trigger==='click')setOpen(true);
    else if(S.island.trigger==='double'){clearTimeout(clickTimer);if(e.detail<2)clickTimer=setTimeout(()=>cycle(1),300);}
    else cycle(1);return;
  }
  if(b?.id==='fold'){fold();return;}
  if(ds.tab){setOpen(true,ds.tab);return;}
  if(ds.media){X.media(ds.media);return;}
  if(b?.id==='fpsTile'){fold();X.send('main','cc','fps');return;}
  if(b?.id==='deviceTile'){setOpen(true,'devices');return;}
  if(ds.remove!==undefined){await removeWithUndo('shelf',{paths:[S.island.shelf[+ds.remove]?.p]},'已从中转站移除');return;}
  if(b?.id==='emptyShelf'){await removeWithUndo('shelf',{},'已清空中转站');return;}
  const el=e.target.closest('.file');
  if(el){const p=S.island.shelf[+el.dataset.index]?.p;if(!p)return;
    if(!e.ctrlKey)selected.clear();
    if(e.ctrlKey&&selected.has(p))selected.delete(p);else selected.add(p);
    shelf();
    if(selected.size){fileFocus=true;el.focus();}
    return;}
  if(b?.id==='clearDone'){await removeWithUndo('completed',{},'已清理完成的待办');return;}
  if(ds.delTodo!==undefined){const i=+ds.delTodo;await removeWithUndo('todo',{i,t:S.todos[i]?.t,id:S.todos[i]?.id},'已删除待办');return;}
  if(ds.todo!==undefined){const i=+ds.todo;await X.island('todo-toggle',{i,t:S.todos[i]?.t});return;}
  if(ds.min){minutes=Number(ds.min);$('#minutes').value='';if(S.island.timer)await X.island('timer',0);focusView();return;}
  if(b?.id==='startTimer'){
    if(S.island.timer)await X.island('timer-toggle');
    else{const n=$('#minutes').value===''?minutes:Number($('#minutes').value);
      if(!Number.isInteger(n)||n<1||n>1440){message('请输入 1 至 1440 分钟');return;}minutes=n;await X.island('timer',n);}return;
  }
  if(b?.id==='resetTimer'){minutes=S.island.timer?.minutes||minutes;await X.island('timer',0);return;}
  if(b?.id==='monitor'||b?.id==='refresh')message(await X.island(b.id));
});
$('#newTodo').onsubmit=async e=>{e.preventDefault();const input=$('#newTodo input');if(await X.island('todo-add',input.value))input.value='';};
document.addEventListener('keydown',e=>{if(shelfDragging){if(e.key==='Escape')X.islandRelease(true);return;}if(opened&&e.key==='Escape')fold();
  if(tab==='shelf'&&opened&&fileFocus&&!e.target.closest('input,textarea,[contenteditable=true]')&&['Delete','Backspace'].includes(e.key)&&selected.size){e.preventDefault();removeWithUndo('shelf',{paths:[...selected]},'已从中转站移除');}});
root.addEventListener('dblclick',async e=>{
  if(!opened&&S.island.trigger==='double'){setOpen(true);return;}
  const el=e.target.closest('.file');if(el&&!e.target.closest('button')){await fileAction(S.island.shelf[+el.dataset.index]?.p);}
});
window.addEventListener('pointerup',e=>{if(shelfDragging&&e.isPrimary&&e.button===0)X.islandRelease();},true);
async function beginFilePress(p,x,y){
  shelfDragging=true;clearTimeout(leave);overFiles=false;root.classList.remove('drop');
  try{
    const result=await X.islandDrag(selected.has(p)?[...selected]:[p],x,y);
    if(typeof result?.hover==='boolean')hovering=result.hover;
    if(result?.started){skipClick=true;setTimeout(()=>{skipClick=false;},120);}
    if(!result?.ok)message(result?.message||'无法拖出文件，请重试');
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
  e.preventDefault();e.dataTransfer.dropEffect='copy';if(!overFiles){overFiles=true;setOpen(true,'shelf');}clearTimeout(leave);
});
root.addEventListener('dragleave',e=>{if(!shelfDragging&&(!e.relatedTarget||!root.contains(e.relatedTarget))){overFiles=false;root.classList.remove('drop');later();}});
root.addEventListener('drop',async e=>{e.preventDefault();if(shelfDragging)return;overFiles=false;root.classList.remove('drop');clearTimeout(leave);
  const paths=Array.from(e.dataTransfer.files).slice(0,256).map(f=>X.pathOf(f));if(paths.length){const n=await X.island('shelf-add',paths);message([n.count&&'已暂存 '+n.count+' 项',n.duplicates&&n.duplicates+' 项已在暂存区',n.full&&'暂存区已满 24 项',n.invalid&&'无法读取 '+n.invalid+' 项'].filter(Boolean).join(' · '));}});
X.onState(s=>{
  if(S.island.music&&!s.island.music){LIVE.media=null;LIVE.lines=[];}
  else if(!S.island.music&&s.island.music){const env=X.env();LIVE.media=env.media;LIVE.lines=parseLrc(env.lyrics?.lrc);}
  if(S.island.compact!==s.island.compact&&manualMode!==s.island.compact)manualMode=null;
  S=s;render();
});
X.onIsland(data=>{const becameFull=data.full&&!live.full;live=data;if(dragging)offsetMessage(data.offset);if(becameFull&&opened)setOpen(false);else render();hold(hovering&&!opened&&!!live.notice);report();});
X.on('focusTodos',()=>{live.full=false;setOpen(true,'focus');});
window.onLive=k=>{if(!document.hidden&&['sys','fps','media','lyrics','weather','env'].includes(k))render();};
window.addEventListener('resize',()=>{render();report();});render();report();
