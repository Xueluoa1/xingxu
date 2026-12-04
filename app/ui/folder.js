/* 文件夹的小框与两个桌面层共用状态；只有置顶层创建展开窗口。 */
const folderStage = $('#folderStage');
let folderSession = null;
const folderName = w => String(w.title ?? '').trim();
function folderIcon(item) {
  if (!item.icon) return `<i class="i">${IC.file}</i>`;
  const img = `<img src="${esc(item.icon)}" alt="" draggable="false">`;
  return item.icon48 ? `<picture><source media="(max-resolution:1dppx)" srcset="${esc(item.icon48)}">${img}</picture>` : img;
}
function folderPreview(w) {
  const items = w.items || [];
  const name = folderName(w);
  const label = name && w.showTitle !== false ? `<span class="folder-label">${esc(name)}</span>` : '';
  if (w.s.img) return `<div class="folder-face has-cover">${label}</div>`;
  const visible = items.slice(0,9), cols = Math.ceil(Math.sqrt(visible.length));
  const preview = visible.length
    ? `<div class="folder-mini" style="--cols:${cols};--rows:${Math.ceil(visible.length / cols)}">${visible.map(item => `<span>${folderIcon(item)}</span>`).join('')}</div>`
    : `<i class="i folder-glyph">${WTYPES.folder.ic}</i>`;
  const hint = name && !items.length ? '<small>点击展开或拖入文件</small>' : '';
  return `<div class="folder-face">${preview}${label}${hint}</div>`;
}
function showFolderSource(id) {
  hiddenFolder = id;
  for (const e of L.querySelectorAll('[data-t=folder]')) e.classList.toggle('folder-source-hidden', e.dataset.id === id);
  reportHit(true);
}
X.on('folderSource', showFolderSource);
function requestFolder(w, el, rename = false) {
  if (!el || !w.vis || !S.on.widgets || LIVE.paused) return;
  const {left,top,width,height} = el.getBoundingClientRect();
  const data = {id:w.id, fromRect:{left,top,width,height}, rename};
  if (ROLE === 'deskTop') expandFolder(data);
  else X.send('deskTop','folderExpand',data);
}
X.on('folderExpand', expandFolder);
function folderArea() {
  const {x,y,width,height} = ENV.wa;
  return [ENV.deskDisp,x,y,width,height].join(',');
}
function expandFolder({id,fromRect,rename}) {
  const w = findW(id);
  if (ROLE !== 'deskTop' || !w?.vis || w.type !== 'folder' || !S.on.widgets || LIVE.paused || cropOpen || folderOpen) return;
  hideCtx();
  folderOpen = true;
  folderSession = {id, token:crypto.randomUUID(), fromRect, area:folderArea(), closing:false};
  reportHit(true);
  folderStage.innerHTML = `<section role="dialog" aria-modal="true" aria-label="文件夹" tabindex="-1" class="wg folder-panel">
    <header><input class="folder-title" maxlength="80" placeholder="文件夹" aria-label="文件夹名称" title="点击重命名">
    <div class="folder-tools"><button data-f="cover" title="设置或更换封面" aria-label="设置或更换封面"><i class="i">${IC.img}</i></button>
    <button data-f="crop" title="调整裁剪" aria-label="调整裁剪"><i class="i">${IC.crop}</i></button>
    <button data-f="close" title="收起（Esc）" aria-label="收起文件夹"><i class="i">${IC.x}</i></button></div></header>
    <div class="folder-grid"></div><footer><button data-f="add"><i class="i">${IC.add}</i> 添加文件…</button></footer>
    <div class="folder-item-menu" hidden><button data-f="openItem">打开</button><button data-f="reveal">打开文件所在位置</button><button data-f="alias">修改显示名称…</button><button data-f="removeItem">从文件夹移除</button></div></section>`;
  folderStage.hidden = false;
  folderStage.classList.remove('closing');
  const panel = folderStage.firstElementChild;
  const width = panel.offsetWidth, height = panel.offsetHeight;
  const left = Math.round((folderStage.clientWidth - width) / 2);
  const top = Math.round((folderStage.clientHeight - height) / 2);
  folderSession.toRect = {left,top,width,height};
  panel.style.left = left+'px';
  panel.style.top = top+'px';
  syncFolder();
  showFolderSource(id);
  X.send('desks','folderSource',id);
  X.send('main','focusFolder',id);
  panel.focus({preventScroll:true});
  if (rename) { const title = panel.querySelector('input'); title.focus(); title.select(); }
  animateFolder(false);
}
function animateFolder(closing) {
  const session = folderSession, panel = folderStage.firstElementChild;
  if (closing && session.motion?.playState === 'running') {
    for (const animation of session.animations) animation.reverse();
  } else {
    for (const animation of session.animations || []) animation.cancel();
    const from = session.fromRect, to = session.toRect;
    const frame = r => ({left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'});
    const timing = {
      duration:matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 260,
      easing:'cubic-bezier(.22,1,.36,1)', fill:'both'
    };
    const animate = (element,start,end) => element.animate(closing ? [end,start] : [start,end],timing);
    // 仅改变外框的真实边界。内容按最终图标尺寸排版，收起框大于面板时也不拉伸图标。
    session.motion = animate(panel,frame(from),frame(to));
    session.animations = [session.motion];
    for (const el of panel.querySelectorAll('header,footer,.folder-grid')) {
      session.animations.push(animate(el,{opacity:0},{opacity:1}));
    }
    const w = findW(session.id), cover = panel.querySelector('.wimg');
    if (cover && w?.s.iw && w.s.fit !== 'stretch') {
      const b = cropBox(w,from.width,from.height);
      const start = {backgroundSize:`${b.bw}px ${b.bh}px`,backgroundPosition:`${b.x}px ${b.y}px`};
      session.animations.push(animate(cover,start,{backgroundSize:cover.style.backgroundSize,backgroundPosition:cover.style.backgroundPosition}));
    }
    if (!closing) session.motion.finished.then(() => {
      if (folderSession === session && !session.closing) for (const a of session.animations) a.cancel();
    }, () => {});
  }
  if (closing) session.motion.finished.then(() => {
    if (folderSession === session) finishFolder();
  }, () => {});
}
function finishFolder() {
  if (!folderSession) return;
  if (cropOpen && cropW?.id === folderSession.id) closeCrop();
  for (const a of folderSession.animations || []) a.cancel();
  folderSession = null;
  folderOpen = false;
  folderStage.hidden = true;
  folderStage.replaceChildren();
  showFolderSource(null);
  X.send('desks','folderSource',null);
}
function closeFolder(immediate = false) {
  if (!folderSession) return;
  const title=folderStage.querySelector('.folder-title');if(title&&folderSession.dirtyTitle)saveFolderTitle(title);
  if (immediate) { finishFolder(); return; }
  if (folderSession.closing) return;
  folderSession.closing = true;
  folderStage.classList.add('closing');
  animateFolder(true);
}
X.on('dismissFolder', token => {
  if (folderSession?.token === token) closeFolder();
});
function syncFolderEnvironment() {
  if (folderOpen && (LIVE.paused || folderSession.area !== folderArea())) closeFolder(true);
  else if (folderOpen && !cropOpen) syncFolder();
}
addEventListener('resize', () => closeFolder(true));
function syncFolder() {
  if (!folderSession) return;
  const w = findW(folderSession.id);
  if (!S.on.widgets || !w?.vis || w.type !== 'folder' || LIVE.paused) { closeFolder(true); return; }
  const panel = folderStage.firstElementChild;
  panel.className = 'wg folder-panel p-' + effPreset(w);
  applyWidgetSurface(w,panel);
  const {width,height,left,top} = folderSession.toRect;
  placeFrost(w,panel,{x:left,y:top,width,height});
  let cover = panel.querySelector('.wimg');
  panel.classList.toggle('covered',!!w.s.img);
  if (w.s.img) {
    if (!cover) { cover=document.createElement('div'); cover.className='wimg'; panel.prepend(cover); }
    cover.style.backgroundImage = `url("${w.s.img}")`;
    cover.style.setProperty('--dim',(w.s.imgDim ?? 32)/100);
    placeImg(w,cover,width,height);
  } else cover?.remove();
  const title = panel.querySelector('input');
  if (document.activeElement !== title) title.value = folderName(w);
  panel.querySelector('[data-f=crop]').hidden = !w.s.img || !w.s.iw;
  const tiles = (w.items || []).map(item => `<button class="folder-item" draggable="true" data-path="${esc(item.p)}" title="${esc(item.p)}">${folderIcon(item)}<span>${esc(item.n)}</span></button>`).join('');
  if (folderSession.tiles !== tiles) {
    panel.querySelector('.folder-grid').innerHTML = tiles || '<div class="folder-empty">将文件、文件夹或快捷方式拖到这里</div>';
    folderSession.tiles = tiles;
    hideFolderMenu();
  }
}
function hideFolderMenu() {
  const menu = folderStage.querySelector('.folder-item-menu');
  if (menu) menu.hidden = true;
}
function commitFolder(w) { save(); remount(w); syncFolder(); }
async function openFolderItem(w,path) {
  if (!(w.items || []).some(item => item.p === path)) return;
  const session=folderSession;
  if(await fileAction(path)&&w.autoClose!==false&&folderSession===session)closeFolder();
}
folderStage.addEventListener('pointerdown',ev => {
  if (ev.target === folderStage && ev.button === 0) {
    ev.preventDefault();
    closeFolder();
  }
});
async function chooseFolderContent(w, kind) {
  const session = folderSession;
  try {
    const paths = await X.pickFolderContent(session.token, kind);
    if (!paths.length || folderSession !== session || session.closing) return;
    if (kind === 'files') await addBoxPaths(w.id, paths);
    else loadWidgetImage(w.id, w.s.fit || 'cover', paths[0], /\.(png|gif|webp)$/i.test(paths[0]));
  } catch {
    toast(IC.warn, '无法读取所选文件');
  }
}
folderStage.addEventListener('click',ev => {
  const w = folderSession && findW(folderSession.id);
  if (!w || folderSession.closing) return;
  const button = ev.target.closest('button');
  const itemPath = folderSession.menuPath;
  hideFolderMenu();
  if (!button) return;
  switch (button.dataset.f) {
    case 'close': closeFolder(); break;
    case 'cover': chooseFolderContent(w,'cover'); break;
    case 'crop': openCrop(w); break;
    case 'add': chooseFolderContent(w,'files'); break;
    case 'openItem': openFolderItem(w,itemPath); break;
    case 'removeItem':removeWithUndo('item',{id:w.id,path:itemPath},'已从文件夹移除');break;
    case 'reveal':fileAction(itemPath,true);break;
    case 'alias':editAlias(w,itemPath);break;
    default: if (button.dataset.path) openFolderItem(w,button.dataset.path);
  }
});
function saveFolderTitle(field){
  const w=folderSession&&findW(folderSession.id);if(!w)return;
  folderSession.dirtyTitle=false;const name=field.value.trim();if(name!==folderName(w)){w.title=name;save();remount(w);}
}
folderStage.addEventListener('input',e=>{if(folderSession&&e.target.matches('.folder-title'))folderSession.dirtyTitle=true;});
folderStage.addEventListener('change',e=>{if(e.target.matches('.folder-title'))saveFolderTitle(e.target);});
folderStage.addEventListener('contextmenu',ev => {
  ev.preventDefault();
  const item=ev.target.closest('.folder-item');
  if(!item){hideFolderMenu();return;}
  folderSession.menuPath=item.dataset.path;
  const panel=folderStage.firstElementChild, menu=panel.querySelector('.folder-item-menu');
  const rect=panel.getBoundingClientRect();
  menu.hidden=false;
  menuPosition(menu,ev.clientX-rect.left,ev.clientY-rect.top,panel.clientWidth,panel.clientHeight);
  menu.firstElementChild.focus();
});
addEventListener('keydown',ev => {
  if (!folderOpen || ev.isComposing || $('#aliasBox')) return;
  if (ev.key==='Escape') {
    ev.preventDefault();
    if (cropOpen) { $('#cCancel').click(); return; }
    closeFolder();
  } else if (ev.key==='Enter' && ev.target.matches('.folder-title')) {
    ev.preventDefault(); folderStage.firstElementChild.focus();
  } else if (ev.key==='Tab' && !cropOpen) {
    const controls=[...folderStage.querySelectorAll('input,button')].filter(e=>e.getClientRects().length);
    if(ev.shiftKey && (ev.target===controls[0] || ev.target===folderStage.firstElementChild)){ev.preventDefault();controls.at(-1)?.focus();}
    else if(!ev.shiftKey && ev.target===controls.at(-1)){ev.preventDefault();controls[0]?.focus();}
  }
});
L.addEventListener('keydown',ev => {
  if((ev.key==='Enter'||ev.key===' ') && !ev.repeat && ev.target.matches('.wg[data-t=folder]')){
    ev.preventDefault(); requestFolder(findW(ev.target.dataset.id),ev.target);
  }
});
folderStage.addEventListener('dragstart',ev => {
  const item=ev.target.closest('.folder-item'); if(!item)return;
  folderSession.dragPath=item.dataset.path; ev.dataTransfer.effectAllowed='move';
  ev.dataTransfer.setData('text/plain',item.dataset.path); item.classList.add('dragging');
});
function clearFolderDrop() {
  for(const e of folderStage.querySelectorAll('.drop-before,.drop-after,.dragging,.over')) e.classList.remove('drop-before','drop-after','dragging','over');
  if(folderSession)folderSession.dragPath=null;
}
function afterFolderItem(item,x) {
  const rect=item.getBoundingClientRect();
  return x >= rect.left + rect.width/2;
}
folderStage.addEventListener('dragend',clearFolderDrop);
folderStage.addEventListener('dragover',ev => {
  ev.stopPropagation();
  const panel=ev.target.closest('.folder-panel');
  const internal=folderSession?.dragPath;
  if(!panel||folderSession.closing||(!internal&&![...ev.dataTransfer.types].includes('Files')))return;
  ev.preventDefault(); ev.dataTransfer.dropEffect=internal?'move':folderDropEffect(ev.dataTransfer);
  panel.classList.add('over');
  panel.querySelector('.drop-before,.drop-after')?.classList.remove('drop-before','drop-after');
  const item=ev.target.closest('.folder-item');
  if(internal && item && item.dataset.path!==internal) item.classList.add(afterFolderItem(item,ev.clientX)?'drop-after':'drop-before');
});
folderStage.addEventListener('dragleave',ev => {
  if(!ev.relatedTarget?.closest?.('.folder-panel'))folderStage.querySelector('.over')?.classList.remove('over');
});
folderStage.addEventListener('drop',ev => {
  ev.preventDefault();ev.stopPropagation();
  const w=folderSession&&findW(folderSession.id), from=folderSession?.dragPath;
  clearFolderDrop();
  if(!w||folderSession.closing||!ev.target.closest('.folder-panel'))return;
  if(!from){addBoxFiles(w.id,[...ev.dataTransfer.files]);return;}
  const target=ev.target.closest('.folder-item'), to=target?.dataset.path;
  const index=w.items.findIndex(i=>i.p===from);
  if(index<0 || from===to)return;
  const [item]=w.items.splice(index,1), before=w.items.findIndex(i=>i.p===to);
  const insertAt=before<0?w.items.length:before+Number(afterFolderItem(target,ev.clientX));
  w.items.splice(insertAt,0,item);commitFolder(w);
});
