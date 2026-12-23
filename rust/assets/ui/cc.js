/* =================== 控制中心 =================== */
if(new URLSearchParams(location.search).get('rounded')==='1')document.documentElement.classList.add('rounded-frame');
const NAV=[['home','','概览'],['widgets','','桌面插件'],['island','\uE91F','灵动岛'],['taskbar','','任务栏'],['components','','组件与联动'],['music','','音乐歌词'],['fps','\uE7FC','帧率监控'],['settings','','设置']];
let page='home',selW=null,selT=null,section='',libraryGroup='all';
const navKey=()=>page==='tbw'?'taskbar':page;
function renderNav(){
  const nav=$('#nav');
  if(!nav.childElementCount){
    const labels={widgets:'个性化',components:'功能'};
    nav.innerHTML=`<button class="cc-search" type="button" data-find><i class="i">&#xE721;</i>搜索设置<kbd>Ctrl K</kbd></button>`+
      NAV.map(([k,ic,n])=>(labels[k]?`<small>${labels[k]}</small>`:'')+
        `<a href="#${k}" data-go="${k}"><i class="i" aria-hidden="true">${ic}</i>${n}</a>`).join('')+
      `<div class="cc-theme" aria-label="控制中心风格">${[['dark','&#xE708;','深色'],['mono','&#xE706;','墨白']].map(([k,ic,n])=>`<button type="button" data-theme="${k}"><i class="i">${ic}</i>${n}</button>`).join('')}</div>`;
    applyTheme();
  }
  for(const link of nav.querySelectorAll('[data-go]')){
    const selected=link.dataset.go===navKey();
    link.classList.toggle('on',selected);
    if(selected)link.setAttribute('aria-current','page');else link.removeAttribute('aria-current');
  }
}
function go(p,tab=''){
  const [pg,id]=(p||'home').split(':');
  page=pg==='tbw'||NAV.some(n=>n[0]===pg)?pg:'home';
  section=tab;
  if(id&&page==='widgets')selW=id;
  if(id&&page==='tbw')selT=id;
  X.ccPage(page);
  renderNav();renderPage();$('#page').scrollTop=0;
}
$('#nav').addEventListener('click',ev=>{
  const link=ev.target.closest('[data-go]'),theme=ev.target.closest('[data-theme]');
  if(link){ev.preventDefault();go(link.dataset.go)}
  if(theme&&theme.dataset.theme!==ccTheme()){
    S.settings.ccTheme=theme.dataset.theme;
    applyTheme();save();
  }
  if(ev.target.closest('[data-find]'))openSettingsSearch();
});
document.querySelectorAll('[data-act]').forEach(b=>b.onclick=()=>X.win(b.dataset.act));
// 复用各页已有的点击逻辑。原生按钮、文本输入及输入法按键由 WebView 处理。
$('#cc').addEventListener('keydown',ev=>{
  if(ev.defaultPrevented||ev.isComposing||ev.keyCode===229||ev.altKey||ev.ctrlKey||ev.metaKey)return;
  const el=ev.target,nav=el.matches('[data-go]');
  if(nav&&['ArrowDown','ArrowUp','Home','End'].includes(ev.key)){
    ev.preventDefault();
    const links=[...$('#nav').querySelectorAll('[data-go]')],n=links.length;
    const next=ev.key==='Home'?0:ev.key==='End'?n-1:(links.indexOf(el)+(ev.key==='ArrowDown'?1:-1)+n)%n;
    links[next].focus();
    return;
  }
  if(!['Enter',' '].includes(ev.key)||el.matches('button,input,textarea,select'))return;
  if(!nav&&!el.matches('[role="button"],[role="switch"],[role="checkbox"]'))return;
  ev.preventDefault();
  if(!ev.repeat)el.click();
});
function prepareControls(panel){
  for(const el of panel.querySelectorAll('.sw,.seg b,[data-ck],[data-pre],[data-tbs],[data-pal],[data-wt],[data-pick]>.nm,[data-nic],[data-tadd],[data-tid],[data-tdel],[data-url],[data-m]')){
    const on=el.classList.contains('on');
    if(!el.matches('button')){
      el.tabIndex=0;
      el.setAttribute('role',el.matches('.sw')?'switch':el.matches('[data-ck]')?'checkbox':'button');
    }
    if(el.matches('.sw,[data-ck]'))el.setAttribute('aria-checked',String(on));
    if(el.matches('.seg b,[data-pre],[data-tbs],[data-nic]'))el.setAttribute('aria-pressed',String(on));
    const label=el.title||(el.matches('i[data-tdel]')?'移除挂件':null)||
      ({prev:'上一首',play:'播放或暂停',next:'下一首'})[el.dataset.m];
    if(label)el.setAttribute('aria-label',label);
  }
  for(const el of panel.querySelectorAll('[data-add]'))el.setAttribute('aria-label','添加'+WTYPES[el.dataset.add].n);
  for(const row of panel.querySelectorAll('.set')){
    const name=row.querySelector('.lab')?.firstChild?.textContent.trim();
    if(!name)continue;
    for(const el of row.querySelectorAll('input,select,.sw'))if(!el.hasAttribute('aria-label'))el.setAttribute('aria-label',name);
  }
}
// 同一页重绘后以控件用途、所属插件和选项标识恢复焦点，避免调错其他插件。
function pageFocus(panel){
  const active=document.activeElement;
  if(!panel.contains(active)||panel.dataset.page!==page)return null;
  const key=el=>JSON.stringify([el.tagName,el.id,el.closest('[data-pick]')?.dataset.pick,
    el.closest('[data-seg]')?.dataset.seg,el.closest('[data-tid]')?.dataset.tid,
    Object.entries(el.dataset).filter(([k])=>k!=='confirming')]);
  const id=key(active),selection=active.selectionStart!=null?[active.selectionStart,active.selectionEnd]:null;
  return ()=>{
    const target=[...panel.querySelectorAll('button,input,select,textarea,[tabindex]')].find(el=>key(el)===id);
    if(!target||target.disabled)return;
    target.focus({preventScroll:true});
    if(selection&&target.setSelectionRange)target.setSelectionRange(...selection);
  };
}
// Legacy profiles inherit once. Merely opening the center must never migrate a file.
 function ccTheme(){
   const k=S.settings.ccTheme;
   return k==='mono'||k==='dark'?k:S.preset==='mono'?'mono':'dark';
 }
 function applyTheme(){
   const theme=ccTheme(),cc=$('#cc');
   for(const c of ['th-light','th-mono'])cc.classList.toggle(c,theme==='mono');
   for(const el of document.querySelectorAll('[data-theme]'))el.setAttribute('aria-pressed',String(el.dataset.theme===theme));
 }
