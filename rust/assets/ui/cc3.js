/* ---- 控制中心事件 ---- */
function getP(path){return path.split('.').reduce((o,k)=>o[k],S)}
function setP(path,v){const ks=path.split('.'),l=ks.pop();ks.reduce((o,k)=>o[k]??(o[k]={}),S)[l]=v}
const curW=()=>S.widgets.find(x=>x.id===selW),curT=()=>S.tbw.find(x=>x.id===selT);
function setDir(w,v){w.s.dir=v;if((v==='v'&&w.w>w.h)||(v==='h'&&w.h>w.w)){const t=w.w;w.w=Math.max(80,w.h);w.h=Math.max(70,t)}}
function applyKey(k,v){
  if(k==='on.island'||k.startsWith('island.')){
    setP(k,v);return X.islandConfig(k==='on.island'?'enabled':k.slice(7),v);
  }
  if(k.startsWith('w.')){const w=curW(),f=k.slice(2);if(f==='quotaLayout')w.quotaLayout=Number(v);else if(f==='dir')setDir(w,v);else if(f==='top')w.top=v==='true';else if(['city','title','showTitle','autoClose','fpsMode','fpsDisp'].includes(f))w[f]=v;else w.s[f]=v}
  else if(k.startsWith('t.'))curT()[k.slice(2)]=v;
  else setP(k,v);
  return save();
}
const P=$('#page');
let previewTimer,pendingPreview,commitTimer;
function flushPreview(){
  clearTimeout(commitTimer);clearTimeout(previewTimer);previewTimer=null;
  const change=pendingPreview;pendingPreview=null;
  if(!change)return;
  if(change.id && (change.key.startsWith('w.')?selW:selT)!==change.id){
    const widget=change.key.startsWith('w.');
    const item=(widget?S.widgets:S.tbw).find(row=>row.id===change.id);
    if(item){(widget?item.s:item)[change.key.slice(2)]=change.value;return save()}
    return;
  }
  return applyKey(change.key,change.value);
}
function preview(key,value){
  CCPreview.refresh(key,value);
  if(pendingPreview&&pendingPreview.key!==key)flushPreview();
  pendingPreview={key,value,id:key.startsWith('w.')?selW:key.startsWith('t.')?selT:null};
  previewTimer??=setTimeout(()=>{
    previewTimer=null;
    if(pendingPreview)X.send('all','previewStyle',pendingPreview);
  },48);
  clearTimeout(commitTimer);
  commitTimer=setTimeout(flushPreview,500);
}
document.addEventListener('pointerdown',flushPreview,true);
for(const ev of ['pointerup','pointercancel','blur','pagehide'])window.addEventListener(ev,flushPreview,true);
document.addEventListener('visibilitychange',()=>{if(document.hidden)flushPreview()});
function cityName(t){return t.value.trim()||(t.dataset.txt==='settings.city'?'':S.settings.city||'');}
function paintCity(t,w){
  const el=t.closest('.set')?.querySelector('.city-status');if(!el)return;
  const name=cityName(t);if(w?.q!==name)w=LIVE.wx[name];
  el.textContent=!name?'请选择城市':w?.err?'⚠ '+w.err:w?.temp!=null?'✓ '+(w.city||name)+' · '+Math.round(w.temp)+'° '+(w.text||wx(w.code).t):'正在获取…';el.title=el.textContent;
}
function paintCities(){P.querySelectorAll('[data-city]').forEach(t=>paintCity(t));}
async function refreshCity(t){
  const name=cityName(t);if(!name)return;const el=t.closest('.set').querySelector('.city-status');el.textContent='正在获取…';
  const w=await X.weatherRefresh(name);if(t.isConnected&&name===cityName(t))paintCity(t,w);
}
function emptyPosition(w){
  const {width,height}=ENV.wa,right=Math.max(0,width-w.w),bottom=Math.max(0,height-w.h);
  const visible=S.widgets.filter(o=>o.vis),xs=new Set([Math.min(12,right),0,right]),ys=new Set([Math.min(12,bottom),0,bottom]);
  for(const o of visible){xs.add(clamp(o.x+o.w+12,0,right));xs.add(clamp(o.x-w.w-12,0,right));ys.add(clamp(o.y+o.h+12,0,bottom));ys.add(clamp(o.y-w.h-12,0,bottom));}
  let best=Infinity,pos={x:0,y:0};for(const y of ys)for(const x of xs){
    const area=visible.reduce((sum,o)=>sum+Math.max(0,Math.min(x+w.w,o.x+o.w)-Math.max(x,o.x))*Math.max(0,Math.min(y+w.h,o.y+o.h)-Math.max(y,o.y)),0);
    if(area<best){best=area;pos={x,y};if(!area)return pos;}
  }return pos;
}
P.addEventListener('input',ev=>{const t=ev.target;
  if(t.dataset.rg){const v=+t.value;P.querySelector(`[data-rv="${t.dataset.rg}"]`).textContent=v+(t.nextElementSibling.textContent.replace(/[-\d.]/g,''));preview(t.dataset.rg,v)}
  if(t.dataset.col)preview(t.dataset.col,t.value);
  if(t.dataset.city&&!ev.isComposing)citySug(t);
});
P.addEventListener('change',ev=>{flushPreview();const t=ev.target;
  if(t.dataset.wh){const w=curW(),v=+t.value;if(v){w[t.dataset.wh]=clamp(Math.round(v),t.dataset.wh==='w'?80:70,t.dataset.wh==='w'?ENV.wa.width:ENV.wa.height);save()}t.value=Math.round(w[t.dataset.wh]);return}
  if(t.dataset.sel){
    const key=t.dataset.sel;
    applyKey(key,t.value);CCPreview.refresh(key,t.value);
    if(key==='island.style'||key==='t.form')renderPage();
  }
  if(t.dataset.lnk){setLink(curW(),t.value);return}
  if(t.dataset.txt){if(t._picked&&t._picked===t.value){t._picked=null;return}applyKey(t.dataset.txt,t.value.trim()).then(ok=>{if(ok)toast(IC.check,'已保存')});if(t.dataset.txt==='w.title'){const name=P.querySelector('.wlist .r.on .nm');if(name)name.firstChild.textContent=(curW().title||'文件夹')+' '}}
  if(['w.bg','w.ac','t.tc','t.icc','t.nc','ly.c','ly.hc','tb.c1'].includes(t.dataset.col))renderPage()});
