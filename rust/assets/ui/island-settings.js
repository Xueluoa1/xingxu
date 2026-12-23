const capsuleNames={music:'音乐律动',fps:'游戏 FPS',system:'网速负载',battery:'外设电量',weather:'天气时间'};
const mailHostHints={
  'qq.com':'imap.qq.com','foxmail.com':'imap.qq.com','vip.qq.com':'imap.qq.com','exmail.qq.com':'imap.exmail.qq.com',
  '163.com':'imap.163.com','126.com':'imap.126.com','yeah.net':'imap.yeah.net','188.com':'imap.188.com',
  'gmail.com':'imap.gmail.com','googlemail.com':'imap.gmail.com',
  'outlook.com':'outlook.office365.com','hotmail.com':'outlook.office365.com','live.com':'outlook.office365.com','msn.com':'outlook.office365.com',
  'icloud.com':'imap.mail.me.com','me.com':'imap.mail.me.com','mac.com':'imap.mail.me.com',
  'aliyun.com':'imap.aliyun.com','sina.com':'imap.sina.com','sina.cn':'imap.sina.com','sohu.com':'imap.sohu.com',
  '139.com':'imap.139.com','189.cn':'imap.189.cn','wo.cn':'imap.wo.cn','2925.com':'imap.2925.com'
};
let islandStatus={};

function mailboxStatusMap(){
  const map=new Map();
  for(const item of islandStatus?.mailboxes||[])map.set(item.id,item);
  return map;
}
function formatMailStatus(m,st){
  if(!m.enabled)return {cls:'paused',text:'已暂停'};
  if(st?.state==='error')return {cls:'error',text:st.detail||'连接异常'};
  if(!S.on.island)return {cls:'idle',text:'开启灵动岛后自动待命'};
  if(!S.island.otpAlerts)return {cls:'idle',text:'未启用提醒'};
  if(st?.state==='ready')return {cls:'ready',text:st.detail||'实时待命中'};
  if(st?.state==='connecting'||st?.state==='retrying')return {cls:'connecting',text:st.detail||'正在连接…'};
  return {cls:'idle',text:st?.detail||'待命'};
}
function paintMailStatuses(){
  const map=mailboxStatusMap();
  document.querySelectorAll('[data-mb-row]').forEach(row=>{
    const id=row.dataset.mbRow,m=S.island.mailboxes.find(x=>x.id===id);
    if(!m)return;
    const {cls,text}=formatMailStatus(m,map.get(id));
    const dot=row.querySelector('.mb-dot'),label=row.querySelector('.mb-st');
    if(dot)dot.className='mb-dot '+cls;
    if(label){label.textContent=text;label.title=text;}
  });
}
function paintIslandStatus(p){
  islandStatus=p||{};
  paintMailStatuses();
  const el=$('#islandStatus');if(!el)return;
  el.textContent=!S.on.island?'灵动岛已关闭':p?.online?'实时联动中':p?.collecting?'星叙按需静默采集中':p?.canCollect?'星叙按需采集 · 待命':p?.installed?'离线缓存':'未检测到监视器';
  const btn=k=>document.querySelector('[data-island="'+k+'"]');
  const step=p?.coach||0,coach=$('#ccCoach');
  if(coach){coach.hidden=!step;coach.querySelector('span').textContent=step+'/4 · '+(['','展开灵动岛','切换分页或滚轮调音量','按 Alt 拖动位置','右键菜单或点击收起'][step]||'');}
  if(btn('refresh'))btn('refresh').disabled=!S.on.island||!(p?.canCollect||p?.online)||p.collecting;
  if(btn('monitor'))btn('monitor').disabled=!S.on.island||!p?.installed;
}
X.onIslandStatus(paintIslandStatus);X.on('coachDone',()=>toast(IC.check,'引导完成 ✓'));

