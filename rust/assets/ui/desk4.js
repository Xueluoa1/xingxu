/* =================== 桌面插件：右键菜单、图片填充、裁剪 =================== */
const CTX=$('#ctx');
L.addEventListener('contextmenu',ev=>{
  ev.preventDefault();const e=ev.target.closest('.wg');if(!e)return;
  const w=findW(e.dataset.id);selectW(w.id);const p=effPreset(w);
  const tl=ev.target.closest('.tile[draggable]');CTX.dataset.ti=tl?tl.dataset.i:'';
  const boxItem=ev.target.closest('[data-a=boxItem]');
  const entry=boxItem?w.items[Number(boxItem.dataset.i)]:null;
  CTX.dataset.boxPath=entry?.p||w.items?.[Number(tl?.dataset.i)]?.p||'';
  const fileMenu=CTX.dataset.boxPath?'<div data-c="reveal">打开文件所在位置</div><div data-c="alias">修改显示名称…</div>':'';
  const dock=w.type==='launch'||w.type==='sysentry',lab=t=>`<div class="lab">${t}</div>`;
  const folderActions=w.type==='folder'?`<div data-c="folderOpen"><i class="i">${WTYPES.folder.ic}</i>展开文件夹</div><div data-c="rename"><i class="i">${IC.edit}</i>重命名…</div>${!w.s.img?`<div data-c="imgUp"><i class="i">${IC.img}</i>设置封面…</div>`:''}<hr>`:'';
  const fpsMenu=w.type==='fps'?`${lab('采集内容')}<div class="pre">${Object.entries({game:'智能游戏',foreground:'前台程序',display:'刷新率'}).map(([k,n])=>`<span data-c="fpsMode" data-v="${k}" class="${k===(w.fpsMode||'game')?'on':''}">${n}</span>`).join('')}</div><div data-c="fpsPage">查看帧率曲线与对局记录…</div><div data-c="edit">编辑样式与采集授权…</div><hr>`:'';
  CTX.innerHTML=`${fpsMenu}${folderActions}${fileMenu}${entry?`<div data-c="boxRemove"><i class="i">${IC.del}</i>从收纳盒移除「${esc(entry.n)}」</div><hr>`:''}${tl?`<div data-c="tdel"><i class="i">${IC.del}</i>从快捷启动移除「${esc(w.items[+tl.dataset.i].n)}」</div><hr>`:''}${lab(WTYPES[w.type].n+' · 预设样式')}
    <div class="pre">${Object.entries(PRESETS).map(([k,n])=>`<span data-c="pre" data-v="${k}" class="${p===k?'on':''}">${n}</span>`).join('')}</div><hr>
    ${lab((w.type==='folder'?'文件夹封面':'图片填充')+(w.s.img?'':' · 选择方式后上传图片'))}
    <div class="pre"><span data-c="fit" data-v="stretch" class="${w.s.img&&w.s.fit==='stretch'?'on':''}">拉伸填充</span><span data-c="fit" data-v="cover" class="${w.s.img&&w.s.fit!=='stretch'?'on':''}">裁切填充</span></div>
    ${w.s.img&&w.s.fit!=='stretch'&&w.s.iw?`<div data-c="crop"><i class="i">${IC.crop}</i>调整裁剪区域…</div>`:''}${w.s.img?`<div data-c="imgUp"><i class="i">${IC.img}</i>${w.type==='folder'?'更换封面':'更换图片'}…</div><div data-c="imgDel"><i class="i">${IC.del}</i>${w.type==='folder'?'移除封面':'移除图片'}</div>`:''}<hr>
    ${w.type==='photo'?`${lab('绑定路径'+(w.link?' · '+esc(w.link.n):' · 双击相框打开'))}<div data-c="lnkPick"><i class="i">${IC.file}</i>${w.link?'更换绑定…':'选择程序或文件…'}</div>${w.link?`<div data-c="lnkDel"><i class="i">${IC.del}</i>解除绑定</div>`:''}<hr>`:''}
    ${dock?`${lab('排列方向')}<div class="pre"><span data-c="dir" data-v="h" class="${w.s.dir!=='v'?'on':''}">横向排列</span><span data-c="dir" data-v="v" class="${w.s.dir==='v'?'on':''}">纵向排列</span></div><hr>`:''}
    ${lab('尺寸与圆角（像素）')}
    <div class="sz">宽<input type="number" data-sz="w" min="80" max="${Math.ceil(desktopArea().width)}" step="10" value="${Math.round(w.w)}">高<input type="number" data-sz="h" min="70" max="${Math.ceil(desktopArea().height)}" step="10" value="${Math.round(w.h)}"></div>
    <div class="sz">圆角<input type="number" data-sz="r" min="0" max="40" step="1" value="${w.s.r??PRESET_R[p]}"></div><hr>
    <div data-c="edit"><i class="i">${IC.edit}</i>在控制中心编辑样式…</div>
    <div data-c="top"><i class="i">${IC.pin}</i>${w.top?'取消置顶（回到桌面层）':'置顶显示'}</div>
    <div data-c="lock"><i class="i">${IC.lock}</i>${w.lock?'解锁位置':'锁定位置'}</div>
    <div data-c="hide"><i class="i">${IC.eyeOff}</i>隐藏</div>
    <div data-c="del" class="dan"><i class="i">${IC.del}</i>移除插件</div>`;
  CTX.dataset.id=w.id;CTX.style.display='block';menuOpen=true;
  menuPosition(CTX,ev.clientX,ev.clientY,innerWidth,innerHeight);reportHit();
});
function setSize(w,k,v){if(!w||v==null||isNaN(v))return;
  if(k==='r'){w.s.r=clamp(Math.round(v),0,40);styleWidget(w);save();return}
  if(!v)return;w[k]=clamp(Math.round(v),k==='w'?80:70,k==='w'?desktopArea().width:desktopArea().height);
  refreshDesktopLayout();if(w.type==='lyrics')onLine(true);save()}