P.addEventListener('keydown',ev=>{if(ev.isComposing||ev.keyCode===229)return;const t=ev.target;
  if(t.dataset.city&&!ev.isComposing){const l=t.nextElementSibling,its=[...l.children],i=its.findIndex(x=>x.classList.contains('on'));
    if((ev.key==='ArrowDown'||ev.key==='ArrowUp')&&its.length){ev.preventDefault();const n=ev.key==='ArrowDown'?(i+1)%its.length:(i<=0?its.length-1:i-1);its.forEach((x,k)=>x.classList.toggle('on',k===n));return}
    if(ev.key==='Enter'&&i>=0){ev.preventDefault();cityPick(t,its[i].textContent);return}
    if(ev.key==='Escape'){l.innerHTML='';return}}
  if(ev.key==='Enter'&&t.dataset.txt)t.blur()});
// 城市候选：页面内渲染，避免原生下拉弹层
function citySug(t){paintCity(t);clearTimeout(t._wxTimer);t._wxTimer=setTimeout(()=>{if(t.isConnected&&cityName(t)&&!LIVE.wx[cityName(t)])refreshCity(t);},650);const v=t.value.trim(),l=t.nextElementSibling;
  const hit=v?CITIES.filter(c=>c.includes(v)).sort((a,b)=>b.startsWith(v)-a.startsWith(v)).slice(0,8):CITIES.slice(0,8);
  l.innerHTML=hit.length&&!(hit.length===1&&hit[0]===v)?hit.map(c=>`<b>${c}</b>`).join(''):''}