function mailGuidePopover(){
  return '<span class="mail-help" tabindex="0" aria-label="查看邮箱授权码获取与绑定方法"><i class="mail-q">?</i><span>绑定方法</span>'+
    '<div class="mail-tip" role="tooltip">'+
      '<b>如何获取邮箱客户端授权码？</b>'+
      '<p>邮箱需使用<b>客户端授权码 / 应用专用密码</b>（非网页登录密码），星叙仅以只读方式检测新邮件，不会改动未读状态：</p>'+
      '<ul>'+
        '<li><b>QQ 邮箱 / Foxmail</b>：网页版「设置 → 账号」下滑至 <code>POP3/IMAP/SMTP</code>，开启 <b>IMAP/SMTP 服务</b> 后点击「生成授权码」（16 位字母），自动匹配 <code>imap.qq.com:993</code>。</li>'+
        '<li><b>网易 163 / 126 / yeah</b>：网页版「设置 → POP3/SMTP/IMAP」开启 <b>IMAP/SMTP 服务</b>，新增客户端授权密码，自动匹配 <code>imap.163.com:993</code> 等。</li>'+
        '<li><b>Gmail / Outlook / iCloud</b>：开启两步验证后在账号安全设置中生成「应用专用密码」。</li>'+
        '<li><b>企业邮 / 自定义域名</b>：在绑定窗口展开「自定义 IMAP 服务器」，填写服务器域名与 SSL 端口（通常为 <code>993</code>）。</li>'+
      '</ul>'+
    '</div></span>';
}

function renderMailboxSection(s){
  if(!s.otpAlerts)return '';
  const map=mailboxStatusMap();
  const list=s.mailboxes||[];
  const rows=list.length?list.map(m=>{
    const {cls,text}=formatMailStatus(m,map.get(m.id));
    return '<div class="mb-row" data-mb-row="'+esc(m.id)+'">'+
      '<span class="mb-dot '+cls+'"></span>'+
      '<div class="mb-info"><b>'+esc(m.email)+'</b><small>'+esc(m.host)+':'+m.port+' · <span class="mb-st" title="'+esc(text)+'">'+esc(text)+'</span></small></div>'+
      '<div class="mb-actions">'+
        '<div class="sw '+(m.enabled?'on':'')+'" data-mb-toggle="'+esc(m.id)+'" title="'+(m.enabled?'点击暂停此邮箱':'点击启用此邮箱')+'"></div>'+
        '<button class="btn sm" data-mb-test="'+esc(m.id)+'">测试连接</button>'+
        '<button class="btn sm dan" data-mb-del="'+esc(m.id)+'">移除</button>'+
      '</div></div>';
  }).join(''):'<div class="mb-empty">暂未绑定邮箱，点击上方「＋ 绑定邮箱」添加后即可在新验证码邮件到达时自动上岛提醒。</div>';
  return '<div class="mb-box">'+
    '<div class="mb-head">'+
      '<span class="muted">已绑定 '+list.length+' / 8 个邮箱 · 授权码仅经系统 DPAPI 加密存于本机</span>'+
      '<div class="mb-tools">'+mailGuidePopover()+
        '<button class="btn sm pri" data-island="mailAdd"'+(list.length>=8?' disabled':'')+'><i class="i">&#xE710;</i> 绑定邮箱</button>'+
      '</div>'+
    '</div>'+rows+'</div>';
}

