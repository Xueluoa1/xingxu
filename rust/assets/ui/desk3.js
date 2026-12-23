/* =================== 桌面插件：交互 =================== */
const findW=id=>S.widgets.find(x=>x.id===id);
function selectW(id){selW=id;qa('.wg').forEach(e=>e.classList.toggle('sel',e.dataset.id===id))}
// 拖动 / 缩放（吸附规则见下方 snapAxis；Alt 不吸附，Shift 锁定方向）
L.addEventListener('pointerdown',ev=>{
  if(DBG)console.log('pd',ev.button,ev.clientX,ev.clientY,ev.target.className);
  const e=ev.target.closest('.wg');if(!e||ev.button!==0)return;
  hideCtx();const w=findW(e.dataset.id);selectW(w.id);
  const locked=w.lock||S.settings.lockAll;
  if(ev.target.closest('input,button,[data-a],[data-seek]'))return;
  const lyric=ev.target.closest('[data-line]');
  const pos=visiblePosition(w);
  drag={lyric:!!lyric,pointerId:ev.pointerId,locked,w:{...w,...pos},e,rs:ev.target.classList.contains('rs'),sx:ev.clientX,sy:ev.clientY,ox:pos.x,oy:pos.y,ow:w.w,oh:w.h,moved:false};
  e.classList.add('drag');if(!lyric)try{e.setPointerCapture(ev.pointerId)}catch(_){}reportHit();
});
// 吸附规则：屏幕四边与中线；附近插件的同侧边缘 / 中线（对齐）与 12px 间距（并排）。
// 多个候选时取最近的一个；只和横向或纵向上挨着的插件吸附。按住 Alt 不吸附；按住 Shift 只沿横向或纵向移动
const SN=8,GAP=12,NEAR=160;
let guideEl=null;
function showGuides(gs){
  if(!guideEl){guideEl=document.createElement('div');guideEl.className='guides';L.appendChild(guideEl)}
  guideEl.innerHTML=gs.map(g=>g.v?`<i class="gv${g.lk?' lk':''}" style="left:${g.p}px;top:${g.a}px;height:${Math.max(0,g.b-g.a)}px"></i>`:`<i class="gh${g.lk?' lk':''}" style="top:${g.p}px;left:${g.a}px;width:${Math.max(0,g.b-g.a)}px"></i>`).join('')}