function cityPick(t,c){t.value=c;t.nextElementSibling.innerHTML='';t._picked=c;applyKey(t.dataset.txt,c).then(ok=>{if(ok)toast(IC.check,'已保存')});t.blur()}
P.addEventListener('compositionend',ev=>{if(ev.target.dataset.city)citySug(ev.target)});
P.addEventListener('focusin',ev=>{if(ev.target.dataset.city)citySug(ev.target)});
P.addEventListener('focusout',ev=>{if(ev.target.dataset.city)ev.target.nextElementSibling.innerHTML=''});
P.addEventListener('mousedown',ev=>{const b=ev.target.closest('.csug b');if(!b)return;ev.preventDefault();cityPick(b.parentElement.previousElementSibling,b.textContent)});
function confirmAgain(button,label){
  if(Date.now()<button._confirmUntil){button._confirmUntil=0;delete button.dataset.confirming;return true;}
  button.dataset.confirming=page==='widgets'?selW:page;
  const original=[...button.childNodes];button._confirmUntil=Date.now()+4000;button.textContent=label;
  setTimeout(()=>{if(button.isConnected&&button._confirmUntil){button._confirmUntil=0;delete button.dataset.confirming;button.replaceChildren(...original);}},4000);
  return false;
}
P.addEventListener('click',async ev=>{
  const q=s=>ev.target.closest(s);let x;
  if(x=q('[data-library]')){libraryGroup='all';go('widgets','library');return}
  if(x=q('[data-category]')){libraryGroup=x.dataset.category;renderPage();return}
  if(x=q('[data-expand]')){CCPreview.expand();return}
  if(x=q('[data-section]')){
    section=x.dataset.section;renderPage();P.scrollTop=0;
    if(!section&&page==='home')P.querySelector('[data-section]')?.focus({preventScroll:true});
    return
  }
  if(x=q('[data-city-refresh]')){refreshCity(x.closest('.set').querySelector('[data-city]'));return;}
  if(x=q('[data-sticker]')){applyKey('island.sticker',x.dataset.sticker);renderPage();return;}
  if(x=q('[data-island]')){await islandSettingAction(x);return;}
  if(x=q('[data-mb-toggle]')){
    const id=x.dataset.mbToggle,m=S.island.mailboxes?.find(i=>i.id===id);
    if(m){await X.island('mail-toggle',{id,enabled:!m.enabled});S=X.getState();renderPage();}
    return;
  }
  if(x=q('[data-mb-test]')){
    const id=x.dataset.mbTest;x.disabled=true;x.textContent='验证中…';
    try{const r=await X.island('mail-test',id);toast(r?.ok?IC.check:IC.warn,r?.ok?'邮箱只读连接正常 ✓':esc(r?.error||'连接测试未通过'));}
    finally{if(x.isConnected){x.disabled=false;x.textContent='测试连接';}}
    return;
  }
  if(x=q('[data-mb-del]')){
    if(!confirmAgain(x,'确认移除？'))return;
    const r=await X.island('mail-remove',x.dataset.mbDel);
    if(r?.ok){S=X.getState();renderPage();toast(IC.del,'已移除该邮箱并清除本机授权码');}
    return;
  }
  if(x=q('[data-imode]')){
    const k=x.dataset.imode,old=S.island.contents;
    const list=old.includes(k)?old.filter(v=>v!==k):[...old,k];
    if(!list.length){toast(IC.warn,'请至少保留一项胶囊内容');return;}
    applyKey('island.contents',list);renderPage();return;
  }
  if(x=q('[data-sw]')){const k=x.dataset.sw;if(k==='island.otpAlerts'){if(!S.island.otpAlerts){openOtpSafetyModal();return;}applyKey(k,false);renderPage();return;}if(k==='w.showTitle'||k==='w.autoClose'){const value=curW()[k.slice(2)]===false;applyKey(k,value);x.classList.toggle('on',value);x.setAttribute("aria-checked",String(value));return}applyKey(k,!(getP(k)??(k==='settings.frost'||k==='settings.tbFullNormal')));x.classList.toggle('on');x.setAttribute('aria-checked',String(x.classList.contains('on')));if(k==='on.island'&&page==='island')paintMailStatuses();if(page==='home'||k==='on.widgets'||k==='on.tbw'||k==='on.tb')renderPage();if(k==='on.tb')setTimeout(rerender,600);return}
  if(x=q('.seg b')){const k=x.parentElement.dataset.seg;let v=x.dataset.v;if(k==='island.fpsCap'&&v!=='auto')v=Number(v);if(k==='clock.h24')v=v==='true';if(k==='tb.fill'&&v!==S.tb.fill)S.tb.op=v==='clear'?0:60;applyKey(k,v);renderPage();if(k==='w.fit'&&v==='cover'&&curW().s.img)openCrop(curW());return}
  if(x=q('[data-ck]')){const k=x.dataset.ck;applyKey(k,!getP(k));renderPage();return}
  if(x=q('[data-pre]')){const v=x.dataset.v;if(x.dataset.pre==='island'){applyKey('island.preset',v);renderPage();return;}if(x.dataset.pre==='global'){S.settings.ccTheme=ccTheme();S.preset=v;applyTheme()}else curW().s.preset=v;save();renderPage();return}
  if(x=q('[data-tbs]')){const st=x.dataset.tbs;S.tb.style=st;Object.assign(S.tb,TB_PRESET[st]);S.on.tb=true;save();renderPage();setTimeout(renderPage,700);return}
  if(x=q('[data-pal]')){S.tb.c1=x.dataset.pal;S.on.tb=true;save();renderPage();setTimeout(renderPage,700);return}
  if(x=q('[data-add]')){const t=x.dataset.add,d=WTYPES[t];
    const w={id:uid(),type:t,w:d.w,h:d.h,vis:true,top:false,lock:false,s:newStyle()};
    Object.assign(w,emptyPosition(w));
    if(ExtUI.has(t)){await ExtUI.add(w);return;}
    if(t==='folder'){w.s.fit='cover';w.s.imgDim=32}
    if(t==='launch'||t==='organizer'||t==='folder')w.items=[];S.widgets.push(w);selW=w.id;section='look';P.scrollTop=0;S.on.widgets=true;if(t==='lyrics')S.on.dlyric=true;if(t==='photo')w.s.fit='cover';if(!await save())return;renderPage();toast(d.ic,`已添加「${d.n}」到桌面（Win + D 查看），可直接拖动摆放`);return}
  if(x=q('[data-wt]')){const w=S.widgets.find(o=>o.id===(x.closest('[data-pick]')?.dataset.pick??x.closest('[data-widget-actions]')?.dataset.widgetActions)),a=x.dataset.wt;
    if(a==='locate'){
      selW=w.id;renderPage();
      if(!S.on.widgets)toast(IC.warn,'桌面插件当前已关闭');
      else if(!w.vis)toast(IC.warn,'该插件已隐藏，点击眼睛图标显示后可定位');
      else if(w.type==='lyrics'&&!S.on.dlyric)toast(IC.warn,'桌面歌词已关闭，开启后可定位');
      else{X.send('desks','locate',w.id);toast(IC.check,'已在桌面高亮标记「'+esc(w.title||WTYPES[w.type].n)+'」');}
      return;
    }
    if(a==='vis')w.vis=!w.vis;if(a==='top')w.top=!w.top;if(a==='lock')w.lock=!w.lock;if(a==='del'){if(selW===w.id)selW=null;await removeWithUndo('widget',{id:w.id},'已移除桌面插件');return;}
    save();renderPage();return}
  if(x=q('[data-pick]')){selW=x.dataset.pick;section='look';X.send('desks','locate',selW);renderPage();P.scrollTop=0;return}
  if(x=q('[data-nic]')){curT().ic=x.dataset.nic;save();renderPage();return}
  if(x=q('[data-tadd]')){const t=x.dataset.tadd;const w={id:uid(),type:t,zone:'right',width:t==='lyric'?240:0,form:t==='lyric'?'lyric':'icon-text',tc:'',bo:0,font:'Microsoft YaHei UI'};S.tbw.push(w);selT=w.id;S.on.tbw=true;save();renderPage();return}
  if(x=q('[data-tdel]')){ev.stopPropagation();if(selT===x.dataset.tdel)selT=null;await removeWithUndo('tbw',{id:x.dataset.tdel},'已移除任务栏挂件');return}
  if(x=q('[data-tid]')){selT=x.dataset.tid;renderPage();return}
  if(x=q('[data-goto]')){go(x.dataset.goto,x.dataset.targetTab||'');revealSetting(x.dataset.focusKey);return}
  if(x=q('[data-url]')){X.openUrl(x.dataset.url);return}
  if(x=q('[data-m]')){if(!LIVE.media){toast(IC.warn,'没有正在播放的音乐');return}X.media(x.dataset.m);return}
  if(x=q('[data-b]')){const b=x.dataset.b,w=curW();let savedMessage;
    if(b==='applyAll'){
      const colors={preset:null,bg:null,ac:null};
      S.widgets.forEach(w=>Object.assign(w.s,colors));Object.assign(S.island,colors);
      S.tb.style=TB_STYLE(S.preset);Object.assign(S.tb,TB_PRESET[S.tb.style]);S.on.tb=true;
      if(!await X.setState(S,true))return;applyTheme();renderPage();toast(IC.style,`已将「${PRESETS[S.preset]}」应用到全部插件、灵动岛、任务栏`);return;
    }
    if(b==='syncAll'){if(!confirmAgain(x,'确认同步到全部桌面插件？'))return;const s=w.s;S.widgets.forEach(o=>o.s={...s,img:o.s.img,iw:o.s.iw,ih:o.s.ih,crop:o.s.crop,fit:o.s.fit,imgDim:o.s.imgDim,dir:o.s.dir});savedMessage='样式已同步到全部插件'}
    if(b==='lockAll'){S.settings.lockAll=!S.settings.lockAll;savedMessage=S.settings.lockAll?'已锁定全部插件':'已解除全部锁定'}
    if(b==='wReset'){if(!confirmAgain(x,'确认恢复默认样式？'))return;Object.assign(w.s,newStyle());}
    if(b==='bgReset')w.s.bg=null;
    if(b==='acReset')w.s.ac=null;
    if(b==='imgUp'){$('#imgFile').click();return}
    if(b==='lnkPick'){$('#linkFile').click();return}
    if(b==='lnkDel'){w.link=null;savedMessage='已解除绑定，相框只展示图片'}
    if(b==='frostUp'){$('#frostFile').click();return}
    if(b==='frostReset'){S.settings.frostImg='';if(!await save())return;renderPage();toast(IC.check,'磨砂背景已改回系统壁纸');return}
    if(b==='crop'){openCrop(w);return}
    if(b==='imgDel')w.s.img=null;
    if(b==='lyAuto')S.ly.c=S.ly.hc=null;
    if(b==='tcAuto')curT().tc='';
    if(b==='iccAuto')curT().icc='';
    if(b==='ncAuto')curT().nc='';
    if(b==='tbHeal'){X.tbHeal();toast(IC.check,'正在重新应用任务栏样式，几秒后主副屏同时生效');return}
    if(b==='tbDefault'){S.on.tb=false;savedMessage='任务栏已恢复 Windows 原来的外观'}
    if(b==='off-'||b==='off+')S.ly.offset=Math.round((S.ly.offset+(b==='off+'?.5:-.5))*10)/10;
    if(b==='search'){await X.lyricNext();return}
    if(b==='bindLrc'){if(!LIVE.media){toast(IC.warn,'请先播放歌曲，再为它绑定歌词');return}$('#lrcFile').click();return}
    if(b==='export'||b==='backup'){if(await X.exportCfg(b==='backup'))toast(IC.check,b==='backup'?'完整备份已保存':'配置已导出');return}
    if(b==='import'){const r=await X.importCfg();if(r){S=X.getState();applyTheme();renderPage();toast(IC.check,'配置已导入')}return}
    if(b==='reset'){
      if(!confirmAgain(x,'确认恢复全部默认？'))return;
      if(!await X.resetCfg())return;S=X.getState();selW=selT=null;section='';applyTheme();renderPage();toast(IC.check,'已恢复默认');return;
    }
    if(b==='quit'){X.quit();return}
    if(!await save())return;
    renderPage();if(savedMessage)toast(IC.check,savedMessage);return}
});
function openCrop(w){if(!w||!w.s.img)return;X.send('deskTop','crop',w.id)}
// 位置与顺序：拖放
let dragT=null;
function clearInsert(){P.querySelectorAll('.insert-before,.insert-after').forEach(el=>el.classList.remove('insert-before','insert-after'));}
P.addEventListener('dragleave',e=>{if(!e.relatedTarget?.closest?.('.zone'))clearInsert();});
P.addEventListener('dragstart',ev=>{const z=ev.target.closest('[data-tid]');if(z){dragT=z.dataset.tid;ev.dataTransfer.effectAllowed='move'}});
P.addEventListener('dragover',ev=>{const z=ev.target.closest('.zone');if(!z||!dragT)return;ev.preventDefault();const tile=ev.target.closest('[data-tid]');clearInsert();if(tile&&tile.dataset.tid!==dragT){const r=tile.getBoundingClientRect();tile.classList.add(ev.clientY<r.top+r.height/2?'insert-before':'insert-after');}P.querySelectorAll('.zone').forEach(o=>o.classList.toggle('over',o===z))});
P.addEventListener('drop',ev=>{const z=ev.target.closest('.zone');if(!z||!dragT)return;ev.preventDefault();
  if(ev.target.closest('[data-tid]')?.dataset.tid===dragT){clearInsert();return;}
  const w=S.tbw.find(o=>o.id===dragT);S.tbw=S.tbw.filter(o=>o!==w);w.zone=z.dataset.zone;
  const before=ev.target.closest('[data-tid]');if(before&&before.dataset.tid!==w.id)S.tbw.splice(S.tbw.findIndex(o=>o.id===before.dataset.tid)+Number(before.classList.contains('insert-after')),0,w);
  else{const idx=S.tbw.map(o=>o.zone).lastIndexOf(w.zone);S.tbw.splice(idx+1,0,w)}
  dragT=null;save();renderPage()});
