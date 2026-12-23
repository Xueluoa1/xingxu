// One active subpage per destination. Keep the existing IPC routes (notably tbw:<id>).
function namedSw(k,on,name){return sw(k,on).replace('<button ',`<button aria-label="${esc(name)}" `)}
function ccTabs(entries,active,attribute='data-section'){
  return `<div class="cc-tabs">${Object.entries(entries).map(([key,name])=>
    `<button type="button" ${attribute}="${key}" aria-pressed="${key===active}">${name}</button>`).join('')}</div>`;
}
function panelStart(key,first=''){
  return `<section data-panel="${key}" ${(section||first)===key?'':'hidden'}>`;
}
function barHeading(){
  return '<h2>任务栏</h2>'+CCPreview.bar()+ccTabs({taskbar:'任务栏美化',tbw:'任务栏挂件'},page,'data-goto');
}
function pageHome(){
  const on=S.on,t=S.tb;
  const heading=`<div class="cc-heading"><h2>概览</h2><span class="pill">● 运行中</span><div class="sp"></div>
    <button class="btn sm" data-section="styles">全局样式 · ${PRESETS[S.preset]} ›</button></div>`;
  if(section==='styles')return `<div class="cc-heading"><button class="btn" data-section="">‹ 概览</button><h2>全局样式</h2></div>
    <p class="muted">默认样式用于跟随全局的桌面插件和灵动岛。控制中心独立使用深色或墨白。</p>
    ${presetCards('global',S.preset)}
    <div class="card cc-bottom">${set('','统一外观','覆盖插件和灵动岛的独立配色，并开启任务栏美化。','<button class="btn pri" data-b="applyAll">应用到插件、灵动岛与任务栏</button>')}</div>`;
  const visible=on.widgets?S.widgets.filter(w=>w.vis&&(w.type!=='lyrics'||on.dlyric)).length:0;
  const all=[
    ['widgets','桌面插件','widgets','',`${visible} 个显示 · ${S.widgets.length} 个已添加`,'','#9689ff'],
    ['island','灵动岛','island','',`${({capsule:'居中胶囊',strip:'呼吸条',notch:'贴边刘海',split:'双端胶囊'})[S.island.form]} · ${S.island.fpsCap==='auto'?'跟随屏幕':S.island.fpsCap+' Hz'}`,'','#61ceb8'],
    ['tb','任务栏美化','taskbar','',`${TB_NAMES[t.style]?.[0]||'自定义'} · ${({clear:'全透明',translucent:'亚克力'})[t.fill]||'纯色'}`,'','#7caffc'],
    ['tbw','任务栏挂件','tbw','',`${S.tbw.length} 个挂件`,'','#f2af6a'],
    ['dlyric','桌面歌词','music','desktop',!on.widgets?'桌面插件已关闭':!S.widgets.some(w=>w.vis&&w.type==='lyrics')?'需添加或显示歌词插件':({full:'完整歌词',double:'双行',single:'单行'})[S.ly.mode],'','#c397fb'],
    ['tlyric','任务栏歌词','music','bar',!on.tbw?'任务栏挂件已关闭':S.tbw.some(t=>t.type==='lyric')?'歌词短句':'需添加歌词短句','','#f09d94']
  ];
  return heading+CCPreview.home()+'<div class="cc-heading cc-subhead"><h3>快捷控制</h3><div class="sp"></div><span class="muted">桌面效果预览</span></div><div class="cc-quick">'+
    all.map(([key,name,route,sub,detail,glyph,hue])=>`<div class="card">
      <button class="cc-shortcut" data-goto="${route}" data-target-tab="${sub}"><i class="i cc-glyph ${key}" style="--hue:${hue}">${glyph}</i>
      <span><b>${name} <span class="muted">›</span></b><small>${on[key]?detail:key==='tb'?'系统默认':'已关闭'}</small></span></button>
      ${namedSw('on.'+key,on[key],name)}</div>`).join('')+'</div>';
}
function revealSetting(key){
  if(!key)return;
  const el=[...document.querySelectorAll('#page [data-sw],#page [data-seg],#page [data-rg],#page [data-txt],#page [data-b],#page [data-island],#page [data-sel],#page [data-ext-settings]')]
    .find(e=>Object.values(e.dataset).includes(key)&&!e.closest('[hidden]'));
  if(!el)return;
  const row=el.closest('.set,.cc-service')||el;
  row.scrollIntoView({block:'nearest'});
  row.animate([{backgroundColor:'var(--cc-focus)'},{backgroundColor:'transparent'}],{duration:1300});
  (el.querySelector('[tabindex]')||el).focus({preventScroll:true});
}
function searchIndex(){
 const entries=[];
 function add(dest,tab,area,rows){
   for(const [name,key='',tags=''] of rows)entries.push({name,key,area,tags,open(){go(dest,tab);revealSetting(key)}});
 }
 add('island','tools','灵动岛 · 工具',[
   ['外设电量与监视器','refresh','鼠标 耳机 蓝牙 电池 立即刷新 设备'],
   ['剪贴板记录','island.clipboardEnabled','图片 文字 外部复制 清空'],
   ['文件中转站','island.shelfAutoRemove','投递 自动移除 清空暂存']]);
 add('island','performance','灵动岛 · 性能',[['动画帧率','island.fpsCap','165 120 60 30 Hz'],['渲染方式','island.renderer','原生 GPU WebView2'],['液态融合强度','island.liquidFusion']]);
 add('island','alerts','灵动岛 · 提醒',[['邮箱验证码','island.otpAlerts','IMAP 授权 绑定'],['外设电量提醒','island.alerts','低电量 鼠标 唤醒'],['音量与麦克风','island.osdAlerts','锁定键'],['切歌自动弹卡','island.trackAlerts'],['番茄专注完成','island.timerAlerts']]);
 add('island','look','灵动岛 · 外观',[['形态与展开风格','island.form','刘海 双端 呼吸条'],['动态贴纸工坊','sticker-import','导入 猫 GIF'],['样式预设与缩放','island.scale','颜色 字体 圆角 透明度']]);
 add('island','place','灵动岛 · 位置与交互',[['停靠位置','island.display','显示器 屏幕 吸附 间距 偏移'],['展开方式','island.trigger','悬停 单击 双击 防误触'],['实操引导与恢复默认','coach']]);
 add('island','contents','灵动岛 · 胶囊内容',[['胶囊轮换内容','island.autoCycle','轮播 音乐 优先 游戏 FPS 天气 外设电量 网速 停留时间']]);
 add('settings','general','设置 · 常规',[['天气来源','settings.wxSrc','逐时 中国气象局 全球气象 wttr'],['默认天气城市','settings.city'],['开机自启动','settings.auto']]);
 add('settings','performance','设置 · 性能与全屏',[['全屏行为','island.fullscreen','游戏 视频 暂停 静音 隐藏 自动 最大化'],['玻璃磨砂效果','settings.frost','壁纸 背景']]);
 add('settings','keys','设置',[['快捷键','','热键']]);
 add('settings','backup','设置',[['备份与恢复','backup','导入 导出 迁移 恢复默认']]);
 add('settings','about','设置',[['关于与退出','quit','版本 作者']]);
 add('home','styles','概览',[['全局样式','','风格 预设 应用到全部 '+Object.values(PRESETS).join(' ')]]);
 add('widgets','library','桌面插件',[['添加插件','','插件库']]);
 add('widgets','place','桌面插件',[['位置与管理','w.top','层级 置顶 锁定 尺寸 显示器']]);
 add('taskbar','','任务栏',[['任务栏美化','tb.fill','透明度 配色 亚克力 任务栏样式 深色模式 副屏']]);
 add('tbw','','任务栏',[['任务栏挂件','on.tbw','位置 排序 歌词短句 待办 '+Object.values(TWTYPES).map(t=>t.n).join(' ')]]);
 add('music','play','音乐歌词',[['播放与歌词来源','bindLrc','偏移 本地 绑定 匹配 版本']]);
 add('music','desktop','音乐歌词',[['桌面歌词','on.dlyric','字体 字号 行 颜色 模式']]);
 add('music','bar','音乐歌词',[['任务栏歌词','on.tlyric','双语 滚动 动效 高亮']]);
 add('fps','','帧率监控',[['游戏帧率与采集权限','settings.fpsRecord','FPS 1% Low 记录 曲线 管理员 刷新率']]);
 for(const k of Object.keys(ExtUI.definitions))entries.push({name:WTYPES[k].n,area:'组件与联动',tags:({ai_quota:'Codex Claude 反重力 Antigravity API 余额 官网 agent',bilibili:'B站 扫码 登录 签到',privacy:'摄像头 麦克风 定位',notify:'通知权限 免打扰',translate:'热键 引擎 DeepL 快捷键'})[k],open(){
    go('components');revealSetting(k);
    P.querySelector(`[data-ext-settings="${k}"]`).click();
 }});
 for(const [k,t] of Object.entries(WTYPES)){
   const w=S.widgets.find(w=>w.type===k);
   entries.push({name:t.n,area:w?'桌面插件 · 已添加':'桌面插件 · 插件库',tags:t.d+' 样式',open(){
     if(w){selW=w.id;go('widgets',k==='weather'||k==='fps'?'content':'look')}
     else {libraryGroup='all';go('widgets','library');P.querySelector(`[data-add="${k}"]`)?.focus()}
   }});
 }
 for(const [k,,name] of NAV)add(k,'','控制中心',[[name]]);
 entries.push({name:'控制中心风格',area:'导航栏',tags:'墨白 深色 主题 外观',open(){document.querySelector('[data-theme][aria-pressed=true]').focus()}});
 return entries;
}
function openSettingsSearch(){
 if(document.querySelector('dialog[open]'))return;
 const dialog=document.createElement('dialog');
 dialog.className='cc-lookup';dialog.setAttribute('aria-label','搜索设置');
 dialog.innerHTML=`<div class="row"><i class="i">&#xE721;</i><input type="search" placeholder="搜索设置、插件或功能" aria-label="搜索设置" autocomplete="off"><button class="btn sm">关闭</button></div><div class="cc-results"></div>`;
 $('#cc').append(dialog);
 const input=dialog.querySelector('input'),list=dialog.lastElementChild;
 const index=searchIndex();
 let rows=[],pos=0;
 const norm=v=>v.toLowerCase().replace(/\s+/g,'');
 function refresh(){
   const q=norm(input.value);
   rows=index.filter(x=>norm(x.name+x.area+x.tags).includes(q)).sort((a,b)=>Number(norm(b.name).includes(q))-Number(norm(a.name).includes(q))).slice(0,7);
   pos=0;
   list.innerHTML=rows.map((x,i)=>`<button class="cc-match" data-hit="${i}">${esc(x.name)}<small>${esc(x.area)}　›</small></button>`).join('')||'<p class="muted">没有匹配的设置</p>';
   list.firstElementChild?.classList.add('chosen');
 }
 function choose(i){if(rows[i]){dialog.close();rows[i].open()}}
 dialog.onclose=()=>dialog.remove();
 dialog.querySelector('button').onclick=()=>dialog.close();
 list.onclick=e=>{const hit=e.target.closest('[data-hit]');if(hit)choose(+hit.dataset.hit)};
 input.oninput=refresh;
 input.onkeydown=e=>{
   if(e.isComposing||!rows.length)return;
   if(e.key==='Enter'){e.preventDefault();choose(pos)}
   if(e.key==='ArrowUp'||e.key==='ArrowDown'){
     e.preventDefault();list.children[pos].classList.remove('chosen');
     pos=(pos+(e.key==='ArrowDown'?1:rows.length-1))%rows.length;
     list.children[pos].classList.add('chosen');
   }
 };
 refresh();dialog.showModal();input.focus();
}
document.addEventListener('keydown',e=>{
 if(!e.isComposing&&e.ctrlKey&&!e.altKey&&e.key.toLowerCase()==='k'&&!document.querySelector('dialog[open]')){
   e.preventDefault();openSettingsSearch();
 }
});
