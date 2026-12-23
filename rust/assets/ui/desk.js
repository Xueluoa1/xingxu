/* =================== 桌面插件层（desk：贴桌面；deskTop：置顶） =================== */
const ROLE=X.role,DBG=X.debug;
const L=$('#layer');
let selW=null,drag=null,menuOpen=false,cropOpen=false,dndInside=false,folderOpen=false;
let hiddenFolder=null;
const mine=w=>(w.top||(w.type==='lyrics'&&S.ly.top))?ROLE==='deskTop':ROLE==='desk';
const ox=()=>ENV.wa.x-ENV.bounds.x,oy=()=>ENV.wa.y-ENV.bounds.y;

/* ---- 点击区域上报：光标在插件、菜单上时窗口接收鼠标，其他位置穿透到桌面 ---- */
let hitRaf=0;
function reportHit(immediate=false){
  cancelAnimationFrame(hitRaf);
  const publish=()=>{
  const r=[...L.querySelectorAll('.wg:not(.folder-source-hidden)')].filter(e=>e.getClientRects().length).map(e=>{const b=e.getBoundingClientRect();return[b.left-4,b.top-4,b.width+8,b.height+8]});
  document.querySelectorAll('#toast button,#aliasBox:not([hidden])').forEach(el=>{const b=el.getBoundingClientRect();r.push([b.left,b.top,b.width,b.height]);});
  const c=$('#ctx');if(c.style.display==='block'){const b=c.getBoundingClientRect();r.push([b.left,b.top,b.width,b.height])}
  X.hit({rects:r,capture:!!(drag||cropOpen||menuOpen||dndInside||folderOpen),folder:folderOpen ? folderSession.token : null})};
  if(immediate)publish();else hitRaf=requestAnimationFrame(publish);
}

// 同屏分辨率、DPI、任务栏占位也会改变工作区。两层共用所有可见插件的
// 逻辑边界，临时缩放整个布局，避免逐个夹到边缘而重叠。不改动保存的几何数据。
let desktopScale=1;
const desktopArea=()=>({width:ENV.wa.width/desktopScale,height:ENV.wa.height/desktopScale});
function fitDesktop(){
  const {width,height}=ENV.wa;
  if(!(width>0&&height>0))return false;
  let right=width,bottom=height;
  for(const w of S.widgets){
    if(!w.vis||(w.type==='lyrics'&&!S.on.dlyric))continue;
    // 只对极端离屏的旧坐标限制参考跨度，单个大插件仍须完整显示。
    right=Math.max(right,w.w,Math.min(3*width,Math.max(0,w.x)+w.w));
    bottom=Math.max(bottom,w.h,Math.min(3*height,Math.max(0,w.y)+w.h));
  }
  const scale=Math.min(width/right,height/bottom);
  if(scale===desktopScale)return false;
  desktopScale=scale;
  L.style.transformOrigin='0 0';
  L.style.transform=scale===1?'':'scale('+scale+')';
  L.style.width=L.style.height=scale===1?'':(100/scale)+'%';
  return true;
}
function visiblePosition(w) {
  const {width,height}=desktopArea();
  return {x:clamp(w.x,0,Math.max(0,width-w.w)),y:clamp(w.y,0,Math.max(0,height-w.h))};
}
function editingWidget(){
  const field=document.activeElement;
  return $('#aliasBox')?.dataset.widget || (L.contains(field)&&field.matches('input,textarea')?field.closest('.wg')?.dataset.id:null);
}
function finishWidgetEdit(){
  const editing=editingWidget();
  for(const el of L.querySelectorAll('.wg[data-deferred]')){
    const w=findW(el.dataset.id);if(!w||w.id===editing)continue;
    delete el.dataset.deferred;remount(w);
  }
}
L.addEventListener('focusout',()=>setTimeout(finishWidgetEdit,0));
function renderWidgets(previous){
  clearFolderDrag();
  const scaleChanged=fitDesktop();
  const existing=new Map([...L.querySelectorAll('.wg')].map(el=>[el.dataset.id,el]));
  const before=new Map(previous?.widgets.map(w=>[w.id,w]));
  const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
  const themeChanged=scaleChanged||!previous||previous.preset!==S.preset||!same(previous.settings,S.settings);
  const content={todo:'todos',lyrics:'ly',sys:'sysItems'};
  const editing=editingWidget();
  for(const w of S.widgets){
    if(!S.on.widgets||!w.vis||!mine(w)||(w.type==='lyrics'&&!S.on.dlyric))continue;
    let el=existing.get(w.id);existing.delete(w.id);
    if(el){
      const key=content[w.type];
      if(!el.hasAttribute('data-deferred')&&!themeChanged&&same(before.get(w.id),w)&&(!key||same(previous[key],S[key])))continue;
      if(w.id===editing){el.dataset.deferred='';continue;}
      delete el.dataset.deferred;
    }else{el=document.createElement('div');el.className='wg';el.dataset.id=w.id;L.appendChild(el);}
    mountWidget(w,el);styleWidget(w,el);
  }
  for(const el of existing.values())el.remove();
  ExtDesk.sync();updateDynamic();onLine(true);reportHit();
}
function cropBox(w,W,H){const s=w.s,iw=s.iw,ih=s.ih,c=s.crop||{cx:.5,cy:.5,z:1};const sc=Math.max(W/iw,H/ih)*c.z,bw=iw*sc,bh=ih*sc;
  return{bw,bh,x:clamp(W/2-c.cx*bw,W-bw,0),y:clamp(H/2-c.cy*bh,H-bh,0)}}