function clearGuides(){if(guideEl)guideEl.innerHTML=''}
// 两段区间 [a1,a2] 与 [b1,b2] 的距离，重叠为 0
const gapOf=(a1,a2,b1,b2)=>Math.max(0,b1-a2,a1-b2);
// 一个轴上的候选线：k 为本插件要对上的边（s 起始边 / e 结束边 / c 中线），p 为位置，g 为辅助线位置
function snapLines(w,x,y,horiz){
  const {width:VW,height:VH}=desktopArea(),out=[];
  const pos=horiz?x:y,len=horiz?w.w:w.h,o1=horiz?y:x,o2=o1+(horiz?w.h:w.w),full=horiz?VH:VW;
  out.push({k:'s',p:0,a:0,b:full},{k:'e',p:horiz?VW:VH,a:0,b:full},{k:'c',p:(horiz?VW:VH)/2,a:0,b:full});
  S.widgets.forEach(o=>{if(o.id===w.id||!o.vis||mine(o)!==mine(w)||(o.type==='lyrics'&&!S.on.dlyric))return;
    const pos=visiblePosition(o);
    const op=horiz?pos.x:pos.y,ol=horiz?o.w:o.h,q1=horiz?pos.y:pos.x,q2=q1+(horiz?o.h:o.w);
    if(gapOf(o1,o2,q1,q2)>NEAR)return; // 另一方向离得太远，不参与
    const a=Math.min(o1,q1),b=Math.max(o2,q2);
    out.push({k:'s',p:op,a,b},{k:'e',p:op+ol,a,b},{k:'c',p:op+ol/2,a,b});
    // 并排：只在另一方向上有重叠时才算
    if(gapOf(o1,o2,q1,q2)===0){const ga=Math.max(o1,q1),gb=Math.min(o2,q2);
      out.push({k:'s',p:op+ol+GAP,g:op+ol+GAP/2,a:ga,b:gb},{k:'e',p:op-GAP,g:op-GAP/2,a:ga,b:gb})}
  });
  return out;
}
// 在一个轴上求最近的吸附；edges 为参与吸附的边。返回修正量与辅助线
function snapAxis(w,x,y,horiz,edges){
  const pos=horiz?x:y,len=horiz?w.w:w.h,at={s:pos,e:pos+len,c:pos+len/2};
  let best=null;
  for(const t of snapLines(w,x,y,horiz)){if(!edges.includes(t.k))continue;
    const d=t.p-at[t.k];if(Math.abs(d)<SN&&(!best||Math.abs(d)<Math.abs(best.d)))best={d,t}}
  if(!best)return{d:0,g:null};
  const t=best.t;return{d:best.d,g:{v:horiz,p:t.g!=null?t.g:t.p,a:t.a,b:t.b}};
}
addEventListener('pointermove',ev=>{
  if(!drag||ev.pointerId!==drag.pointerId)return;const{w,e}=drag;
  let dx=(ev.clientX-drag.sx)/desktopScale,dy=(ev.clientY-drag.sy)/desktopScale;
  const distance=w.type==='folder'?Math.hypot(dx,dy):Math.abs(dx)+Math.abs(dy);
  if(!drag.moved&&distance<3)return;
  if(!drag.moved&&drag.lyric)try{e.setPointerCapture(ev.pointerId);}catch{}
  drag.moved=true;
  if(drag.locked){
    if(!drag.warned){drag.warned=true;e.animate([{translate:'0'},{translate:'-3px'},{translate:'3px'},{translate:'0'}],180);
      if(Date.now()>(L._lockHint||0)){L._lockHint=Date.now()+1800;toast(IC.lock,S.settings.lockAll?'已锁定全部插件，可在控制中心解锁':'位置已锁定，右键插件可解锁');}}
    return;
  }
  const {width:VW,height:VH}=desktopArea(),snap=!ev.altKey,gs=[];
  if(drag.rs){
    w.w=clamp(drag.ow+dx,80,VW-w.x);w.h=clamp(drag.oh+dy,70,VH-w.y);
    if(snap){ // 缩放：右边、下边吸附
      const sx=snapAxis(w,w.x,w.y,true,['e']);if(sx.g&&w.w+sx.d>=80){w.w+=sx.d;gs.push(sx.g)}
      const sy=snapAxis(w,w.x,w.y,false,['e']);if(sy.g&&w.h+sy.d>=70){w.h+=sy.d;gs.push(sy.g)}}
  }else{
    // Shift：锁定到移动较多的方向
    let lock='';if(ev.shiftKey){if(Math.abs(dx)>=Math.abs(dy)){dy=0;lock='x'}else{dx=0;lock='y'}}
    let x=drag.ox+dx,y=drag.oy+dy;
    if(snap){
      if(lock!=='y'){const s=snapAxis(w,x,y,true,['s','e','c']);x+=s.d;if(s.g)gs.push(s.g)}
      if(lock!=='x'){const s=snapAxis(w,x,y,false,['s','e','c']);y+=s.d;if(s.g)gs.push(s.g)}
    }
    w.x=clamp(x,0,Math.max(0,VW-w.w));w.y=clamp(y,0,Math.max(0,VH-w.h));
    if(lock)gs.push(lock==='x'?{v:false,p:drag.oy+w.h/2,a:0,b:VW,lk:1}:{v:true,p:drag.ox+w.w/2,a:0,b:VH,lk:1});
  }
  showGuides(gs);
  Object.assign(e.style,{left:w.x+'px',top:w.y+'px',width:w.w+'px',height:w.h+'px'});
  const im=e.querySelector(':scope>.wimg');if(drag.rs&&im)placeImg(w,im);
  placeFrost(w,e,w);if(w.type==='lyrics')onLine(true);
});
addEventListener('pointerup',ev=>{
  if(!drag||ev.pointerId!==drag.pointerId)return;
  const tapped=!drag.moved&&Math.hypot(ev.clientX-drag.sx,ev.clientY-drag.sy)<3;
  const {w,e,rs,moved}=drag;
  drag=null;
  clearGuides();e.classList.remove('drag');
  const current=findW(w.id);
  if(moved && current && !current.lock && !S.settings.lockAll){
    const geometry=rs?{w:w.w,h:w.h}:{x:w.x,y:w.y};
    Object.assign(current,geometry);
    X.setWidgetGeometry({id:w.id,...geometry});
  }
  if(tapped&&!rs&&current?.type==='folder')requestFolder(current,e);
  if(moved)renderWidgets();else reportHit();
});
addEventListener('pointercancel',()=>{
  if(!drag)return;
  drag=null;clearGuides();renderWidgets();
});