const sw=(k,on)=>`<button type="button" class="sw ${on?'on':''}" data-sw="${k}" role="switch" aria-checked="${!!on}"></button>`;
const seg=(k,opts,v)=>`<div class="seg" data-seg="${k}">${Object.entries(opts).map(([a,b])=>`<b data-v="${a}" class="${a===v?'on':''}">${b}</b>`).join('')}</div>`;
const rng=(k,v,min,max,unit='')=>`<input type="range" data-rg="${k}" min="${min}" max="${max}" value="${v}"><span class="val" data-rv="${k}">${v}${unit}</span>`;
const col=(k,v)=>`<input type="color" data-col="${k}" value="${v}">`;
// 城市：可从常用城市列表选择，也可直接输入；ph 为留空时的提示
const city=(k,v,ph)=>`<span class="cbox"><input class="tin city" data-city="1" data-txt="${k}" value="${esc(v||'')}" placeholder="${esc(ph)}" spellcheck="false" autocomplete="off"><span class="csug"></span></span><small class="city-status"></small><button class="btn sm" data-city-refresh title="刷新天气">↻</button>`;
const wxSource=()=>set('','天气信息来源',S.settings.wxSrc==='cma'?'逐时预报缺失时，使用气象站坐标向 Open-Meteo 补查。':'',seg('settings.wxSrc',{cma:'中国气象局',openmeteo:'全球气象',wttr:'wttr.in'},S.settings.wxSrc));
const dispName=d=>d.primary?`主屏（${d.w}×${d.h}）`:`扩展屏 ${d.no}${d.label?' · '+d.label:''}（${d.w}×${d.h}）`;
function dispPick(k,v){const L=ENV.displays||[];if(!L.find(d=>d.id===v))v='primary';
  return L.length>1?sel(k,L.map(d=>[d.id,dispName(d)]),v):'<span class="muted">未检测到扩展屏</span>'}
const sel=(k,opts,v)=>`<select data-sel="${k}">${opts.map(o=>Array.isArray(o)?o:[o,o]).map(([a,b])=>`<option value="${a}" ${a==v?'selected':''}>${b}</option>`).join('')}</select>`;
const set=(ic,lab,sub,ctl)=>`<div class="set">${ic?`<i class="i ii">${ic}</i>`:''}<div class="lab">${lab}${sub?`<small>${sub}</small>`:''}</div>${ctl}</div>`;
const presetCards=(k,v)=>`<div class="grid g4">${Object.entries(PRESETS).map(([p,n])=>`<div class="pcard ${p===v?'on':''}" data-pre="${k}" data-v="${p}"><div class="pv"><div class="p-${p}"><i class="i">&#xE823;</i>&nbsp;12:30</div></div>${n}</div>`).join('')}</div>`;
const cover=(m,cls='')=>`<div class="cover ${cls}" style="background:${m&&m.thumbUrl?`center/cover url(&quot;${m.thumbUrl}&quot;)`:'linear-gradient(135deg,#ff6b9a,#6c5ce7 60%,#2ec5ff)'}">${m&&m.thumbUrl?'':'<i class="i">&#xEC4F;</i>'}</div>`;
const TB_NAMES={
  classic:['经典','浅灰实底，接近系统风格'],glass:['玻璃','深色亚克力半透明'],glass2:['玻璃2','浅色亚克力半透明'],
  liquid:['液态玻璃','冰蓝通透亚克力'],amber:['茶珀','烟熏暖茶亚克力半透明'],dark:['深色','深色纯色，适配深色壁纸'],gold:['流金','黑曜暗金亚克力半透明'],
  aurora:['极光','深空夜蓝亚克力半透明'],jade:['青岚','松烟深青亚克力半透明'],sand:['暖砂','燕麦暖白亚克力半透明'],
  minimal:['素白','纯白实底']
};
const TB_STYLE=p=>p==='neu'?'classic':p==='mono'?'dark':p;