// 只替换显示用的 URL。裁剪、导出和设置始终引用原件。
function previewSource(w,width,height,scale){
  const s=w.s,src=s.img,prefix='http://xingxu.localhost/image/';
  if(!src?.startsWith(prefix)||!(s.iw>0&&s.ih>0))return src;
  const {bw,bh}=s.fit==='stretch'?{bw:width,bh:height}:cropBox(w,width,height);
  const bucket=n=>Math.ceil(n*devicePixelRatio*scale/64)*64;
  const pw=bucket(bw),ph=bucket(bh);
  if(!(pw>0&&ph>0&&pw<=8192&&ph<=8192)||pw>=s.iw||ph>=s.ih)return src;
  return 'http://xingxu.localhost/preview/'+pw+'x'+ph+'/'+src.slice(prefix.length);
}
function widgetImage(w,im,width=w.w,height=w.h,scale=desktopScale){
  const src=previewSource(w,width,height,scale);
  if(im._source!==src){im.style.backgroundImage='url("'+src+'")';im._source=src;}
  placeImg(w,im,width,height);
}
function placeImg(w,im,width=w.w,height=w.h){
  if(w.s.fit==='stretch'){im.style.backgroundSize='100% 100%';im.style.backgroundPosition='center';return}
  if(!w.s.iw){im.style.backgroundSize='cover';im.style.backgroundPosition='center';return}
  const b=cropBox(w,width,height);im.style.backgroundSize=`${b.bw}px ${b.bh}px`;im.style.backgroundPosition=`${b.x}px ${b.y}px`}
// 玻璃风格：用壁纸副本模拟磨砂（按插件在屏幕上的位置对齐）
function placeFrost(w,e,{x,y,width=w.w,height=w.h}=visiblePosition(w)){
  // 动态壁纸软件无法被读取：用户指定了磨砂背景图片时优先使用它
  const useWall=S.settings.frost!==false&&w.type!=='photo'&&!w.s.img&&!w.s.bg;
  const src=useWall?(S.settings.frostImg||ENV.wall):null;
  const preset=effPreset(w);
  const left=x+ox()/desktopScale,top=y+oy()/desktopScale;
  const wallWidth=ENV.bounds.width/desktopScale,wallHeight=ENV.bounds.height/desktopScale;
  LiquidGlass.update(e,preset==='liquid'?src:null,[left,top,width,height,wallWidth,wallHeight,w.s.r??22,w.s.ac||PRESET_AC.liquid,devicePixelRatio*desktopScale]);
  const p=preset,on=['glass','glass2','amber'].includes(p)&&src;
  let f=e.querySelector(':scope>.frost');
  if(!on){if(f)f.remove();return}
  if(!f){f=document.createElement('div');f.className='frost';f.innerHTML='<i></i>';e.prepend(f)}
  const i=f.firstChild;i.style.backgroundImage=`url("${src}")`;i.style.backgroundSize='cover';i.style.backgroundPosition='center';
  Object.assign(i.style,{left:-left+'px',top:-top+'px',width:wallWidth+'px',height:wallHeight+'px'});
  f.classList.toggle('g2',p==='glass2');
  f.classList.toggle('g3',p==='amber')}