function pageIsland(){
  const s=S.island,p=s.preset||S.preset;
  const row=(name,ctl,sub='')=>set('',name,sub,ctl),btn=(k,label)=>'<button class="btn sm" data-island="'+k+'">'+label+'</button>';
  const toggle=(name,k,sub='')=>row(name,sw('island.'+k,s[k]),sub);
  const slider=(name,k,min,max,unit,val=s[k],extra='')=>row(name,rng('island.'+k,val,min,max,unit)+extra);
  const segment=(name,k,labels,sub)=>row(name,seg('island.'+k,labels,s[k]),sub);
  const checks=Object.entries(capsuleNames).map(([k,n])=>{
    const on=s.contents.includes(k);return '<button class="chk '+(on?'on':'')+'" aria-pressed="'+on+'" data-imode="'+k+'"><i class="i">'+(on?IC.check:'')+'</i>'+n+'</button>';
  }).join('')+'<button class="chk '+(s.aiQuotaAlerts?'on':'')+'" aria-pressed="'+!!s.aiQuotaAlerts+'" data-ext-alert="ai_quota"><i class="i">'+(s.aiQuotaAlerts?IC.check:'')+'</i>AI 额度</button>';
  queueMicrotask(()=>{paintIslandStatus(islandStatus);X.island('status').then(paintIslandStatus);});
  const tabs={place:'位置与交互',look:'外观',contents:'胶囊内容',alerts:'提醒',tools:'工具',performance:'性能'};
  return '<div class="cc-heading"><h2>灵动岛</h2><div class="sp"></div>'+namedSw('on.island',S.on.island,'启用灵动岛')+'</div>'+
    CCPreview.island()+ccTabs(tabs,section||'place')+
    '<div class="card" id="ccCoach" hidden><span></span> '+btn('skipCoach','跳过')+'</div>'+
    panelStart('place','place')+
    (!s.tutorialDone?'<div class="card">'+row('第一次使用灵动岛？',btn('coach','开始实操')+btn('dismissCoach','关闭'),'跟着屏幕边缘的提示，体验四个手势。')+'</div>':'')+
    '<div class="card">'+
    row('显示在',sel('island.display',[['follow','跟随桌面插件所在屏'],...ENV.displays.map(d=>[d.id,esc(dispName(d))])],s.display))+
    segment('吸附边缘','edge',{top:'顶部',left:'左侧',right:'右侧'})+
    slider('边缘位置偏移','offset',-45,45,'%',s.offset,btn('center','居中'))+
    slider('距屏幕边缘间距','gap',0,24,' px')+'</div>'+
    '<div class="card">'+
    segment('展开触发方式','trigger',{hover:'悬停展开',click:'单击展开',double:'双击展开'},
      s.form!=='strip'?'勾选多项轮换内容后，顶部点最右侧五分之一、侧边点最下端五分之一切换信息，其余区域按所选手势展开。':'')+
    (s.trigger==='hover'?slider('悬停展开延迟','delay',100,800,' ms'):'')+
    segment('全屏游戏 / 视频时','fullscreen',{hide:'自动隐藏',mini:'仅保留迷你态',show:'保持显示'})+'</div>'+
    '<div class="cc-bottom">'+btn('coach','开始 30 秒实操引导')+btn('reset','恢复灵动岛默认设置')+'</div></section>'+
    panelStart('look')+'<div class="card">'+segment('收起态形态','form',{capsule:'居中胶囊',strip:'呼吸条',notch:'贴边刘海',split:'双端胶囊'})+
    row('展开风格',sel('island.style',[['workbench','工作台'],['glow','曜石光带'],['pixel','像素萌宠'],['terminal','极客终端'],['vinyl','纯粹黑胶']],s.style))+
    (s.form==='strip'?slider('呼吸条粗细','thickness',3,8,' px'):'')+
    '</div>'+
    '<h3>外观与样式</h3><div class="card">'+row('样式预设',btn('global',s.preset?'跟随全局样式预设':'✓ 跟随全局样式预设'))+
    presetCards('island',p)+slider('背景不透明度','op',20,100,'%')+slider('整体缩放比例','scale',80,135,'%')+
    row('强调色',col('island.ac',s.ac||PRESET_AC[p])+btn('ac','跟随预设'))+
    row('自定义背景色',col('island.bg',s.bg||PRESET_BASE[p])+btn('bg','使用预设'))+
    slider('展开面板圆角','r',10,34,' px',s.r??PRESET_R[p]??22,btn('r','默认'))+row('字体',sel('island.font',FONTS,s.font))+'</div>'+
    '<h3>动态贴纸工坊</h3><div class="card">'+row('动态贴纸',btn('sticker-import','导入图片…'),'GIF、WebP、PNG、JPG、APNG、SVG · 每张最多 12 MB')+
    '<div class="sticker-grid">'+[...Object.entries(stickerNames),...s.customStickers.map(i=>[i.id,i.name])].map(([id,name])=>
      '<div><button data-sticker="'+esc(id)+'" aria-pressed="'+(id===s.sticker)+'">'+(stickerArt(id,s.customStickers)||'—')+'<small>'+esc(name)+'</small></button>'+
      (id.startsWith('custom_')?'<button data-island="sticker-remove" data-id="'+esc(id)+'" aria-label="删除贴纸 '+esc(name)+'">×</button>':'')+'</div>').join('')+'</div>'+
    toggle('所有风格显示端头贴纸','stickerGlobal')+toggle('像素锐化','stickerPixelated')+slider('贴纸缩放','stickerScale',80,130,'%')+
    '</div></section>'+
    panelStart('contents')+'<div class="card">'+row('胶囊轮换内容',checks)+
    row('AI 额度双环','<button class="btn sm" data-ext-settings="ai_quota">监控设置 ›</button>','仅显示已开启监控的平台。单平台直接显示百分比，多平台并排显示，悬停查看明细。外圈为 5 小时，内圈为每周。')+
    toggle('自动轮播','autoCycle','收起时按顺序显示勾选的内容。展开灵动岛或出现提醒时暂停。')+
    slider('每项停留时间','cycleSeconds',2,60,' 秒')+
    toggle('启用音乐与歌词','music')+toggle('播放音乐时优先显示音乐胶囊','autoMusic')+toggle('运行游戏时优先显示 FPS 胶囊','autoFps')+
    toggle('跟随当前专辑封面色','coverColor')+'</div></section>'+
    panelStart('alerts')+'<div class="card">'+row('组件联动','<button class="btn sm" data-goto="components">管理组件与联动 ›</button>','AI 额度、系统通知等 5 个组件的上岛提醒')+
    toggle('音量、麦克风与锁定键提醒','osdAlerts')+
    toggle('切歌自动弹卡','trackAlerts')+toggle('外设电量提醒','alerts','仅在低电量、设备连接或休眠唤醒时提醒')+toggle('番茄专注完成弹窗','timerAlerts')+
    '</div><h3>邮箱验证码</h3><div class="card">'+
    toggle('邮箱验证码上岛提醒','otpAlerts','绑定个人邮箱后，新验证码会在灵动岛显示，点击即可复制。')+
    renderMailboxSection(s)+
    '</div></section>'+
    panelStart('tools')+'<div class="card">'+
    row('外设监视器',btn('refresh','立即刷新电量')+btn('monitor','打开外设监视器'),'<span id="islandStatus"></span>')+'</div>'+
    '<h3>剪贴板</h3><div class="card">'+
    toggle('收录剪贴板图片与文字','clipboardEnabled','会话内最多保留 12 张图片和 30 条文字')+toggle('外部复制结果提醒','clipboardAlerts')+
    row('剪贴板记录',btn('clips-clear','清空剪贴板'),'同时清空星叙记录与 Windows 当前剪贴板')+
    '</div><h3>文件中转站</h3><div class="card">'+
    toggle('成功投递后移出中转站','shelfAutoRemove')+
    row('中转站暂存',btn('clear','清空中转站暂存（'+s.shelf.length+' 项）'))+'</div></section>'+
    panelStart('performance')+'<div class="card">'+
    segment('渲染方式','renderer',{native:'原生 GPU',webview:'WebView2'},'顶部胶囊和刘海支持原生渲染。侧边、细条、分体、部分贴纸和复杂面板使用 WebView2。')+
    row('动画帧率',seg('island.fpsCap',{auto:'跟随屏幕',30:'30',60:'60',120:'120',165:'165'},String(s.fpsCap)),'原生动画帧率上限，单位 Hz。静止时停止动画。')+
    slider('液态融合强度','liquidFusion',0,100,'%')+
    '</div></section>';
}