// 收纳盒只保存文件路径。图标读取期间窗口可能收到新的插件状态。
let shelfDelivery=null;
X.on('shelfStart',({token,count})=>{shelfDelivery={token,count};});
X.on('shelfEnd',async ({token,dropped})=>{
  if(shelfDelivery?.token!==token)return;
  const delivery=shelfDelivery;shelfDelivery=null;
  if(!dropped)return;
  let accepted=[];
  try{accepted=await delivery.job||[];}catch{ /* 未完成保存的路径继续暂存。 */ }
  finally{X.shelfReceipt(token,delivery.widget??null,accepted);}
});
function receiveFiles(id,files,apply){
  const delivery=shelfDelivery;
  if(delivery){
    delivery.widget=id;
    X.shelfReceipt(delivery.token,id,null);
  }
  const paths=files.map(file=>X.pathOf(file)).filter(Boolean);
  const job=apply(paths);
  if(delivery)delivery.job=job;
  return job;
}
function addBoxFiles(id,files){return receiveFiles(id,files,paths=>addBoxPaths(id,paths))}
async function addBoxPaths(id,paths){
  paths=[...new Set(paths.filter(Boolean))];
  const initial=findW(id);
  if(!initial)return;
  const key=p=>initial.type==='folder'?p.replaceAll('/','\\').replace(/\\+$/,'').toLowerCase():p.toLowerCase();
  const known=new Set((initial.items||[]).map(item=>key(item.p)));
  const links=[];
  for(const path of paths){if(!known.has(key(path))){known.add(key(path));links.push(await linkOf(path))}}
  const box=findW(id);
  if(!box||!['organizer','folder'].includes(box.type))return;
  const name=WTYPES[box.type].n;
  box.items??=[];
  const seen=new Set(box.items.map(item=>key(item.p)));
  let added=0; const accepted=[];
  for(const link of links){
    if(!link||seen.has(key(link.p)))continue;
    seen.add(key(link.p));
    box.items.push(link);accepted.push(link.p);added++;
  }
  if(added){remount(box);save();if(box.type==='folder')syncFolder()}
  toast(added?IC.add:IC.warn,added?`已添加 ${added} 项到${name}`:paths.length?`这些项目已在${name}中`:'无法读取拖入项目的本地路径');
  return accepted;
}
function openBoxItem(button){
  const box=findW(button.closest('.wg').dataset.id);
  const item=box?.items?.[Number(button.dataset.i)];
  if(item)fileAction(item.p);
}
L.addEventListener('dblclick',ev=>{
  const line=ev.target.closest('[data-line]');
  if(line&&['double','full'].includes(S.ly.mode)){seekMedia(LIVE.lines[+line.dataset.line]?.t);return;}
  const item=ev.target.closest('[data-a=boxItem]');
  if(item)openBoxItem(item);
  const label=ev.target.closest('[data-a=todoText]');if(!label||label.querySelector('input'))return;
  const t=S.todos.find(item=>item.id===label.closest('li').dataset.id);if(!t)return;
  const field=document.createElement('input');field.value=t.t;field.maxLength=256;label.replaceChildren(field);field.focus();field.select();
  let done=false,composing=false;
  field.oncompositionstart=()=>{composing=true;};field.oncompositionend=()=>{composing=false;};
  const finish=keep=>{if(done)return;done=true;
    const current=S.todos.find(item=>item.id===t.id);
    if(keep&&field.value.trim()&&current?.t===t.t&&field.value.trim()!==t.t){current.t=field.value.trim();save();}
    qa('.wg[data-t=todo]').forEach(renderTodos);finishWidgetEdit();
  };
  field.onblur=()=>finish(!composing);field.onkeydown=e=>{if(e.isComposing||composing)return;if(e.key==='Enter'||e.key==='Escape'){e.stopPropagation();finish(e.key==='Enter');}};
});
L.addEventListener('keydown',ev=>{
  if(ev.key==='Enter'&&!ev.repeat&&ev.target.matches('[data-a=boxItem]')){
    ev.preventDefault();openBoxItem(ev.target);
  }
});