function styleWidget(w,e){
  e=e||L.querySelector(`.wg[data-id="${w.id}"]`);if(!e)return;
  const p=effPreset(w);
  e.className=`wg p-${p}${w.lock||S.settings.lockAll?' locked':''}${selW===w.id?' sel':''}`;
  const pos=visiblePosition(w);
  Object.assign(e.style,{left:pos.x+'px',top:pos.y+'px',width:w.w+'px',height:w.h+'px',zIndex:5});
  applyWidgetSurface(w,e);
  e.classList.toggle('folder-source-hidden',w.id===hiddenFolder);
  e.dataset.t=w.type;
  styleWidgetLayers(w,e,pos);
}
function applyWidgetSurface(w,e){
  const p=effPreset(w);
  e.style.setProperty('--op',w.s.op/100);e.style.setProperty('--ac',w.s.ac||PRESET_AC[p]);
  e.style.setProperty('--r',(w.s.r??PRESET_R[p])+'px');e.style.setProperty('--fs',(14*w.s.fs/100)+'px');e.style.setProperty('--wf',`"${w.s.font}"`);
  e.style.background=w.s.bg?hexA(w.s.bg,w.s.op/100):'';
}
function styleWidgetLayers(w,e,pos){
  const p=effPreset(w);
  if(w.type==='photo'){const pk=(w.s.img?'i':'')+(w.link?'l:'+w.link.p:'');if(e.dataset.pk!==pk){e.dataset.pk=pk;mountWidget(w,e)}e.title=w.link?'双击打开：'+w.link.n:'';e.classList.toggle('linked',!!w.link)}
  let im=e.querySelector(':scope>.wimg');
  if(w.s.img){if(!im){im=document.createElement('div');im.className='wimg';e.prepend(im)}
    im.style.setProperty('--dim',(w.s.imgDim??25)/100);widgetImage(w,im)}
  else if(im)im.remove();
  placeFrost(w,e,pos);
  if(w.type==='lyrics'){const lt=LIGHT_PRESETS.includes(p);e.style.setProperty('--lc',lyC(lt));e.style.setProperty('--lh',lyH(lt,p,w.s.bg));e.style.opacity=S.ly.op/100}
}
const dockItems=w=>w.type==='sysentry'?SYS_ITEMS.map(k=>({k})):(w.items||[]);
function dockHTML(w){
  const sys=w.type==='sysentry',items=dockItems(w);
  const t=items.map((it,i)=>{const d=it.k?SC[it.k]:it;const g=d.icon?`<div class="g img"><img src="${esc(d.icon)}" alt=""></div>`:`<div class="g" style="background:${d.bg||'#5b6474'}"><i class="i">${d.ic||IC.file}</i></div>`;
    return `<div class="tile" data-a="tile" data-i="${i}" ${sys?'':'draggable="true"'} title="${esc(d.n)}">${g}<span>${esc(d.n)}</span></div>`}).join('');
  return `<div class="in" style="padding:8px 10px"><div class="dock ${w.s.dir==='v'?'v':''}" ${sys?'':'data-dock="1"'}>${t||'<div class="dock-empty">把桌面快捷方式或文件拖到这里</div>'}</div></div>`}