function ensureMailModal(){
  let host=$('#mailModal');
  if(!host){
    host=document.createElement('div');
    host.id='mailModal';
    host.className='cc-modal';
    host.hidden=true;
    $('#cc').append(host);
    host.addEventListener('click',e=>{if(e.target===host&&!host.dataset.busy)closeMailModal();});
  }
  return host;
}
function closeMailModal(){
  const host=$('#mailModal');
  if(!host)return;
  host.hidden=true;delete host.dataset.busy;host.replaceChildren();
}

function openOtpSafetyModal(){
  const host=ensureMailModal();
  host.innerHTML='<div class="cc-dialog" role="dialog" aria-modal="true" aria-labelledby="otpSafeTitle">'+
    '<div class="cc-dhead"><i class="i">&#xE72E;</i><b id="otpSafeTitle">开启邮箱验证码上岛安全提醒</b></div>'+
    '<div class="cc-dbody">'+
      '<div class="safe-item"><b>1. 只读连接与本地隐私保护</b><p>仅支持邮箱渠道，通过加密 <code>IMAP/TLS (993)</code> 以只读模式（<code>EXAMINE INBOX</code> + <code>BODY.PEEK</code>）检查连接建立后新收到的邮件，<b>不会更改未读状态</b>。授权码经 Windows <code>DPAPI</code> 加密后仅保存在本机，邮件内容仅在内存瞬时提取验证码后立即销毁，不落盘、不外发。</p></div>'+
      '<div class="safe-item"><b>2. 杀毒软件与防火墙误报提醒</b><p>首次连接邮箱 <code>993</code> 端口或点击复制写入剪贴板时，部分安全软件（如 360、火绒、电脑管家）或防火墙可能弹出联网/拦截提示，属于正常收信行为，如遇误报请选择<b>「允许 / 信任放行」</b>。</p></div>'+
      '<div class="safe-item"><b>3. 投屏、录屏与直播防泄露</b><p>灵动岛位于桌面最顶层，在进行会议屏幕共享、投屏、直播或录屏时，建议暂时关闭此开关，避免登录验证码意外入镜。</p></div>'+
    '</div>'+
    '<div class="cc-dfoot">'+
      '<button class="btn" type="button" id="otpSafeCancel">取消</button>'+
      '<button class="btn pri" type="button" id="otpSafeConfirm">已知晓并开启</button>'+
    '</div></div>';
  host.hidden=false;
  $('#otpSafeCancel').onclick=closeMailModal;
  $('#otpSafeConfirm').onclick=()=>{
    closeMailModal();
    applyKey('island.otpAlerts',true);
    renderPage();
    toast(IC.check,'已开启邮箱验证码提醒，请点击「＋ 绑定邮箱」添加账号');
  };
  $('#otpSafeConfirm').focus();
}