// 插件内操作
L.addEventListener('click',ev=>{
  const a=ev.target.closest('[data-a]');if(!a)return;const act=a.dataset.a;
  const owner=findW(a.closest('.wg').dataset.id);
  if(act.startsWith('cal')){const month=calendarMonths.get(owner.id)||0;calendarMonths.set(owner.id,act==='calNow'?0:month+(act==='calNext'?1:-1));remount(owner);return;}
  if(act==='clearDone'){removeWithUndo('completed',{},'已清理完成的待办');return;}
  if(act==='wx-source'){X.openUrl('https://open-meteo.com/');return;}
  if(['wx-week','wx-hourly','wx-details','wx-detail-toggle'].includes(act)){
    const opts=owner.s;
    if(opts.weatherView!=='details')opts.weatherPrevious=opts.weatherView==='hourly'?'hourly':'week';
    opts.weatherView=act==='wx-detail-toggle'?(opts.weatherView==='details'?opts.weatherPrevious||'week':'details'):act.slice(3);
    updateWeather();save();return;
  }
  if(act==='retryWeather'){X.weatherRefresh(cityOf(owner));return;}
  if(act==='net'){toast(WTYPES.sys.ic,esc(a.title));return;}
  if(act==='photoUp'){pickImage(findW(a.closest('.wg').dataset.id),'cover');return}
  if(act==='tile'){const w=findW(a.closest('.wg').dataset.id),it=dockItems(w)[+a.dataset.i],d=it.k?SC[it.k]:it;fileAction(d.p);return}
  if(act==='play'||act==='next'||act==='prev'){if(!LIVE.media){toast(IC.warn,'没有正在播放的音乐');return}X.media(act);return}
  if(act==='ck'||act==='del'){
    const i=S.todos.findIndex(t=>t.id===a.closest('li').dataset.id),todo=S.todos[i];if(!todo)return;
    if(act==='del'){removeWithUndo('todo',{i,t:todo.t,id:todo.id},'已删除待办');return;}
    todo.d=!todo.d;save();qa('.wg[data-t=todo]').forEach(renderTodos);
  }
});
L.addEventListener('dblclick',ev=>{const e=ev.target.closest('.wg[data-t=photo]');if(!e||ev.target.closest('[data-a]'))return;const w=findW(e.dataset.id);if(w?.link)fileAction(w.link.p)});
L.addEventListener('keydown',ev=>{
  if(ev.target.dataset.k==='tin'&&ev.key==='Enter'&&!ev.isComposing&&ev.target.value.trim()){S.todos.unshift({id:crypto.randomUUID(),t:ev.target.value.trim(),d:false});ev.target.value='';save();qa('.wg').forEach(e=>e.querySelector('[data-k=tl]')&&renderTodos(e))}
});