function organizerHTML(w,head){
  const tiles=(w.items||[]).map((item,index)=>{
    const icon=item.icon?`<img src="${esc(item.icon)}" draggable="false" alt="">`:`<i class="i">${IC.file}</i>`;
    return `<button type="button" class="box-item" draggable="true" data-a="boxItem" data-i="${index}" title="${esc(item.p)}">${icon}<span>${esc(item.n)}</span></button>`;
  });
  const content=tiles.length?tiles.join(''):'<div class="box-empty">拖入文件、程序或快捷方式</div>';
  return `<div class="in box-inner">${head}<div class="box-grid" data-a="boxGrid" style="--box-count:${Math.max(1,tiles.length)}">${content}</div></div>`;
}
function remount(w){const e=L.querySelector(`.wg[data-id="${w.id}"]`);if(e){mountWidget(w,e);styleWidget(w,e);updateDynamic();reportHit()}}
function setDir(w,v){w.s.dir=v;if((v==='v'&&w.w>w.h)||(v==='h'&&w.h>w.w)){const t=w.w;w.w=Math.max(80,w.h);w.h=Math.max(70,t)}if(fitDesktop())renderWidgets();else remount(w);save()}
const calendarMonths=new Map();
function calHTML(w){const now=new Date(),month=calendarMonths.get(w.id)||0,shown=new Date(now.getFullYear(),now.getMonth()+month,1),y=shown.getFullYear(),m=shown.getMonth(),f=new Date(y,m,1).getDay(),dn=new Date(y,m+1,0).getDate(),pd=new Date(y,m,0).getDate();
  let c=[...WK].map(x=>`<span class="h">${x}</span>`).join('');
  for(let i=f-1;i>=0;i--)c+=`<span class="o">${pd-i}</span>`;
  for(let i=1;i<=dn;i++){const wd=(f+i-1)%7;c+=`<span class="${!month&&i===now.getDate()?'t':(wd===0||wd===6)?'hol':''}">${i}</span>`}
  return `<div class="in"><div class="ttl"><i class="i">${WTYPES.calendar.ic}</i>${y}年${m+1}月<span class="widget-tools"><button data-a="calPrev" title="上月">‹</button>${month?'<button data-a="calNow">今</button>':''}<button data-a="calNext" title="下月">›</button></span></div><div class="cal">${c}</div></div>`}