P.addEventListener('dragend',()=>{clearInsert();dragT=null;P.querySelectorAll('.zone').forEach(o=>o.classList.remove('over'))});
// 文件：歌词与图片
$('#lrcFile').onchange=async e=>{const f=e.target.files[0];e.target.value='';if(!f)return;const t=await f.text();
  if(!parseLrc(t).length){toast(IC.warn,'未识别到有效的 LRC 时间轴');return}
  if(await X.lyricBind(t))toast(IC.check,`已为「${esc(LIVE.media?.title||'')}」绑定歌词：${esc(f.name)}`)};
$('#imgFile').onchange=e=>{const f=e.target.files[0];e.target.value='';const w=curW();if(!f||!w)return;
  const id=w.id,ph=w.type==='photo',png=(ph||w.type==='folder')&&/png|gif|webp/i.test(f.type);
  const img=new Image();img.onload=async()=>{
    const k=Math.min(1,(ph?2560:1600)/Math.max(img.width,img.height)),c=document.createElement('canvas');c.width=Math.round(img.width*k);c.height=Math.round(img.height*k);
    c.getContext('2d').drawImage(img,0,0,c.width,c.height);URL.revokeObjectURL(img.src);
    const url=await X.saveImage(png?c.toDataURL('image/png'):c.toDataURL('image/jpeg',.92));if(!url){toast(IC.warn,'图片保存失败');return}
    const w=S.widgets.find(item=>item.id===id);if(!w)return;
    const fit=w.s.fit||'cover';Object.assign(w.s,{img:url,iw:c.width,ih:c.height,crop:{cx:.5,cy:.5,z:1},fit});if(ph)w.s.imgDim=0;else if(w.s.imgDim==null)w.s.imgDim=w.type==='folder'?32:25;
    if(!await save())return;renderPage();toast(IC.img,`已为「${WTYPES[w.type].n}」填充图片`);if(fit==='cover')openCrop(w)};
  img.onerror=()=>{URL.revokeObjectURL(img.src);toast(IC.warn,'无法读取该图片')};img.src=URL.createObjectURL(f)};