/* Dock 拖放：从桌面 / 资源管理器拖入文件或快捷方式；Dock 内排序；跨 Dock 移动；拖出移除 */
let boxOrder=null;
function clearBoxOrder(){boxOrder=null;dndInside=false;qa('.insert-before,.insert-after').forEach(el=>el.classList.remove('insert-before','insert-after'));reportHit();}
L.addEventListener('dragstart',ev=>{
  const tile=ev.target.closest('.box-item');if(!tile)return;const box=findW(tile.closest('.wg').dataset.id);
  boxOrder={id:box.id,path:box.items[+tile.dataset.i].p};dndInside=true;reportHit();
  ev.dataTransfer.setData('text/plain','box-item');ev.dataTransfer.effectAllowed='move';
});
L.addEventListener('dragover',ev=>{
  if(!boxOrder)return;
  const tile=ev.target.closest('.box-item');qa('.insert-before,.insert-after').forEach(e=>e.classList.remove('insert-before','insert-after'));
  if(!tile||tile.closest('.wg').dataset.id!==boxOrder.id)return;
  ev.preventDefault();ev.stopPropagation();const r=tile.getBoundingClientRect();
  tile.classList.add(ev.clientX<r.left+r.width/2?'insert-before':'insert-after');
});
L.addEventListener('drop',ev=>{
  if(!boxOrder)return;ev.preventDefault();ev.stopPropagation();
  const tile=ev.target.closest('.box-item'),box=findW(boxOrder.id);
  if(tile&&tile.closest('.wg').dataset.id===box?.id){
    const from=box.items.findIndex(i=>i.p===boxOrder.path),at=+tile.dataset.i+Number(tile.classList.contains('insert-after'));
    if(from>=0){const [item]=box.items.splice(from,1);box.items.splice(at-(from<at?1:0),0,item);save();remount(box);}
  }
  clearBoxOrder();
});
L.addEventListener('dragend',()=>{if(boxOrder)clearBoxOrder();});
let dndT=null;
let folderDragTarget=null;
const collapsedFolder='#layer .wg[data-t=folder]:not(.folder-source-hidden)';
function folderDropEffect(dt){
  if(dt.effectAllowed==='link'||dt.effectAllowed==='linkMove')return 'link';
  return dt.effectAllowed==='move'||dt.effectAllowed==='none'?'none':'copy';
}
function clearFolderDrag(){
  if(!folderDragTarget)return;
  folderDragTarget.classList.remove('over');
  folderDragTarget=null;
  dndInside=!!dndT;
  reportHit(true);
}
function overFolder(ev){
  const box=ev.target.closest?.(collapsedFolder);
  if(!box||dndT||![...ev.dataTransfer.types].includes('Files')){
    clearFolderDrag();
    return false;
  }
  ev.preventDefault();
  ev.dataTransfer.dropEffect=folderDropEffect(ev.dataTransfer);
  if(folderDragTarget!==box){
    qa('.wg.over,.dock.over').forEach(el=>el.classList.remove('over'));
    folderDragTarget=box;
    dndInside=true;
    reportHit(true);
  }
  box.classList.add('over');
  return true;
}
document.addEventListener('dragenter',overFolder);
window.addEventListener('pagehide',clearFolderDrag);
L.addEventListener('dragstart',ev=>{
  const t=ev.target.closest('.tile[draggable]');if(!t)return;
  const wid=t.closest('.wg').dataset.id;dndT={wid,i:+t.dataset.i,path:findW(wid).items[+t.dataset.i].p};document.body.classList.add('dock-drag');t.classList.add('dragging');dndInside=true;reportHit();
  ev.dataTransfer.setData('text/plain','tile');ev.dataTransfer.effectAllowed='move'});
L.addEventListener('dragend',()=>{document.body.classList.remove('dock-drag','dock-remove');dndT=null;dndInside=false;reportHit();qa('.dock.over').forEach(d=>d.classList.remove('over'));qa('.tile.dragging').forEach(t=>t.classList.remove('dragging'))});
document.addEventListener('dragover',ev=>{
  if(overFolder(ev))return;
  const dk=ev.target.closest&&ev.target.closest('[data-dock]'),files=[...ev.dataTransfer.types].includes('Files');
  document.body.classList.toggle('dock-remove',!!dndT&&!dk);
  const box=ev.target.closest?.('#layer .wg[data-t=organizer]');
  if(box&&files&&!dndT){
    qa('.wg.over,.dock.over').forEach(el=>{if(el!==box)el.classList.remove('over')});
    ev.preventDefault();ev.dataTransfer.dropEffect=folderDropEffect(ev.dataTransfer);box.classList.add('over');return;
  }
  const pw=!dk&&!dndT&&files&&ev.target.closest&&ev.target.closest('.wg[data-t=photo]');qa('.wg.over').forEach(x=>x!==pw&&x.classList.remove('over'));
  if(pw){
    const multiple=(shelfDelivery?.count||0)>1||Array.from(ev.dataTransfer.items||[]).filter(i=>i.kind==='file').length>1;
    ev.preventDefault();pw.classList.toggle('over',!multiple);ev.dataTransfer.dropEffect=multiple?'none':folderDropEffect(ev.dataTransfer);return;
  }
  qa('.dock.over').forEach(d=>d!==dk&&d.classList.remove('over'));
  if(dk&&(dndT||files)){ev.preventDefault();dk.classList.add('over');ev.dataTransfer.dropEffect=dndT?'move':folderDropEffect(ev.dataTransfer)}
  else if(dndT){ev.preventDefault();ev.dataTransfer.dropEffect='move'}});