CTX.addEventListener('change',ev=>{const k=ev.target.dataset.sz;if(!k)return;const w=findW(CTX.dataset.id);setSize(w,k,+ev.target.value);ev.target.value=k==='r'?w.s.r:Math.round(w[k])});
CTX.addEventListener('keydown',ev=>{if(ev.key==='Enter'&&ev.target.dataset.sz){ev.target.dispatchEvent(new Event('change',{bubbles:true}));hideCtx()}});
function hideCtx(){if(CTX.style.display!=='block')return;CTX.style.display='none';menuOpen=false;reportHit()}
addEventListener('pointerdown',ev=>{if(!ev.target.closest('#ctx'))hideCtx()});
addEventListener('blur',()=>hideCtx());
addEventListener('keydown',ev=>{if(ev.key==='Escape')hideCtx()});
CTX.addEventListener('click',async ev=>{
  let notify;
  const a=ev.target.closest('[data-c]');if(!a)return;const c=a.dataset.c,w=findW(CTX.dataset.id);
  hideCtx();if(!w)return;
  if(c==='fpsMode'){w.fpsMode=a.dataset.v;save();remount(w);return}
  if(c==='fpsPage'){X.send('main','cc','fps');return}
  if(c==='folderOpen'||c==='rename'){requestFolder(w,L.querySelector(`.wg[data-id="${CSS.escape(w.id)}"]`),c==='rename');return}
  if(c==='pre'){w.s.preset=a.dataset.v;styleWidget(w);notify=()=>toast(IC.style,`已将「${WTYPES[w.type].n}」切换为「${PRESETS[a.dataset.v]}」样式`)}
  if(c==='edit'){X.send('main','cc','widgets:'+w.id);return}
  if(c==='dir'){setDir(w,a.dataset.v);return}
  if(c==='reveal'){fileAction(CTX.dataset.boxPath,true);return;}
  if(c==='alias'){editAlias(w,CTX.dataset.boxPath);return;}
  if(c==='boxRemove'||c==='tdel'){removeWithUndo('item',{id:w.id,path:CTX.dataset.boxPath},'已移除快捷项目');return;}
  if(c==='fit'){if(w.s.img){w.s.fit=a.dataset.v;styleWidget(w);if(a.dataset.v==='cover'&&w.s.iw)cropFor(w)}else{pickImage(w,a.dataset.v);return}}
  if(c==='crop'){cropFor(w);return}
  if(c==='lnkPick'){linkTarget=w.id;$('#linkFile').click();return}
  if(c==='lnkDel'){w.link=null;remount(w);notify=()=>toast(IC.del,'已解除绑定，相框只展示图片')}
  if(c==='imgUp'){pickImage(w,w.s.fit||'cover');return}
  if(c==='imgDel'){w.s.img=null;if(w.type==='folder')remount(w);else styleWidget(w);notify=()=>toast(IC.img,'已移除图片')}
  if(c==='top'){w.top=!w.top;if(!await save())return;renderWidgets();toast(IC.pin,w.top?'已置顶显示':'已回到桌面层');return}
  if(c==='lock'){w.lock=!w.lock;styleWidget(w)}
  if(c==='hide'){w.vis=false;renderWidgets();notify=()=>toast(IC.eyeOff,`已隐藏「${WTYPES[w.type].n}」，可在控制中心重新显示`)}
  if(c==='del'){removeWithUndo('widget',{id:w.id},'已移除桌面插件');return;}
  if(await save())notify?.();
});

