// Extension preferences are staged locally. Only configure() can grant access.
const ExtUI=(()=>{
  const sensors={webcam:'摄像头',microphone:'麦克风',location:'定位'};
  const apps={Outlook:'Outlook / 邮件',Telegram:'Telegram',Feishu:'飞书'};
  const definitions={
    privacy:{
      initialize(p){if(!Object.keys(sensors).some(k=>p[k]))for(const k of Object.keys(sensors))p[k]=true},
      warning(p){return '仅在本机读取 Windows 传感器使用记录，显示'+Object.keys(sensors).filter(k=>p[k]).map(k=>sensors[k]).join('、')+'的占用状态与时长。不会访问音视频内容或位置坐标。'+(p.hideAppNames?'已隐藏应用名。':'桌面和提醒可能显示应用名，录屏时请注意隐私。')},
      fields:p=>checks({...sensors,hideAppNames:'隐藏具体应用名'},p),
      sensitive:(p,old)=>Object.keys(sensors).some(k=>p[k]&&!old[k])||(!p.hideAppNames&&old.hideAppNames)
    },
    notify:{
      warning(p){return '需要 Windows 通知访问权限。系统授权范围包含所有通知，星叙只在本机汇总所选应用的标题与正文，可能含私信或验证码。不会拦截系统横幅。当前应用为 '+(p.apps.map(x=>Object.hasOwn(apps,x)?apps[x]:x).join('、')||'无')+'。'},
      fields:p=>`<b>接收这些应用的通知</b><div class="ext-options">${Object.entries(apps).map(([k,n])=>`<label><input type="checkbox" data-app="${k}" ${p.apps.includes(k)?'checked':''}>${n}</label>`).join('')}</div>
        <label>其他应用的 AUMID，每行一个<textarea class="tin" rows="3" data-aumid placeholder="可用 PowerShell 的 Get-StartApps 查看">${esc(p.apps.filter(a=>!Object.hasOwn(apps,a)).join('\n'))}</textarea></label>
        ${checks({dnd:'灵动岛免打扰',muteFullscreen:'全屏时静音'},p)}
        <p data-notify-state>${esc(notifyStatus(live.notify,''))}</p>
        ${p.enabled?'<button type="button" class="btn" data-notification-access>打开 Windows 通知权限</button>':''}`,
      read(d,p){p.apps=[...new Set([...Array.from(d.querySelectorAll('[data-app]:checked'),e=>e.dataset.app),...d.querySelector('[data-aumid]').value.split(/[\r\n]+/).map(x=>x.trim()).filter(Boolean)])]},
      sensitive:(p,old)=>p.apps.some(x=>!old.apps.includes(x))
    }
  };
  const checks=(map,p)=>`<div class="ext-options">${Object.entries(map).map(([k,n])=>`<label><input type="checkbox" data-pref="${k}" ${p[k]?'checked':''}>${esc(n)}</label>`).join('')}</div>`;
  const alertKey=k=>definitions[k].alertKey||k+'Alerts';
  let live=ENV.extensions||{};
  function notifyStatus(data,fallback){
    return data?.error||(data?.connected?'已连接 Windows 通知中心':fallback);
  }
  function rows(){
    const toggle=(k,attr,label,on)=>`<button type="button" role="switch" class="sw ${on?'on':''}" aria-checked="${!!on}" aria-label="${WTYPES[k].n}${label}" data-ext-${attr}="${k}"></button>`;
    return `<h2>组件与联动</h2><div class="card cc-services">
      <div class="cc-service muted"><span>组件</span><span>启用服务</span><span>桌面显示</span><span>岛上提醒</span><span>管理</span></div>`+
      ['ai_quota','translate','bilibili','privacy','notify'].map(k=>{
        const t=WTYPES[k],p=S.extensions[k],alerts=S.island[alertKey(k)],visible=S.widgets.some(w=>w.type===k&&w.vis);
        const hint=!p.enabled?'已关闭':!alerts&&!(S.on.widgets&&visible)?'待命 · 未显示卡片或联动':'已开启';
        const msg=k==='notify'?notifyStatus(live[k],hint):live[k]?.error||hint;
        const access=k==='notify'&&p.enabled?'<button type="button" class="btn sm" data-ext-access>系统通知权限</button>':'';
        return `<div class="cc-service"><div class="row"><i class="i cc-glyph" style="--hue:${t.c}">${t.ic}</i><div><b>${t.n}</b>
          <div class="muted" data-ext-status="${k}" data-original="${esc(hint)}">${esc(msg)}</div>${access}</div></div>
          ${toggle(k,'toggle','服务',p.enabled)}
          ${toggle(k,'card','桌面显示',visible)}
          ${toggle(k,'alert','岛上提醒',alerts)}
          <button class="btn sm" aria-label="${t.n}设置" data-ext-settings="${k}">设置</button></div>`;
      }).join('')+'</div><p class="muted">隐藏桌面卡片仍可在岛上提醒。关闭服务会停止后台处理并关闭联动。</p>'+
      (!S.on.widgets?'<button class="btn" data-goto="widgets">桌面插件整体已隐藏 · 前往开启</button>':'')+
      (!S.on.island?'<button class="btn" data-goto="island">灵动岛已隐藏 · 前往开启</button>':'');
  }
  function modal(id,title,body,yes){
    const d=document.createElement('dialog');
    d.className='cc-dialog ext-dialog';d.id=id;
    d.setAttribute('aria-labelledby',id+'Title');
    d.innerHTML=`<h3 id="${id}Title">${esc(title)}</h3>${body}<div class="ext-actions"><button type="button" class="btn" autofocus data-ext-cancel>取消</button><button type="button" class="btn pri" data-ext-confirm>${yes}</button></div>`;
    $('#cc').append(d);
    d.querySelector('[data-ext-cancel]').onclick=()=>d.close();
    d.querySelector('[data-ext-confirm]').onclick=()=>d.close('confirmed');
    d.onkeydown=e=>e.stopPropagation();
    d.showModal();
    return d;
  }
  const wait=d=>new Promise(resolve=>d.onclose=()=>{d.remove();resolve(d.returnValue==='confirmed')});
  async function configure(k,p,alerts,widget){
    const def=definitions[k],old=S.extensions[k],fresh=p.enabled&&!old.enabled;
    if(fresh)def.initialize?.(p);
    const ask=!!(widget||fresh||alerts&&!S.island[alertKey(k)]||p.enabled&&def.sensitive?.(p,old));
    if(ask){
      const d=modal('extConsent','开启'+WTYPES[k].n+'？',`<p>${esc(def.warning(p))}</p><p>${alerts?'将在灵动岛显示提醒。':''}可随时在桌面插件中关闭，关闭后停止后台服务。</p>`,'确认开启');
      if(!await wait(d))return false;
    }
    const r=await X.extension(k,'configure',{prefs:p,alerts,confirmed:ask,widget});
    if(!r?.ok){toast(IC.warn,esc(r?.error||'保存失败'));return false}
    S=X.getState();if(widget){selW=widget.id;if(page==='widgets')section='look';}
    const st=widget?0:P.scrollTop;renderPage();P.scrollTop=st;
    return true;
  }
  async function settings(k){
    const def=definitions[k],p=structuredClone(S.extensions[k]);
    const d=modal('extSettings',WTYPES[k].n+'设置',def.fields(p),'保存');
    d.dataset.kind=k;
    def.mount?.(d,p);
    const access=d.querySelector('[data-notification-access]');
    if(access)access.onclick=()=>X.extension(k,'settings');
    if(!await wait(d))return;
    for(const el of d.querySelectorAll('[data-pref]'))p[el.dataset.pref]=el.type==='checkbox'?el.checked:el.value;
    if(await def.read?.(d,p)===false)return;
    await configure(k,p,S.island[alertKey(k)]);
  }
  function enable(k,widget){
    const p={...S.extensions[k],enabled:true};
    return configure(k,p,S.island[alertKey(k)],widget);
  }
  document.addEventListener('click',async e=>{
    if(e.target.closest('[data-ext-access]'))return X.extension('notify','settings');
    const el=e.target.closest('[data-ext-settings],[data-ext-alert],[data-ext-toggle],[data-ext-card]');
    if(!el)return;
    const {extSettings,extAlert,extToggle,extCard}=el.dataset;
    if(extSettings)return settings(extSettings);
    const k=extAlert||extToggle||extCard,p={...S.extensions[k]};
    if(extAlert)return configure(k,{...p,enabled:true},!S.island[alertKey(k)]);
    if(extToggle)return configure(k,{...p,enabled:!p.enabled},false);
    const matches=S.widgets.filter(w=>w.type===k);
    if(!matches.length){
      const {w,h}=WTYPES[k],widget={id:uid(),type:k,w,h,vis:true,top:false,lock:false,s:newStyle()};
      Object.assign(widget,emptyPosition(widget));return enable(k,widget);
    }
    if(matches.some(w=>w.vis))matches.forEach(w=>w.vis=false);
    else{
      if(!p.enabled&&!await enable(k))return;
      const item=S.widgets.find(w=>w.type===k);
      if(!item)return;
      item.vis=true;
    }
    if(await save())renderPage();
  });
  X.on('extensions',next=>{
    live=next||{};
    for(const node of document.querySelectorAll('[data-ext-status]')){
      const k=node.dataset.extStatus;
      node.textContent=k==='notify'?notifyStatus(live[k],node.dataset.original):live[k]?.error||node.dataset.original;
    }
    const status=document.querySelector('[data-notify-state]');
    if(status)status.textContent=notifyStatus(live.notify,'');
  });
  return {definitions,rows,checks,configure,modal,wait,has:k=>Object.hasOwn(definitions,k),add:w=>enable(w.type,w),snapshot:()=>live};
})();