document.addEventListener('dragleave',ev=>{
  if(!ev.relatedTarget || (folderDragTarget?.contains(ev.target)&&!folderDragTarget.contains(ev.relatedTarget)))clearFolderDrag();
  if(!ev.relatedTarget)qa('.dock.over,.wg.over').forEach(d=>d.classList.remove('over'));
});
function dockIndex(dk,ev){const v=dk.classList.contains('v');let i=0;dk.querySelectorAll('.tile').forEach(t=>{const r=t.getBoundingClientRect();if((v?ev.clientY:ev.clientX)>(v?r.top+r.height/2:r.left+r.width/2))i++});return i}
document.addEventListener('drop',async ev=>{
  ev.preventDefault();const dk=ev.target.closest&&ev.target.closest('[data-dock]');
  clearFolderDrag();
  qa('.dock.over,.wg.over').forEach(d=>d.classList.remove('over'));
  const box=ev.target.closest?.(collapsedFolder)||ev.target.closest?.('#layer .wg[data-t=organizer]');
  document.body.classList.remove('dock-drag','dock-remove');
  if(box&&!dndT){
    const files=dndT?[]:[...ev.dataTransfer.files];
    dndT=null;dndInside=false;reportHit(true);
    await addBoxFiles(box.dataset.id,files);
    return;
  }
  const pw=!dk&&!dndT&&ev.target.closest&&ev.target.closest('.wg[data-t=photo]');
  if(pw){
    const files=[...ev.dataTransfer.files],id=pw.dataset.id;
    await receiveFiles(id,files,async paths=>{
      if(files.length>1||(shelfDelivery?.count||0)>1){toast(IC.warn,'相框仅支持绑定单个项目');return [];}
      const link=await linkOf(paths[0]),w=findW(id);
      if(w?.type!=='photo'||!link){toast(IC.warn,'无法绑定该项目（如「此电脑」请用系统功能入口插件）');return [];}
      w.link=link;remount(w);if(!await save())return [];toast(IC.add,`已绑定「${esc(link.n)}」，双击相框即可打开`);return [link.p];
    });
    dndInside=false;reportHit();return}
  if(dk){const w=findW(dk.closest('.wg').dataset.id);w.items=w.items||[];let at=dockIndex(dk,ev);
    if(dndT){const src=findW(dndT.wid),[it]=src.items.splice(dndT.i,1);if(src===w&&dndT.i<at)at--;w.items.splice(at,0,it);if(src!==w)remount(src);dndT=null;remount(w);save()}
    else{
      const files=[...ev.dataTransfer.files];
      await receiveFiles(w.id,files,async paths=>{
        const known=new Set(w.items.map(i=>i.p?.toLowerCase())),links=[];
        for(const p of paths)if(!known.has(p.toLowerCase())){
          known.add(p.toLowerCase());
          const n=p.split(/[\\/]/).pop().replace(/\.(lnk|url)$/i,'')||p;
          links.push({n,p,...await itemIcon(p)});
        }
        const dock=findW(w.id);
        if(dock?.type!=='launch')return [];
        dock.items??=[];
        const present=new Set(dock.items.map(i=>i.p?.toLowerCase()));
        const fresh=links.filter(i=>!present.has(i.p.toLowerCase()));
        if(fresh.length){dock.items.splice(at,0,...fresh);remount(dock);save();}
        const skip=files.length-fresh.length;
        toast(IC.add,fresh.length?`已添加 ${fresh.length} 个快捷方式${skip?`，${skip} 个已存在或不是文件`:''}`:'这些项目已在 Dock 中，或不是文件（如「此电脑」请用系统功能入口插件）');
        return fresh.map(item=>item.p);
      });
    }}
  else if(dndT){removeWithUndo('item',{id:dndT.wid,path:dndT.path},'已从快捷启动移除');dndT=null}
  dndInside=false;reportHit()});