function openMailBindModal(){
  const host=ensureMailModal();
  host.innerHTML='<form class="cc-dialog" id="mbForm" role="dialog" aria-modal="true" aria-labelledby="mbBindTitle">'+
    '<div class="cc-dhead"><i class="i">&#xE715;</i><b id="mbBindTitle">绑定邮箱账号（只读 IMAP/TLS）</b><div class="sp"></div>'+mailGuidePopover()+'</div>'+
    '<div class="cc-dbody">'+
      '<label class="mb-field"><span>邮箱地址</span>'+
        '<input class="tin mb-in" id="mbEmail" type="email" required maxlength="128" autocomplete="off" spellcheck="false" placeholder="例如 name@qq.com / @163.com / @gmail.com">'+
        '<small id="mbServerHint" class="muted">输入邮箱后自动匹配常见 IMAP 服务器</small>'+
      '</label>'+
      '<label class="mb-field"><span>客户端授权码 / 应用专用密码</span>'+
        '<div class="mb-pwd"><input class="tin mb-in" id="mbSecret" type="password" required maxlength="256" autocomplete="new-password" spellcheck="false" placeholder="填写开启 IMAP 后生成的授权码（非登录密码）">'+
        '<button class="btn sm" type="button" id="mbEye" title="显示或隐藏授权码"><i class="i">'+IC.eye+'</i></button></div>'+
      '</label>'+
      '<details class="mb-adv" id="mbAdv"><summary>自定义 IMAP 服务器（企业邮箱或自建域名可选填）</summary>'+
        '<div class="mb-adv-grid">'+
          '<label class="mb-field"><span>IMAP 服务器地址</span><input class="tin mb-in" id="mbHost" maxlength="128" autocomplete="off" spellcheck="false" placeholder="如 imap.exmail.qq.com"></label>'+
          '<label class="mb-field"><span>SSL 端口</span><input class="tin mb-in" id="mbPort" type="number" min="1" max="65535" value="993"></label>'+
        '</div>'+
      '</details>'+
      '<div id="mbMsg" class="mb-msg" hidden></div>'+
    '</div>'+
    '<div class="cc-dfoot">'+
      '<button class="btn" type="button" id="mbCancel">取消</button>'+
      '<button class="btn pri" type="submit" id="mbSubmit">验证并绑定</button>'+
    '</div></form>';
  host.hidden=false;
  const emailEl=$('#mbEmail'),secEl=$('#mbSecret'),hostEl=$('#mbHost'),portEl=$('#mbPort'),hintEl=$('#mbServerHint'),advEl=$('#mbAdv'),msgEl=$('#mbMsg'),subEl=$('#mbSubmit');
  emailEl.addEventListener('input',()=>{
    const v=emailEl.value.trim().toLowerCase(),at=v.indexOf('@');
    if(at<0||at===v.length-1){hintEl.textContent='输入邮箱后自动匹配常见 IMAP 服务器';return;}
    const domain=v.slice(at+1),matched=mailHostHints[domain];
    if(matched){hintEl.textContent='已自动匹配服务器：'+matched+' : 993 (SSL/TLS)';}
    else if(domain.includes('.')){hintEl.textContent='未识别常见后缀，请在下方填写该邮箱的 IMAP 服务器域名';advEl.open=true;}
  });
  $('#mbEye').onclick=()=>{
    const show=secEl.type==='password';
    secEl.type=show?'text':'password';
    $('#mbEye').innerHTML='<i class="i">'+(show?IC.eyeOff:IC.eye)+'</i>';
  };
  $('#mbCancel').onclick=()=>{if(!host.dataset.busy)closeMailModal();};
  $('#mbForm').onsubmit=async e=>{
    e.preventDefault();
    if(host.dataset.busy)return;
    const email=emailEl.value.trim();
    const domain=email.toLowerCase().split('@')[1]||'';
    const rawSec=secEl.value.trim();
    const stripSpaces=/^(?:qq\.com|foxmail\.com|vip\.qq\.com|gmail\.com|googlemail\.com|icloud\.com|me\.com|163\.com|126\.com|yeah\.net)$/.test(domain);
    const secret=stripSpaces?rawSec.replace(/\s+/g,''):rawSec;
    const customHost=hostEl.value.trim();
    const customPort=portEl.value.trim()?Number(portEl.value.trim()):993;
    msgEl.hidden=false;msgEl.className='mb-msg wait';msgEl.textContent='正在通过 TLS 只读连接验证邮箱与授权码…';
    host.dataset.busy='1';subEl.disabled=true;$('#mbCancel').disabled=true;
    try{
      const res=await X.island('mail-bind',{email,secret,host:customHost,port:customPort});
      if(!res?.ok){
        msgEl.className='mb-msg err';msgEl.textContent=res?.error||'验证未通过，请检查邮箱地址与授权码';
        return;
      }
      S=X.getState();
      closeMailModal();
      renderPage();
      toast(IC.check,(res.updated?'已更新邮箱绑定：':'已成功绑定邮箱：')+esc(res.email));
    }finally{
      if(!host.hidden){delete host.dataset.busy;subEl.disabled=false;$('#mbCancel').disabled=false;}
    }
  };
  emailEl.focus();
}