/* 图片填充：缩放到 1600px 内保存到用户目录 */
let imgTarget=null,imgFit='cover';
function pickImage(w,fit){imgTarget=w.id;imgFit=fit;$('#imgFile').click()}
$('#imgFile').onchange=e=>{const f=e.target.files[0];e.target.value='';if(!f)return;
  loadWidgetImage(imgTarget,imgFit,URL.createObjectURL(f),/png|gif|webp/i.test(f.type))};
function loadWidgetImage(id,fit,src,keepAlpha){
  const release=()=>{if(src.startsWith('blob:'))URL.revokeObjectURL(src)};
  const session=folderSession,initial=findW(id);if(!initial){release();return}
  const ph=initial.type==='photo',png=(ph||initial.type==='folder')&&keepAlpha;
  const img=new Image();img.onload=async()=>{
    const k=Math.min(1,(ph?2560:1600)/Math.max(img.width,img.height)),c=document.createElement('canvas');c.width=Math.round(img.width*k);c.height=Math.round(img.height*k);
    c.getContext('2d').drawImage(img,0,0,c.width,c.height);release();
    const url=await X.saveImage(png?c.toDataURL('image/png'):c.toDataURL('image/jpeg',.92));if(!url){toast(IC.warn,'图片保存失败');return}
    const w=findW(id);if(!w)return;
    Object.assign(w.s,{img:url,iw:c.width,ih:c.height,crop:{cx:.5,cy:.5,z:1},fit});if(ph)w.s.imgDim=0;else if(w.s.imgDim==null)w.s.imgDim=w.type==='folder'?32:25;
    remount(w);syncFolder();if(!await save())return;if(fit==='cover'&&w.vis&&S.on.widgets&&!LIVE.paused&&(!session||session===folderSession))cropFor(w);
    toast(IC.img,`已为「${WTYPES[w.type].n}」填充图片（${fit==='stretch'?'拉伸填充':'裁切填充'}）`)};
  img.onerror=()=>{release();toast(IC.warn,'无法读取该图片')};img.src=src}

/* 裁剪区域编辑器 */
let cropW=null,cropK=1;
function openCrop(w){
  if(!w.s.img||!w.s.iw)return;
  cropW={...w,s:{...w.s,fit:'cover',crop:{...(w.s.crop||{cx:.5,cy:.5,z:1})}}};
  const st=$('#cstage'),img=$('#cimg');cropK=Math.min(660/w.s.iw,420/w.s.ih);
  st.style.width=w.s.iw*cropK+'px';st.style.height=w.s.ih*cropK+'px';img.src=w.s.img;
  $('#crop').classList.remove('hide');cropOpen=true;reportHit();drawCrop()}
function closeCrop(){$('#crop').classList.add('hide');$('#cimg').removeAttribute('src');cropOpen=false;cropW=null;if(folderOpen)folderStage.firstElementChild.focus();reportHit(true)}
function cropRegion(){const w=cropW,s=w.s,sc=Math.max(w.w/s.iw,w.h/s.ih)*s.crop.z;
  const rw=Math.min(s.iw,w.w/sc),rh=Math.min(s.ih,w.h/sc);
  s.crop.cx=clamp(s.crop.cx,rw/2/s.iw,1-rw/2/s.iw);s.crop.cy=clamp(s.crop.cy,rh/2/s.ih,1-rh/2/s.ih);
  return{rw,rh}}
function drawCrop(){const s=cropW.s,{rw,rh}=cropRegion(),r=$('#crect');
  Object.assign(r.style,{left:(s.crop.cx*s.iw-rw/2)*cropK+'px',top:(s.crop.cy*s.ih-rh/2)*cropK+'px',width:rw*cropK+'px',height:rh*cropK+'px'});
  $('#cz').value=Math.round(s.crop.z*100);$('#czv').textContent=Math.round(s.crop.z*100)+'%';
  const im=L.querySelector(`.wg[data-id="${cropW.id}"]>.wimg`);if(im)placeImg(cropW,im);
  const panel=folderStage.firstElementChild, cover=panel?.querySelector('.wimg');
  if(cover&&folderSession?.id===cropW.id)placeImg(cropW,cover,panel.offsetWidth,panel.offsetHeight)}