$('#frostFile').onchange=e=>{const f=e.target.files[0];e.target.value='';if(!f)return;
  const img=new Image();img.onload=async()=>{
    const k=Math.min(1,2560/Math.max(img.width,img.height)),c=document.createElement('canvas');c.width=Math.round(img.width*k);c.height=Math.round(img.height*k);
    c.getContext('2d').drawImage(img,0,0,c.width,c.height);URL.revokeObjectURL(img.src);
    const url=await X.saveImage(c.toDataURL('image/jpeg',.9));if(!url){toast(IC.warn,'图片保存失败');return}
    S.settings.frostImg=url;if(!await save())return;renderPage();toast(IC.img,'已设置磨砂背景图片')};
  img.onerror=()=>{URL.revokeObjectURL(img.src);toast(IC.warn,'无法读取该图片')};img.src=URL.createObjectURL(f)};

/* ---- 实时刷新 ---- */
function liveTick(){
  if(page==='home')CCPreview.tick();
  const m=LIVE.media,p=mediaPos();
  const pp=$('#ccProg');if(pp)pp.style.width=(m&&m.dur>0?p/m.dur*100:0)+'%';
  const pt=$('#ccPt');if(pt)pt.textContent=m&&m.dur>0?fmt(p)+' / '+fmt(m.dur):'';
  const cl=$('#ccLine');if(cl){const i=LIVE.lines.length?curLyricIndex():-1;cl.textContent=i>=0?LIVE.lines[i].x:(m?(LIVE.lyr.searching?'正在匹配歌词…':''):'')}
}
setInterval(()=>{if(!document.hidden&&(page==='home'||page==='music'))liveTick()},250);
function rerender(){const st=P.scrollTop;const a=document.activeElement;if(a&&P.contains(a)&&a.matches('input,select'))return;renderPage();P.scrollTop=st}
let mKey='';
window.onLive=k=>{
  if(k==='weather'){paintCities();CCPreview.updateWeather()}
  if(k==='fps'||k==='env')updateFpsPage();
  if(k==='media'){const m=LIVE.media,nk=m?m.title+'|'+m.artist+'|'+m.playing+'|'+m.thumbUrl:'';if(nk!==mKey){mKey=nk;if(page==='home'||page==='music')rerender()}}
  if((k==='lyrics'||k==='cover')&&page==='music')rerender();
  if(k==='env'&&(page==='taskbar'||page==='tbw'||page==='home'||page==='widgets'||page==='island'))rerender();
};
// Taskbar entry when the island has deliberately been hidden or made click-through.
function paintQuickTodos(){
  const list=$('#quickTodos .tasks');if(!list)return;
  list.replaceChildren();
  if(!S.todos.length)list.textContent='还没有待办';
  for(const item of S.todos){
    const label=document.createElement('label'),check=document.createElement('input');
    check.type='checkbox';check.checked=!!item.d;
    check.onchange=async()=>{check.disabled=true;try{
      if(!await X.island('todo-toggle',{id:item.id,done:check.checked}))paintQuickTodos();
    }finally{check.disabled=false}};
    label.append(check,document.createTextNode(item.t));list.append(label);
  }
}
function showQuickTodos(){
  let d=$('#quickTodos');
  if(!d){
    d=document.createElement('dialog');d.id='quickTodos';d.setAttribute('aria-labelledby','quickHeading');
    d.innerHTML='<style>#quickTodos{width:min(420px,80vw);padding:22px;border:1px solid #8886;box-shadow:0 14px 60px #0004;border-radius:18px;background:Canvas;color:CanvasText;color-scheme:light dark}#quickTodos::backdrop{background:#0004}#quickTodos header,#quickTodos form,#quickTodos label{display:flex;align-items:center;gap:12px}#quickTodos header{justify-content:space-between;font-size:18px}#quickTodos form{margin:20px 0 12px}#quickTodos button,#quickTodos input[type=text]{padding:8px 12px;font:inherit;color:inherit;background:#8882;border:1px solid #8886;border-radius:8px}#quickTodos input[type=text]{flex:1;min-width:0}#quickTodos .tasks{max-height:45vh;overflow:auto}#quickTodos label{padding:9px 2px;overflow-wrap:anywhere}#quickTodos label:has(:checked){text-decoration:line-through;opacity:.68}#quickTodos :focus-visible{outline:2px solid Highlight;outline-offset:1px}</style><header><strong id="quickHeading">待办</strong><button type="button">关闭</button></header><form><input type="text" maxlength="256" required autofocus placeholder="添加待办" aria-label="添加待办"><button>添加</button></form><div class="tasks"></div><div role="status"></div>';
    document.body.append(d);
    d.querySelector('header button').onclick=()=>d.close();
    d.onclose=()=>d.remove();
    d.querySelector('form').onsubmit=async ev=>{
      ev.preventDefault();const input=d.querySelector('input'),value=input.value.trim();
      if(!value||input.disabled)return;input.disabled=true;
      try{if(await X.island('todo-add',value))input.value=''}finally{input.disabled=false;input.focus()}
    };
  }
  paintQuickTodos();if(!d.open)d.showModal();d.querySelector('input').focus();
}
X.on('feedback',msg=>{const v=$('#quickTodos [role=status]');if(v)v.textContent=msg;});
X.onState(s=>{S=s;applyTheme();rerender();paintQuickTodos()});
X.on('go',p=>p==='todos'?showQuickTodos():go(p));
const initialPage=new URLSearchParams(location.search).get('page')||'home';
applyTheme();go(initialPage==='todos'?'home':initialPage);
if(initialPage==='todos')showQuickTodos();
$('#ver').textContent='v'+ENV.version;


/* 相框绑定路径 */
async function setLink(w,p){if(!w)return;const l=await linkOf(p);w.link=l;if(!await save())return;renderPage();toast(IC.check,l?`已绑定「${esc(l.n)}」，双击相框即可打开`:'已解除绑定，相框只展示图片')}
$('#linkFile').onchange=e=>{const f=e.target.files[0];e.target.value='';if(!f)return;const p=X.pathOf(f);if(!p){toast(IC.warn,'无法读取该文件的路径');return}setLink(curW(),p)};
