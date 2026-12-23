(()=>{
  const kind='ai_quota', fixed=new Map([['DeepSeek','https://api.deepseek.com/user/balance'],['OpenRouter','https://openrouter.ai/api/v1/credits']]);
  const providers=[...fixed.keys(),'OpenAI','Anthropic','SiliconFlow','Devin','兼容接口'];
  const sites=['Claude','WorkBuddy 国内版','WorkBuddy','CodeBuddy','Cursor','Grok','Kiro','Devin'];
  const gateway='请使用已获授权的只读余额网关，返回 balance 数值，可选 total 和 currency。不要填写组织管理员密钥。';
  const reset=c=>c.reset&&Number.isFinite(+new Date(c.reset))?' · '+new Date(c.reset).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})+' 重置':'';
  const codexInfo='由本机 Codex 官方客户端联网查询当前账号的订阅额度。星叙只接收用量窗口和重置时间，不读取对话或登录文件。';
  const claudeInfo='用已签名的 Claude Code 检查当前登录并运行内置 /usage。只显示订阅窗口，不保存会话。部分登录方式只报告本次会话消耗。';
  const agyInfo='通过 Google 官方 agy 联网查询。可能需要另行下载和登录，账号可能与桌面版不同。';
  const pageInfo='使用星叙独立的网页登录环境。登录状态会留在本机，移除监控只停止读取。只选官网用量页的百分比或积分，登录或页面布局变化可能需要重选。';
  const icon=(body,size=16)=>`<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  const clock=icon('<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',13);
  const reload=icon('<path d="M20 10a8 8 0 1 0-.8 6M20 4v6h-6"/>',17);
  const mark=icon('<path d="M3 17a9.5 9.5 0 1 1 18 0M12 14l4-5"/><circle cx="12" cy="14" r="1.4" fill="currentColor"/>',18);
  // Only use packaged app icons. Neither user labels nor endpoints become URLs.
  const brands=new Map([...providers,...sites,'Antigravity','Claude Code','Codex']
    .filter(n=>n!=='兼容接口').map(n=>[n,n.split(' ')[0].toLowerCase()]));
  function logo(name){
    const id=brands.get(name);
    if(!id)return `<span class="q-logo" aria-hidden="true">${mark}</span>`;
    const ext=id==='workbuddy'||id==='codebuddy'?'svg':'png';
    return `<span class="q-logo" data-icon="${id}"><img src="agent-${id}.${ext}" alt="" draggable="false"></span>`;
  }
  const size=bytes=>bytes>=1073741824?(bytes/1073741824).toFixed(2)+' GiB':(bytes/1048576).toFixed(2)+' MiB';
  async function confirmTool(){
    const dialog=ExtUI.modal('quotaGoogleConfirm','下载反重力查询工具？',
      '<p>仅反重力需要 Google 官方工具 agy。取消下载不影响其他平台。</p><div data-tool-size role="status">正在向 Google 核对下载量与可用空间…</div>'+
      '<small>Windows x64 版本通过 SHA-512 和 Google 签名校验后，保存在星叙配置目录的 QuotaTools 文件夹。不会修改 PATH 或自动登录。登录与缓存可能另占空间。</small>','确认下载');
    const accept=dialog.querySelector('[data-ext-confirm]'),detail=dialog.querySelector('[data-tool-size]');
    accept.disabled=true;
    let plan=null;
    const choice=ExtUI.wait(dialog);
    X.extension(kind,'agyPlan',{confirmed:true}).then(r=>{
      if(!dialog.open)return;
      if(!r?.ok||!Number.isSafeInteger(r.bytes)||r.bytes<=0){
        detail.textContent=(r?.error||'无法确认文件大小')+'。请检查网络后重试，未下载程序。';return
      }
      const enough=r.available==null||r.available>=r.bytes;
      const delta=r.bytes-r.previous;
      const pair=(a,b)=>`<div><span>${a}</span><b>${esc(b)}</b></div>`;
      detail.innerHTML=pair('Google agy','v'+r.version)+pair('下载量',size(r.bytes))+pair('保存后文件占用',size(r.bytes))+
        (r.previous?pair('将替换旧文件',size(r.previous))+pair('更新后净变化',(delta<0?'−':'+')+size(Math.abs(delta)))+pair('下载期间需额外可用',size(r.bytes)):'')+
        pair('所在磁盘可用',r.available==null?'未能读取':size(r.available))+
        (!enough?'<strong role="alert">磁盘空间不足，未开始下载。</strong>':'');
      if(enough){plan=r;accept.disabled=false;accept.textContent='下载 '+size(r.bytes)}
    }).catch(()=>{if(dialog.open)detail.textContent='未取得下载大小，未下载程序。'});
    if(!await choice){if(!plan)await X.extension(kind,'endPreview',{});return null}
    return plan;
  }
  const tools=[
    {id:'codex',name:'Codex',field:'codexAccount',hint:'通过官方客户端查询当前账号的订阅额度。'},
    {id:'claude',name:'Claude Code',field:'claudeAccount',hint:'通过 /usage 查询，部分账号仅返回会话消耗。'},
    {id:'workbuddy',name:'WorkBuddy',field:'workbuddyAccount',hint:'读取已打开的 WorkBuddy 设置页中的可用积分。页面关闭或未提供读数时无法更新。'},
    {id:'agy',name:'Antigravity',field:'agyAccount',hint:'仅通过 Google 官方 agy 查询，下载前可查看占用。'}
  ];
  const tabs=[
    ['local','本机工具',icon('<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>')],
    ['site','官网监控',icon('<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>')],
    ['api','API 余额',icon('<path d="M20 9V6H5a2 2 0 0 1-.5-4H17v4M3 4v14a2 2 0 0 0 2 2h15v-5"/><rect x="14" y="9" width="8" height="6" rx="2"/><path d="M17 12h.1"/>')]
  ];
  const download=icon('<path d="M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/>',15);
  const toggle=(p,field,name,label='监控')=>`<label class="aq-toggle">${label}<input type="checkbox" role="switch" aria-label="${name}" data-pref="${field}" ${p[field]?'checked':''} ${!p.enabled?'disabled':''}></label>`;
  function clientRow(p,{id,name,field,hint}){
    const agy=id==='agy',claude=id==='claude';
    const statusLine=claude&&p.enabled?`<div class="aq-statusline" id="aq-command" hidden>
      <small>开启本机探测，保存后重新打开设置。将下面的字段合并到 ~/.claude/settings.json，保留已有的 statusLine 命令。</small>
      <textarea class="tin" rows="5" aria-label="Claude 状态栏配置" data-claude-command readonly placeholder="需先开启本机探测"></textarea></div>`:'';
    return `<section class="aq-tool" data-tool="${id}">
      ${logo(name)}
      <div class="aq-tool-body">
        <div class="aq-line">
          <b>${name}</b><span data-install></span>
          ${toggle(p,field,'监控 '+name)}
        </div>
        <div class="aq-note" data-tool-hint>${hint}</div>
        ${p.enabled?`<div class="aq-buttons">
          ${agy?`<button type="button" class="btn sm aq-download" data-google="agyPrepare">${download}<span>查看下载大小</span></button>`:''}
          ${id!=='codex'&&id!=='workbuddy'?`<button type="button" class="btn sm" data-client-status="${id}">检测登录</button>`:''}
          ${agy?'<button type="button" class="btn sm" data-google="agyLogin">登录 Google</button>':''}
          <button type="button" class="btn sm" data-${id}-once>${reload}查询一次</button>
          ${claude?'<button type="button" class="aq-link" data-show-command aria-expanded="false" aria-controls="aq-command">状态栏接入</button>':''}
        </div><div data-${id}-result class="aq-report" role="status"></div>`:''}
        ${agy?`<label class="aq-island-group">灵动岛收起时
          <select class="tin" data-pref="agyIslandGroup" ${p.enabled?'':'disabled'}></select>
          <small>展开显示全部模型组。所选组不可用时，临时显示首个可用组。</small>
        </label>`:''}
        ${statusLine}
      </div>
    </section>`;
  }
  function installed(d,key,found){
    const row=d.querySelector('[data-tool="'+key+'"]'),pill=row.querySelector('[data-install]');
    pill.textContent=found?(key==='agy'?'已安装 agy':'已安装'):key==='agy'?'未安装 agy':'未找到';
    pill.dataset.found=String(found);
    if(key!=='agy'||!row.querySelector('[data-google]'))return;
    row.querySelector('[data-google="agyPrepare"] span').textContent=found?'查看更新大小':'查看下载大小';
    row.querySelector('[data-tool-hint]').textContent=found?'已找到官方工具，可单独登录 Google 账号。':'需要 Google 官方查询工具。下载可选，确认前会显示磁盘占用。';
    for(const b of row.querySelectorAll('[data-client-status],[data-google="agyLogin"],[data-agy-once]'))b.hidden=!found;
    const sw=row.querySelector('[data-pref="agyAccount"]');
    sw.disabled=!found&&!sw.checked;
    sw.title=sw.disabled?'安装 agy 后可开启监控':'';
  }
  function preview(d,p){
    const status=d.querySelector('[data-local-status]'),probe=d.querySelector('[data-pref="localProbe"]');
    const groups=d.querySelector('[data-pref="agyIslandGroup"]');
    const populateGroups=cards=>{
      const saved=groups.value||(!groups.options.length?p.agyIslandGroup:'')||'';
      const choices=new Set(['Gemini Models','Claude and GPT models']);
      for(const c of cards||[]){
        const match=c.label?.match(/^([a-zA-Z0-9 .()+/-]{1,35}) · (?:5 小时|每周)$/);
        if(match)choices.add(match[1]);
      }
      if(saved)choices.add(saved);
      groups.replaceChildren(new Option('自动（首个可用组）',''));
      for(const g of choices)groups.add(new Option(g==='Gemini Models'?'Gemini':g==='Claude and GPT models'?'Claude / GPT':g,g));
      groups.value=saved;
    };
    populateGroups([]);
    let localInfo=status.textContent;
    const describe=()=>{status.textContent=probe.checked===!!p.localProbe?localInfo:
      probe.checked?'保存后开始探测，重新打开设置可查看结果。':'保存后停止本机探测。'};
    probe.onchange=describe;
    const render=cards=>cards.map(c=>`<span class="aq-reading" title="${esc(c.name+reset(c))}">${esc(c.label||c.name)} <b>${esc(c.summary)}</b>${c.reset?`<span>${esc(reset(c).replace(/^ · /,''))}</span>`:''}</span>`).join('');
    if(p.enabled&&p.localProbe){
      X.extension(kind,'localStatus',{}).then(r=>{
        if(!d.open)return;
        if(!r?.ok){localInfo=r?.error||'无法读取本机状态';describe();return}
        const detected=[...(r.installed?['Codex']:[]),...(r.claude?['Claude Code']:[]),...r.tools.map(t=>t==='Antigravity'?'反重力桌面版':t),...(r.agy?['agy']:[])];
        localInfo=detected.length?'已发现 '+detected.join('、'):'未发现已支持的本机工具';
        describe();
        if(r.cards.length){
          const summary=d.querySelector('[data-offline]');
          summary.hidden=false;
          summary.querySelector('.aq-report').innerHTML=render(r.cards.map(c=>({...c,label:c.name})));
        }
        if(r.exe)d.querySelector('[data-claude-command]').value=JSON.stringify({statusLine:{type:'command',command:'"'+r.exe.replaceAll('\\','/')+'" --claude-statusline'}},null,2);
        installed(d,'codex',r.installed);
        installed(d,'claude',r.claude);
        installed(d,'agy',r.agy);
        installed(d,'workbuddy',r.tools.includes('WorkBuddy'));
      }).catch(()=>{localInfo='无法读取本机状态';describe()});
    }
    d.addEventListener('close',()=>X.extension(kind,'endPreview',{}),{once:true});
    const busy=on=>{for(const b of d.querySelectorAll('.aq-buttons button:not([data-show-command]),[data-pick-meter]'))b.disabled=on};
    for(const button of d.querySelectorAll('[data-client-status]'))button.onclick=async()=>{
      const client=button.dataset.clientStatus,out=d.querySelector('[data-'+client+'-result]');
      busy(true);out.textContent='正在检查本机登录…';
      try{
        const r=await X.extension(kind,'clientStatus',{client,confirmed:true});
        if(!d.open)return;
        out.textContent=!r?.ok?(r?.error||'登录状态暂不可用'):r.loggedIn?'已登录，可使用当前账号查询额度。':'官方客户端未登录。';
      }finally{busy(false)}
    };
    for(const button of d.querySelectorAll('[data-google]'))button.onclick=async()=>{
      const prepare=button.dataset.google==='agyPrepare',out=d.querySelector('[data-agy-result]');
      const plan=prepare?await confirmTool():null;
      if(prepare&&!plan)return;
      if(!prepare&&!await ExtUI.wait(ExtUI.modal('quotaGoogleConfirm','使用 Google 登录反重力？',
        '<p>星叙会调用已签名的 agy login。请在 Google 的浏览器页面完成授权，登录由官方 CLI 管理。星叙不接收你的密码或登录令牌。</p>','继续登录')))return;
      busy(true);
      out.textContent=prepare?'正在下载并校验 '+size(plan.bytes)+'…':'请在浏览器中完成 Google 登录…';
      try{
        const r=await X.extension(kind,button.dataset.google,{confirmed:true,plan});
        if(!d.open)return;
        if(prepare&&r?.ok){
          installed(d,'agy',true);
        }
        out.textContent=r?.ok?(prepare?'工具已就绪。已登录可直接查询。':'已登录，请点击「查询一次」。'):(r?.error||'操作未完成');
      }finally{busy(false)}
    };
    for(const key of ['codex','agy','claude','workbuddy']){
      const button=d.querySelector('[data-'+key+'-once]'),out=d.querySelector('[data-'+key+'-result]');
      if(!button)continue;
      const current=ExtUI.snapshot()[kind]?.cards?.filter(c=>key==='codex'?c.codex:
        key==='workbuddy'?c.agent==='WorkBuddy'&&c.source==='本机设置':key==='agy'?c.agent==='Antigravity'&&c.source==='官方 CLI':c.agent==='Claude Code'&&c.source==='客户端');
      if(current?.length)out.innerHTML=render(current);
      if(key==="agy")populateGroups(current);
      button.onclick=async()=>{
        busy(true);
        try{
          out.textContent='正在查询…';
          const r=await X.extension(kind,key+'Read',{confirmed:true});
          if(d.open&&key==="agy"&&r?.ok)populateGroups(r.cards);
          if(d.open)out.innerHTML=r?.ok?render(r.cards):esc(r?.error||'额度暂不可用');
        }finally{busy(false)}
      };
    }
    return busy;
  }
  function pageFields(d,p,busy){
    const q=s=>d.querySelector(s),list=q('[data-page-list]'),message=q('[data-pick-status]'),pick=q('[data-pick-meter]');
    p.pages??=[];
    const draw=()=>{
      list.innerHTML=!p.pages.length?'<p class="aq-note">暂无监控项目，选取后会显示在这里。</p>':p.pages.map((s,i)=>`<div class="ext-summary quota-binding"><span>${logo(s.site)}${esc(s.site)} · ${esc(s.label)}</span><button type="button" class="btn sm" data-unpick="${i}">移除</button></div>`).join('');
      for(const b of list.querySelectorAll('button'))b.onclick=()=>{p.pages.splice(+b.dataset.unpick,1);draw()};
    };
    draw();
    if(!p.enabled)return;
    const mode=q('[data-meter-mode]'),label=q('[data-meter-label]');
    mode.onchange=()=>{label.disabled=mode.value==='credits';label.value=label.disabled?'可用积分':'订阅额度'};
    pick.onclick=async()=>{
      const site=q('[data-meter-site]').value;
      const spec={site,mode:mode.value,label:label.value};
      const dialog=ExtUI.modal('quotaPageConfirm','打开 '+site+' 的官方网站？','<p>'+esc(pageInfo)+'</p><p>打开套餐或用量页面后，按住 Alt 单击目标数字。请确认选中的是'+({used:'已用百分比',left:'剩余百分比',credits:'剩余积分'})[spec.mode]+'。同平台、同周期的数字会替换原选择。</p>','打开官网');
      if(!await ExtUI.wait(dialog))return;
      busy(true);
      try{
        message.textContent='请在新窗口中按 Alt 单击额度数字，关闭窗口可取消。';
        const res=await X.extension(kind,'pagePick',{...spec,confirmed:true});
        if(!d.open)return;
        if(!res?.ok){message.textContent=res?.error||'选取失败';return}
        const old=p.pages.findIndex(s=>s.site===site&&s.label===spec.label);
        if(old<0&&p.pages.length>=16){message.textContent='最多添加 16 个额度数字';return}
        if(old<0)p.pages.push(res.spec);else p.pages[old]=res.spec;
        message.textContent=res.card.name+' · '+res.card.summary+'，保存后开始监控。';
        draw();
      }finally{busy(false)}
    };
  }
  const card=(c,p)=>{
    const active=p.enabled&&p.cards.some(v=>v.id===c.id);
    const saved=active&&ExtUI.snapshot()[kind]?.cards?.find(x=>x.id===c.id);
    return `<fieldset data-quota="${esc(c.id)}" class="aq-block">
    <div class="ext-summary"><b>服务商</b><button class="btn sm" type="button" data-remove>删除卡片</button></div>
    <select class="tin" aria-label="服务商" data-provider>${providers.map(name=>`<option ${name===c.provider?'selected':''}>${name}</option>`).join('')}</select>
    <label>余额接口<input class="tin" data-endpoint placeholder="https://example.com/balance" value="${esc(c.endpoint)}" spellcheck="false" autocomplete="off"></label>
    <small data-info></small>
    <div class="aq-numbers"><label>总额度（选填）<input class="tin" type="number" step="any" min="0" data-limit value="${Number(c.limit)||''}"></label>
    <label>低于此值提醒<input class="tin" type="number" step="any" min="0" placeholder="0 关闭" data-threshold value="${Number(c.threshold)||''}"></label></div>
    <div class="ext-options"><label><input type="checkbox" data-percent ${c.percent?'checked':''}>按剩余百分比提醒</label><label><input type="checkbox" data-pin ${c.pinned?'checked':''}>加入胶囊轮播</label></div>
    ${active?`<section data-auth><input class="tin" type="password" data-key maxlength="4096" autocomplete="new-password" placeholder="${saved?.bound?'已绑定 · 可换新密钥':'仅查询余额的低权限密钥'}">
    <div class="ext-options"><button type="button" class="btn sm" data-op="bind">保存密钥</button><button type="button" class="btn sm" data-op="test">测试连接</button><button type="button" class="btn sm" data-op="forget">清除密钥</button></div><small data-result role="status"></small></section>`:''}
    <small data-hint>请先启用组件并保存卡片，再次打开设置绑定密钥。</small></fieldset>`
  };
  function init(el,p){
    const q=s=>el.querySelector(s),id=el.dataset.quota,old=p.cards.find(x=>x.id===id);
    const update=()=>{
      const provider=q('[data-provider]').value,endpoint=q('[data-endpoint]');
      endpoint.readOnly=fixed.has(provider);
      if(endpoint.readOnly)endpoint.value=fixed.get(provider);
      q('[data-info]').textContent=endpoint.readOnly?(provider==='OpenRouter'?'仅使用可查询 credits 的受限密钥。':'将访问 DeepSeek 官方余额接口。'):gateway;
      const show=p.enabled&&old&&provider===old.provider&&endpoint.value===old.endpoint;
      if(q('[data-auth]'))q('[data-auth]').hidden=!show;
      q('[data-hint]').hidden=!!show;
      if(!show&&q('[data-key]'))q('[data-key]').value='';
    };
    update();
    q('[data-provider]').onchange=()=>{q('[data-endpoint]').value='';update()};
    q('[data-endpoint]').oninput=update;
    q('[data-remove]').onclick=()=>el.remove();
    for(const b of el.querySelectorAll('[data-op]'))b.onclick=async()=>{
      const op=b.dataset.op,input=q('[data-key]'),status=q('[data-result]');
      if(op==='bind'&&!input.value.trim()){status.textContent='请先输入密钥';return}
      if(op==='bind'){
        const confirm=ExtUI.modal('quotaConfirm','保存此密钥？','<p>仅用于 '+esc(old.endpoint)+'。请核对地址和密钥权限。密钥经 Windows DPAPI 加密，立即保存，取消外层设置不会撤销。</p>','确认保存');
        if(!await ExtUI.wait(confirm)){input.value='';return}
      }
      b.disabled=true;status.textContent='处理中…';
      try{
        const data={id,endpoint:old.endpoint};
        if(op==='bind')data.key=input.value.trim();
        input.value='';
        const promise=X.extension(kind,op,data);
        delete data.key;
        const res=await promise;
        status.textContent=res?.ok?({test:'查询成功',bind:'已加密保存',forget:'已清除密钥'})[op]:res?.error||'请先显示组件或启用灵动岛联动';
        if(res?.ok&&op!=='test')input.placeholder=op==='bind'?'已绑定 · 可换新密钥':'仅查询余额的低权限密钥';
      }finally{b.disabled=false}
    };
  }
  if(typeof ExtUI!=='undefined')ExtUI.definitions[kind]={
    alertKey:'aiQuotaAlerts',
    sensitive:(p,old)=>(p.workbuddyAccount&&!old.workbuddyAccount)||(p.localProbe&&!old.localProbe)||(p.codexAccount&&!old.codexAccount)||(p.agyAccount&&!old.agyAccount)||(p.claudeAccount&&!old.claudeAccount)||
      p.pages?.some(s=>!old.pages?.some(o=>JSON.stringify(o)===JSON.stringify(s)))||
      (p.refreshMinutes>0&&p.refreshMinutes!==old.refreshMinutes)||p.cards.some(c=>!old.cards.some(o=>o.id===c.id&&o.provider===c.provider&&o.endpoint===c.endpoint)),
    warning:p=>(p.workbuddyAccount?'仅通过 Windows 无障碍接口读取腾讯签名的 WorkBuddy 设置窗口显示的积分，不代为登录或操作窗口。':'')+(p.codexAccount?codexInfo+'组件开始运行时查询一次。':'')+(p.localProbe?'离线探测仅检查本机安装位置和 Codex、Claude Code 的统计摘要。':'')+
      (p.claudeAccount?claudeInfo:'')+(p.agyAccount?agyInfo:'')+(p.pages?.length?pageInfo+' 将访问 '+p.pages.map(x=>new URL(x.url).hostname).join('、')+'。':'')+
      (p.cards.length?'低权限余额密钥由 Windows DPAPI 保护，请求将发往 '+p.cards.map(x=>x.endpoint).join('、')+'。请确认地址可信。':'')+
      (p.refreshMinutes?'每 '+p.refreshMinutes+' 分钟刷新。':'可手动刷新。'),
    fields:p=>`<div role="tablist" class="aq-nav" aria-label="额度来源">
        ${tabs.map(([id,name,svg],i)=>`<button type="button" role="tab" id="aq-tab-${id}" aria-controls="aq-${id}" aria-selected="${!i}" tabindex="${i?-1:0}" data-aq-tab="${id}">${svg}${name}</button>`).join('')}
      </div>
      <div class="aq-body">
        <section id="aq-local" role="tabpanel" aria-labelledby="aq-tab-local">
          <div class="aq-probe">
            <div><b>本机探测</b><span data-local-status>${p.enabled?(p.localProbe?'正在检查本机工具…':'识别已安装的工具，读取本机用量摘要。'):'请先在桌面插件中开启 AI 额度。'}</span></div>
            ${toggle(p,'localProbe','本机探测','')}
          </div>
          <div class="aq-clients">${tools.map(t=>clientRow(p,t)).join('')}</div>
          <details data-offline hidden><summary>查看离线用量摘要</summary><div class="aq-report"></div></details>
        </section>
        <section id="aq-site" role="tabpanel" aria-labelledby="aq-tab-site" hidden>
          <div class="aq-block">
            <h4>添加官网用量</h4>
            <p class="aq-note">选择平台和额度类型，登录后打开用量页，按住 <kbd>Alt</kbd> 点击要监控的数字。</p>
            <div class="quota-fields">
              <label>平台<select class="tin" data-meter-site>${sites.map(s=>`<option>${s}</option>`).join('')}</select></label>
              <label>数值含义<select class="tin" data-meter-mode><option value="left">剩余百分比</option><option value="used">已用百分比</option><option value="credits">剩余积分</option></select></label>
              <label>额度周期<select class="tin" data-meter-label>${['订阅额度','5 小时','当前会话','每日','每周','每周 · Sonnet','每月','可用积分'].map(s=>`<option>${s}</option>`).join('')}</select></label>
            </div>
            <button class="btn sm" type="button" data-pick-meter ${p.enabled?'':'disabled'}>${tabs[1][2]}登录官网并选取数字</button>
            <div class="aq-report" data-pick-status role="status"></div>
          </div>
          <div class="aq-block"><h4>已监控的项目</h4><div data-page-list></div></div>
          <p class="aq-note">${p.enabled?'登录状态保留在星叙的独立浏览环境中。部分官网可能不支持内嵌登录。':'请先开启 AI 额度组件。'}</p>
        </section>
        <section id="aq-api" role="tabpanel" aria-labelledby="aq-tab-api" hidden>
          <div class="aq-line"><h4>余额与低额提醒</h4><button type="button" class="btn sm" data-new-quota>${icon('<path d="M12 5v14M5 12h14"/>')}添加服务商</button></div>
          <p class="aq-note">仅使用低权限查询密钥。更改接口或删除服务商后，原密钥将在保存设置时清除。</p>
          <div data-list>${p.cards.map(c=>card(c,p)).join('')}</div>
          <div class="aq-empty">${tabs[2][2]}<b>尚未添加余额账户</b><span>可接入 DeepSeek、OpenRouter 或自定义余额接口。</span></div>
        </section>
      </div><div data-invalid role="alert"></div>`,
    mount(d,p){
      d.classList.add('aq-settings');
      const q=s=>d.querySelector(s),tabButtons=[...d.querySelectorAll('[data-aq-tab]')];
      const tab=id=>{
        for(const button of tabButtons){
          const selected=button.dataset.aqTab===id;
          button.setAttribute('aria-selected',String(selected));
          button.tabIndex=selected?0:-1;
          q('#'+button.getAttribute('aria-controls')).hidden=!selected;
        }
        q('.aq-body').scrollTop=0;
      };
      tabButtons.forEach((b,i)=>{
        b.onclick=()=>tab(b.dataset.aqTab);
        b.onkeydown=e=>{
          const index={Home:0,End:tabButtons.length-1,ArrowRight:(i+1)%tabButtons.length,ArrowLeft:(i+tabButtons.length-1)%tabButtons.length}[e.key];
          if(index===undefined)return;
          e.preventDefault();tabButtons[index].click();tabButtons[index].focus();
        };
      });
      const title=q('h3');
      title.insertAdjacentHTML('afterbegin',`<span>${mark}</span>`);
      title.insertAdjacentHTML('beforeend',`<button type="button" class="aq-close" aria-label="关闭设置">${icon('<path d="M6 6l12 12M6 18 18 6"/>',18)}</button>`);
      q('.aq-close').onclick=()=>d.close();
      q('[data-ext-confirm]').textContent='保存设置';
      const common=[0,15,20,30,45,60];
      const minutes=Number(p.refreshMinutes)||0;
      q('.ext-actions').insertAdjacentHTML('afterbegin',`<div class="aq-frequency" title="显示组件或启用灵动岛联动后按此频率刷新。手动模式只在启动时自动查询一次。">${clock}<label for="aq-rate">刷新频率</label>
        <select id="aq-rate">${common.map(n=>`<option value="${n}">${n?'每 '+n+' 分钟':'手动刷新'}</option>`).join('')}<option value="custom">自定义</option></select>
        <label class="aq-custom"><input aria-label="刷新间隔，15 至 60 分钟" data-pref="refreshMinutes" type="number" min="15" max="60" step="1" value="${minutes}"> 分钟</label></div>`);
      const rate=q('#aq-rate'),custom=q('[data-pref="refreshMinutes"]');
      rate.value=common.includes(minutes)?String(minutes):'custom';
      q('.aq-custom').hidden=rate.value!=='custom';
      rate.onchange=()=>{
        const isCustom=rate.value==='custom';
        q('.aq-custom').hidden=!isCustom;
        if(!isCustom)custom.value=rate.value;
        else{if(!Number(custom.value))custom.value='15';custom.select();custom.focus()}
      };
      const show=q('[data-show-command]');
      if(show)show.onclick=()=>{
        const box=q('#aq-command');
        box.hidden=!box.hidden;show.setAttribute('aria-expanded',String(!box.hidden));
        if(!box.hidden)box.scrollIntoView({block:'nearest'});
      };
      const busy=preview(d,p);
      pageFields(d,p,busy);
      d.focus({preventScroll:true});
      const root=d.querySelector('[data-list]'),warn=d.querySelector('[data-invalid]');
      const invalid=(msg,el)=>{tab('api');warn.textContent=msg;el?.scrollIntoView({block:'nearest'});el?.focus({preventScroll:true})};
      d.addEventListener('input',()=>{warn.textContent=''});
      for(const el of root.children)init(el,p);
      d.querySelector('[data-new-quota]').onclick=()=>{
        if(root.children.length>=12){warn.textContent='最多添加 12 张卡片';return}
        root.insertAdjacentHTML('beforeend',card({id:[...crypto.getRandomValues(new Uint32Array(4))].map(n=>n.toString(16)).join('-'),provider:'DeepSeek',endpoint:fixed.get('DeepSeek')},p));
        init(root.lastElementChild,p);root.lastElementChild.scrollIntoView({block:"start"});root.lastElementChild.querySelector("[data-provider]").focus({preventScroll:true});
      };
      d.querySelector('[data-ext-confirm]').onclick=()=>{
        if(rate.value==='custom'&&(!custom.value||!custom.validity.valid)){warn.textContent='请输入 15 至 60 之间的整数分钟数';custom.focus();return}
        const cards=[];
        for(const el of root.children){
          const q=k=>el.querySelector('[data-'+k+']'),endpoint=q('endpoint').value.trim();
          try{
            const url=new URL(endpoint);
            if(!/^https:\/\/[a-z0-9.-]+\/[a-zA-Z0-9._/-]*$/.test(endpoint)||!url.hostname.split('.').every(l=>l.length>0&&l.length<=63&&!l.startsWith('-')&&!l.endsWith('-'))||!/[.][a-z]{2,}$/.test(url.hostname)||/[.](localhost|local|internal|home|lan|invalid)$/.test(url.hostname)||url.href!==endpoint||endpoint.length>240||url.pathname.split('/').some(s=>s.length>24||s.startsWith('sk-')))throw Error()
          }catch{return invalid('请填写完整的公网 HTTPS 地址，路径中不能包含密钥或查询参数',q('endpoint'))}
          if(q('key')?.value){return invalid('请先保存密钥或清空输入框',q('key'))}
          const c={id:el.dataset.quota,provider:q('provider').value,endpoint,limit:Number(q('limit').value),threshold:Number(q('threshold').value),percent:q('percent').checked,pinned:q('pin').checked};
          if(c.limit<0||c.threshold<0||(c.percent&&c.threshold>100)){return invalid('额度不能为负，百分比不能超过 100',c.limit<0?q('limit'):q('threshold'))}
          cards.push(c);
        }
        if(cards.filter(c=>c.pinned).length>2){return invalid('最多选择两张胶囊轮播卡片',root.querySelector('[data-pin]:checked'))}
        if(!p.enabled&&d.querySelector('[data-pref="localProbe"]').checked&&!p.localProbe){warn.textContent='请先启用 AI 额度组件，再开启本机探测';return}
        p.cards=cards;d.close('confirmed');
      };
    },
    read(d,p){p.refreshMinutes=Number(p.refreshMinutes)}
  };
  if(typeof ExtDesk==='undefined')return;
  const hm=d=>[d.getHours(),d.getMinutes()].map(n=>String(n).padStart(2,'0')).join(':');
  const when=(d,now)=>{
    const day=date=>Date.UTC(date.getFullYear(),date.getMonth(),date.getDate());
    const diff=(day(d)-day(now))/86400000;
    return (diff===0?'今天':diff===1?'明天':diff===-1?'昨天':diff>1&&diff<7?'周'+'日一二三四五六'[d.getDay()]:d.getMonth()+1+'月'+d.getDate()+'日')+' '+hm(d)
  };
  function meter(c,now,compact=false){
    const valid=Number.isFinite(c.used)&&c.used>=0&&c.used<=100;
    const left=valid?100-c.used:null;
    const pct=valid?(left>0&&left<.1?'<0.1':left<100&&left>99.9?'>99.9':String(+left.toFixed(1))):'';
    const label=c.label||(c.id?'可用余额':'订阅额度');
    const resetAt=c.reset?new Date(c.reset):null;
    const expired=resetAt&&+resetAt<=+now;
    const hint=c.error||(expired?'已到重置时间，请刷新':resetAt&&Number.isFinite(+resetAt)?when(resetAt,now)+' 重置':'');
    const amount=c.summary||(c.bound?'待查询':'待绑定');
    const value=valid&&!c.id?esc(pct)+'<small>%</small>':esc(amount);
    const title=[label,valid&&!c.id?'剩余 '+pct+'%':amount,hint].filter(Boolean).join(' · ');
    const model=compact&&label.match(/^(.+) · (5 小时|每周|每天|额度)$/);
    const caption=model?`<span class="q-model"><span>${esc(model[1])}</span> · ${model[2]==='5 小时'?'5h':model[2]}</span>`:`<span>${esc(label)}</span>`;
    return `<section title="${esc(title)}" class="q-meter${valid&&left<=20?' q-low':''}${!valid?' q-text':''}${expired||c.error?' q-stale':''}">
      <div class="q-row">${caption}<strong>${value}</strong></div>
      ${valid?`<div class="q-track" role="progressbar" aria-label="${esc(label)}剩余" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${left.toFixed(1)}"><i style="width:${left}%"></i></div>`:''}
      ${hint?`<div class="q-hint">${clock}${esc(hint)}</div>`:''}</section>`;
  }
  const layouts=['翻页','双平台','三平台'];
  const viewMode=w=>[2,3].includes(w?.quotaLayout)?w.quotaLayout:1;
  const owner=el=>el&&findW(el.closest('.wg').dataset.id);
  function lastUpdate(cards,now){
    const stamp=Math.max(0,...cards.map(c=>c.updated||0));
    return stamp?when(new Date(stamp),now).replace(/^今天 /,'')+' 更新':'';
  }
  function overview(groups,w,mode,now){
    // Keep selected platforms stable across refreshes. Offline activity is not a quota.
    const order=Array.isArray(w.quotaOrder)?w.quotaOrder.slice(0,3):[];
    const all=[...groups.values()];
    const sorted=[...new Set([...order.map(k=>groups.get(k)).filter(Boolean),
      ...['Codex','Antigravity','Claude Code'].map(k=>groups.get(k)).filter(Boolean),...all])];
    const active=sorted.filter(g=>g.cards.some(c=>c.label!=='历史统计')||order.includes(g.key));
    const shown=[...new Set([...active,...sorted])].slice(0,mode);
    const rows=shown.map(({name,key,cards},i)=>{
      const meters=cards.filter(c=>c.label!=='历史统计');
      const visible=meters.length?meters:cards;
      const updated=lastUpdate(visible,now);
      const info=[meters.some(c=>Number.isFinite(c.used)&&!c.id)?'剩余':'',updated].filter(Boolean).join(' · ');
      const pick=`<select data-a="quota-pick" data-q-slot="${i}" aria-label="第 ${i+1} 个平台">${all.map(g=>
        `<option value="${esc(g.key)}" ${g.key===key?'selected':''}>${esc(g.name)}${g.cards[0].id?' · API':''}</option>`).join('')}</select>`;
      return `<section class="q-summary" data-q-key="${esc(key)}">
        <div class="q-title"><label class="q-picker" title="选择显示的平台">${logo(name)}<b>${esc(name)}</b>${icon('<path d="m6 9 6 6 6-6"/>',14)}${pick}</label>
          <time>${esc(info)}</time></div>
        <div class="q-grid${visible.length>2?' q-dense':''}">${visible.map(c=>meter(c,now,true)).join('')}</div>
      </section>`;
    });
    return `<div class="q-overview q-count-${shown.length}">${rows.join('')}</div>`;
  }
  ExtDesk.views[kind]=(data,p,el,widget)=>{
    const groups=new Map();
    for(const c of data.cards||[]){
      const name=c.agent||c.name, key=c.id?'api:'+c.id:name;
      if(!groups.has(key))groups.set(key,{key,name,cards:[]});
      groups.get(key).cards.push(c);
    }
    const all=[...groups.values()],group=groups.get(el?.dataset.group)||all.find(g=>g.name==='Codex')||all[0];
    const w=widget||owner(el),mode=viewMode(w);
    const now=new Date(),cards=group?.cards||[],name=group?.name||'';
    const updated=lastUpdate(cards,now);
    const waiting=el?.dataset.wait==='1';
    const modes=layouts.map((text,i)=>`<button type="button" data-q-mode="${i+1}" aria-pressed="${i+1===mode}" title="${i?'同时显示最多 '+(i+1)+' 个平台':'逐个平台翻页'}">${text}</button>`).join('');
    const head=`<div class="q-head">${mark}<b>AI 额度</b><div class="q-modes" role="group" aria-label="显示模式">${modes}</div><button type="button" data-q-refresh title="刷新额度" aria-label="${waiting?'正在更新':'刷新额度'}" ${waiting?'disabled':''}>${reload}</button></div>`;
    if(!group)return head+'<div class="q-empty">在控制中心的「AI 额度」设置里<br>添加本机工具或官网用量页</div>';
    if(mode>1&&all.length>1)return head+overview(groups,w,mode,now);
    const idx=all.indexOf(group);
    const nav=all.length>1?`<div class="q-nav"><button title="上一个平台" data-q-group="${esc(all[(idx+all.length-1)%all.length].key)}">${icon('<path d="m14 6-6 6 6 6"/>')}</button><span>${idx+1} / ${all.length}</span><button title="下一个平台" data-q-group="${esc(all[(idx+1)%all.length].key)}">${icon('<path d="m10 6 6 6-6 6"/>')}</button></div>`:'';
    const source=cards[0].source||(cards[0].id?'API 余额':'');
    const subtitle=[source,cards.some(c=>Number.isFinite(c.used)&&!c.id)?'剩余额度':''].filter(Boolean).join(' · ');
    return head+`<div class="q-agent">${logo(name)}
      <div class="q-name"><strong>${esc(name)}</strong><small>${esc(subtitle)}</small></div>${nav}</div>
      ${updated||waiting?`<time class="q-updated">${esc(waiting?'正在更新':updated)}</time>`:''}
      <div class="q-meters${cards.length>2?' q-many':''}${source==='官方 CLI'&&cards.length===4?' q-models':''}">${cards.map(c=>meter(c,now)).join('')}</div>`;
  };
  L.addEventListener('change',e=>{
    const picker=e.target.closest('[data-q-slot]'),el=picker?.closest('[data-ext-card="ai_quota"]');
    if(!el)return;
    const w=owner(el),slot=Number(picker.dataset.qSlot);
    const keys=Array.from(el.querySelectorAll('[data-q-key]'),row=>row.dataset.qKey);
    const other=keys.indexOf(picker.value);
    if(other>=0)keys[other]=keys[slot];
    keys[slot]=picker.value;
    const previous=Array.isArray(w.quotaOrder)?w.quotaOrder:[];
    w.quotaOrder=[...new Set([...keys,...previous])].slice(0,3);
    ExtDesk.sync();save();
  });
  L.addEventListener('click',async e=>{
    const button=e.target.closest('[data-q-group],[data-q-refresh],[data-q-mode]'),el=button?.closest('[data-ext-card="ai_quota"]');
    if(!el)return;
    if(button.dataset.qMode){
      const w=owner(el),mode=+button.dataset.qMode;
      if(mode===viewMode(w))return;
      w.quotaLayout=mode;
      el.scrollTop=0;ExtDesk.sync();save();return
    }
    if(button.dataset.qGroup){
      el.dataset.group=button.dataset.qGroup;ExtDesk.sync();return
    }
    if(el.dataset.wait==='1')return;
    el.dataset.wait='1';ExtDesk.sync();
    try{
      const r=await X.extension(kind,'refresh');
      if(!r?.ok)toast(IC.warn,esc(r?.error||'暂时无法刷新额度'));
    }finally{delete el.dataset.wait;ExtDesk.sync()}
  });
})();