(function(){let d=null;
  $('#crect').addEventListener('pointerdown',e=>{d={x:e.clientX,y:e.clientY,cx:cropW.s.crop.cx,cy:cropW.s.crop.cy};try{e.target.setPointerCapture(e.pointerId)}catch(_){}});
  $('#crect').addEventListener('pointermove',e=>{if(!d||!cropW)return;const s=cropW.s;s.crop.cx=d.cx+(e.clientX-d.x)/cropK/s.iw;s.crop.cy=d.cy+(e.clientY-d.y)/cropK/s.ih;drawCrop()});
  $('#crect').addEventListener('lostpointercapture',()=>d=null);
  $('#cstage').addEventListener('wheel',e=>{e.preventDefault();const s=cropW.s;s.crop.z=clamp(s.crop.z*(e.deltaY<0?1.08:1/1.08),1,4);drawCrop()},{passive:false});
  $('#cz').addEventListener('input',e=>{cropW.s.crop.z=e.target.value/100;drawCrop()});
  $('#cReset').onclick=()=>{cropW.s.crop={cx:.5,cy:.5,z:1};drawCrop()};
  $('#cCancel').onclick=()=>{const w=findW(cropW.id);closeCrop();if(w)styleWidget(w);syncFolder()};
  $('#cOk').onclick=async()=>{const w=findW(cropW.id);if(w&&w.s.img===cropW.s.img){w.s.crop={...cropW.s.crop};w.s.fit='cover';styleWidget(w);if(await save())toast(IC.crop,'裁剪区域已更新')}closeCrop();syncFolder()};
})();

/* 来自主进程 / 控制中心 */
X.onState(s=>{
  const previous=S;S=s;
  const alias=$('#aliasBox');
  if(alias&&(!S.on.widgets||!findW(alias.dataset.widget)?.vis))closeAlias();
  syncFolder();
  if(cropOpen && cropW?.type==='folder'){
    const w=findW(cropW.id);
    if(!S.on.widgets || !w?.vis || w.s.img!==cropW.s.img)closeCrop();
  }
  if(drag?.w.type==='folder' && (!S.on.widgets || !findW(drag.w.id)?.vis)){drag=null;clearGuides()}
  if(!drag&&!cropOpen)renderWidgets(previous);
});
// 裁剪窗口统一由置顶层显示，避免被其他窗口遮挡
X.on('crop',id=>{const w=findW(id);if(w&&ROLE==='deskTop')openCrop(w)});
function cropFor(w){if(ROLE==='deskTop')openCrop(w);else X.send('deskTop','crop',w.id)}
X.on('pick',({id,fit})=>{const w=findW(id);if(w&&mine(w))pickImage(w,fit)});
// 日期变化时刷新日历
let today=new Date().getDate();setInterval(()=>{if(!LIVE.paused&&!document.hidden)ExtDesk.clock();const d=new Date().getDate();if(d!==today){today=d;qa('.wg[data-t=calendar]').forEach(e=>{const w=findW(e.dataset.id);if(w)remount(w)})}},60000);
window.onLive=onDesktopLive;
renderWidgets();

/* 相框绑定路径：选择程序或文件 */
let linkTarget=null;
$('#linkFile').onchange=async e=>{const f=e.target.files[0];e.target.value='';const w=findW(linkTarget);if(!f||!w)return;
  const p=X.pathOf(f);if(!p){toast(IC.warn,'无法读取该文件的路径');return}
  w.link=await linkOf(p);remount(w);if(!await save())return;toast(IC.add,`已绑定「${esc(w.link.n)}」，双击相框即可打开`)};

function menuPosition(menu,x,y,width,height){
  const coord=(p,size,full)=>clamp(p+size+8>full?p-size-3:p+2,4,Math.max(4,full-size-4));
  menu.style.left=coord(x,menu.offsetWidth,width)+'px';menu.style.top=coord(y,menu.offsetHeight,height)+'px';
}
function closeAlias(){
  const form=$('#aliasBox');if(!form)return;
  form.remove();finishWidgetEdit();reportHit(true);
}
document.addEventListener('pointerdown',e=>{if(!e.target.closest('#aliasBox'))closeAlias();},true);
window.addEventListener('blur',closeAlias);
function editAlias(w,path){
  const item=w.items?.find(i=>i.p===path);if(!item)return;
  closeAlias();
  const form=document.createElement('form');form.id='aliasBox';form.dataset.widget=w.id;form.innerHTML='<label>修改显示名称<input maxlength="100" required></label><button>保存</button><button type="button">取消</button>';
  document.body.append(form);const field=form.querySelector('input');field.value=item.n;field.focus();field.select();reportHit(true);
  const close=closeAlias;
  form.onsubmit=e=>{e.preventDefault();const current=findW(w.id),entry=current?.items?.find(i=>i.p===path);if(entry&&field.value.trim()){entry.n=field.value.trim();commitFolder(current);}close();};
  form.lastElementChild.onclick=close;form.onkeydown=e=>{if(!e.isComposing&&e.key==='Escape'){e.stopPropagation();close();}};
}
X.on('locate',id=>{const el=L.querySelector('.wg[data-id="'+CSS.escape(id)+'"]');if(el)el.animate([{outline:'3px solid transparent'},{outline:'3px solid var(--ac)'},{outline:'3px solid transparent'}],{duration:580,iterations:2});});