async function islandSettingAction(button){
  const key=button.dataset.island;
  if(key==='sticker-import'||key==='sticker-remove'){
    const result=await X.island(key,button.dataset.id);
    if(result){S=X.getState();renderPage();toast(IC.check,key==='sticker-import'?esc(result):'已移除贴纸');}
    return;
  }
  if(key==='clips-clear'){if(await X.island(key))toast(IC.check,'已清空剪贴板');else toast(IC.warn,'系统剪贴板清空失败');return;}
  if(key==='mailAdd'){openMailBindModal();return;}
  if(key==='coach'){if(!await X.island('coach-start'))toast(IC.warn,'当前已有引导或灵动岛正忙');return;}
  if(key==='skipCoach'){await X.island('coach-skip');return;}
  if(key==='dismissCoach'){applyKey('island.tutorialDone',true);renderPage();return;}
  if(key==='clear'){await removeWithUndo('shelf',{},'已清空中转站');return;}
  if(key==='reset'){
    if(!confirmAgain(button,'确认恢复灵动岛默认？'))return;
    if(!await X.islandConfig(key))return;toast(IC.check,'已恢复灵动岛默认设置，已绑定邮箱与中转文件均保留');return;
  }
  if(key==='refresh'||key==='monitor'){const msg=await X.island(key);if(msg)toast(IC.check,esc(msg));return;}
  const k={center:'offset',global:'preset',ac:'ac',bg:'bg',r:'r'}[key];if(!k)return;
  applyKey('island.'+k,key==='center'?0:null);renderPage();
}

document.addEventListener('keydown',e=>{
  if(e.key==='Escape'){
    const modal=$('#mailModal');
    if(modal&&!modal.hidden&&!modal.dataset.busy){e.preventDefault();closeMailModal();return;}
    if(islandStatus.coach)X.island('coach-skip');
  }
});
