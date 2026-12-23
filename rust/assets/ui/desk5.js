// Rendering consumes host snapshots only. No polling is needed.
const ExtDesk=(()=>{
  let live=ENV.extensions||{};
  const names={webcam:'摄像头',microphone:'麦克风',location:'定位'};
  const elapsed=since=>{
    const m=Math.floor(Math.max(0,Date.now()-Number(since))/60000);
    return !Number.isFinite(m)?'':m===0?'不足 1 分钟':m<60?m+' 分钟':Math.floor(m/60)+' 小时 '+m%60+' 分钟';
  };
  const views={
    privacy(data,p){
      const rows=(data.sensors||[]).filter(s=>Object.hasOwn(names,s.kind)&&p[s.kind]);
      return rows.map(s=>`<div class="ext-sensor"><i class="${s.kind} ${s.active?'active':''}"></i><b>${names[s.kind]}</b><div>${s.active?(s.apps||[]).map(a=>`<div><span>${esc(p.hideAppNames?'使用中':a.name||'使用中')}</span><small data-since="${Number(a.since)}">${elapsed(a.since)}</small></div>`).join('')||'使用中':'空闲'}</div></div>`).join('')||'未选择传感器';
    },
    notify(data,p){
      const items=data.items||[];
      const groups=new Map();
      for(const i of items){
        if(!groups.has(i.aumid))groups.set(i.aumid,[]);
        groups.get(i.aumid).push(i);
      }
      return `<div class="ext-summary"><span>${items.length} 条未读</span><button data-a="ext-clear" title="仅清空星叙中的聚合记录">清空本机列表</button></div>`+
        ([...groups.values()].map(list=>`<div class="ext-group"><b>${esc(list[0].app)}</b><small>${list.length}</small></div>${list.map(i=>`<button class="ext-msg" data-a="ext-open" data-app="${esc(i.aumid)}"><b>${esc([i.category,i.title].filter(Boolean).join(' · '))}</b><small>${esc(i.detail)}</small></button>`).join('')}`).join('')||`<p>${p.apps.length?'暂无新通知':'请在控制中心选择应用'}</p>`);
    }
  };
  function content(k,el,widget){
    const p=S.extensions[k],data=live[k];
    if(!p?.enabled)return '已关闭 · 可在控制中心重新开启';
    if(k==='privacy'&&data?.error&&data.sensors?.length)return '<small>'+esc(data.error)+'</small>'+views[k](data,p);
    if(data?.error)return esc(data.error)+(k==='notify'?'<p><button data-a="ext-settings">打开通知权限</button></p>':'');
    return views[k](data||{},p,el,widget);
  }
  function sync(){
    for(const el of L.querySelectorAll('[data-ext-card]')){
      const scroll=el.scrollTop;
      const html=content(el.dataset.extCard,el);
      if(el._html!==html){
        el._html=html;
        if(!views[el.dataset.extCard].patch?.(el,html))el.innerHTML=html;
        el.scrollTop=scroll;
      }
    }
  }
  function clock(){
    for(const el of L.querySelectorAll('[data-since]')){
      const text=elapsed(el.dataset.since);if(text!==el.textContent)el.textContent=text;
    }
  }
  X.on('extensions',next=>{live=next||{};sync()});
  L.addEventListener('click',async e=>{
    const el=e.target.closest('[data-a^="ext-"]');if(!el)return;
    const kind=el.closest('[data-ext-card]')?.dataset.extCard;if(!kind)return;
    const res=await X.extension(kind,el.dataset.a.slice(4),el.dataset.app);
    if(!res?.ok)toast(IC.warn,esc(res?.error||'操作未完成，请检查应用状态或系统权限'));
  });
  return {views,has:k=>Object.hasOwn(views,k),sync,clock,snapshot:()=>live,
    card:(k,head,widget)=>`<div class="in">${k==='ai_quota'?'':head}<div class="ext-card" data-ext-card="${k}" ${k==='ai_quota'?'':'data-a="extension"'}>${content(k,null,widget)}</div></div>`};
})();