function mountWidget(w,e){
  const t=WTYPES[w.type];let h='';
  const head=`<div class="ttl"><i class="i">${t.ic}</i>${t.n}</div>`;
  if(ExtDesk.has(w.type))h=ExtDesk.card(w.type,head,w);
  else switch(w.type){
    case 'clock':h=`<div class="in" style="justify-content:center"><div class="big hl" data-k="time"></div><div class="sub" data-k="date" style="margin-top:6px"></div></div>`;break;
    case 'weather':h=`<div class="in">${head}<div class="row"><span style="font-size:2.6em" data-k="wxe">⛅</span><div><div class="big hl" style="font-size:2.4em" data-k="wxt">--°</div></div><div class="sp"></div><div style="text-align:right" class="sub" data-k="wxd">正在获取天气…</div></div>
      <div class="wx-views" data-k="wxviews"><button data-a="wx-source" hidden>Open-Meteo ↗</button><button data-a="wx-week">一周</button><button data-a="wx-hourly">逐时</button><button data-a="wx-details">详情</button></div><div class="wx-days" data-a="wx-detail-toggle" data-k="wxdays"></div></div>`;break;
    case 'sys':h=`<div class="in">${head}${[['cpu','CPU'],['mem','内存'],['disk','磁盘'],['net','网络']].filter(([k])=>S.sysItems[k]).map(([k,n])=>`<div class="sysrow" ${k==='net'?'data-a="net"':''}><span>${n}</span><div class="bar"><i data-k="${k}b"></i></div><span data-k="${k}" style="text-align:right"></span></div>`).join('')}</div>`;break;
    case 'music':h=`<div class="in" style="justify-content:center"><div class="row" style="gap:16px"><div class="vinyl" data-k="vinyl"><div class="disc"><div class="lbl" data-k="vlbl"></div></div><div class="arm"></div></div>
      <div style="flex:1;min-width:0"><div data-k="title" class="hl" style="font-weight:600;font-size:1.1em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis"></div><div class="sub" data-k="artist" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis"></div>
      <div class="row" style="margin:8px 0 6px"><div class="bar" data-seek style="flex:1;height:4px"><i data-k="prog"></i></div><span class="sub" data-k="ptime" style="font-size:.75em"></span></div>
      <div class="row"><div class="ctl"><i class="i" data-a="prev">${IC.prev}</i><i class="i" data-a="play"></i><i class="i" data-a="next">${IC.next}</i></div><div class="sp"></div><div class="bars" data-k="bars">${'<i></i>'.repeat(10)}</div></div></div></div></div>`;break;
    case 'fps':h=`<div class="in">${head}<div class="row" style="align-items:flex-end;gap:10px"><div class="fps-n hl" data-k="fps">--</div><div class="sub" style="line-height:1.5"><b data-k="fpsunit">Hz</b><br><span data-k="fpsms">-- ms</span></div><div class="sp"></div><div class="sub" style="text-align:right;font-size:.78em;line-height:1.5">最低 <b data-k="fpsmin">--</b><br>平均 <b data-k="fpsavg">--</b></div></div>
      <svg class="spark" viewBox="0 0 100 30" preserveAspectRatio="none"><polygon data-k="fpsa" points=""/><polyline data-k="fpsl" points=""/></svg></div>`;break;
    case 'lyrics':h=`<div class="in ${S.ly.align==='center'?'ly-center':''}" style="font-size:${S.ly.fs/14}em">${S.ly.mode==='full'?head:''}<div class="lyw"><div class="lyl" data-k="lyl"></div></div></div>`;break;
    case 'todo':h=`<div class="in"><div class="ttl"><i class="i">${t.ic}</i>${t.n}<span class="widget-tools"><button data-a="clearDone">清理已完成</button></span></div><div class="todo-in"><input placeholder="添加待办，回车保存" data-k="tin"></div><ul class="todo-list" data-k="tl"></ul></div>`;break;
    case 'launch':case 'sysentry':h=dockHTML(w);break;
    case 'calendar':h=calHTML(w);break;
    case 'folder':h=folderPreview(w);e.tabIndex=0;e.setAttribute('role','button');e.setAttribute('aria-label','展开'+(w.title||'文件夹'));break;
    case 'organizer':h=organizerHTML(w,head);break;
    case 'photo':h=w.s.img?'':w.link?`<div class="ph-link">${w.link.icon?`<img src="${esc(w.link.icon)}" alt="">`:`<i class="i">${IC.file}</i>`}<span>${esc(w.link.n)}</span></div>`:`<div class="ph-empty"><span data-a="photoUp"><i class="i">${t.ic}</i>点击上传图片</span><small>也可以把程序或文件拖进来，绑定后双击打开</small></div>`;break;
  }
  e.innerHTML=h+'<div class="rs"></div>';
  if(w.type==='todo')renderTodos(e);
  if(w.type==='lyrics')fillLyrics(e);
}
function renderTodos(e){
  const ul=e.querySelector('[data-k=tl]');
  e.querySelector('[data-a=clearDone]').hidden=!S.todos.some(t=>t.d);
  ul.innerHTML=S.todos.map((t,i)=>`<li class="${t.d?'done':''}" data-id="${esc(t.id)}" data-i="${i}"><span class="ck" data-a="ck">${t.d?`<i class="i">${IC.check}</i>`:''}</span><span data-a="todoText">${esc(t.t)}</span><i class="i x" data-a="del">${IC.x}</i></li>`).join('')||'<li class="empty">暂无待办</li>';
}
function lyricPlaceholder(){if(!LIVE.media)return '未检测到正在播放的音乐';if(LIVE.lyr.searching)return '正在匹配歌词…';return `${LIVE.media.title}${LIVE.media.artist?' - '+LIVE.media.artist:''}（暂无歌词）`}
function fillLyrics(e){const l=e.querySelector('[data-k=lyl]');if(!l)return;
  l.innerHTML=LIVE.lines.length?LIVE.lines.map((o,i)=>`<p data-line="${i}"><span class="ly-main">${esc(o.x)}</span>${S.ly.trans&&o.tr?'<small class="ly-tr">'+esc(o.tr)+'</small>':''}</p>`).join(''):`<p class="cur ph">${esc(lyricPlaceholder())}</p>`;curLine=-2}
