function widgetLibrary(){
 const categories={all:'全部',data:'信息',tool:'工具',ext:'组件'};
 const kind=k=>ExtUI.has(k)?'ext':['todo','launch','folder','organizer','photo','sysentry'].includes(k)?'tool':'data';
 return `<div class="cc-heading"><button type="button" class="btn" data-goto="widgets">‹ 返回</button><h2>插件库</h2><span class="muted">共 ${Object.keys(WTYPES).length} 种</span></div>
 <div class="cc-tabs">${Object.entries(categories).map(([k,n])=>`<button data-category="${k}" aria-pressed="${k===libraryGroup}">${n}</button>`).join('')}</div>
 <div class="lib">${Object.entries(WTYPES).filter(([k])=>libraryGroup==='all'||kind(k)===libraryGroup).map(([k,t])=>`<div class="it"><div class="g" style="background:${t.c}"><i class="i">${t.ic}</i></div><div><b>${t.n}</b><small>${t.d}</small></div><button class="btn sm add" data-add="${k}"><i class="i">&#xE710;</i></button></div>`).join('')}</div>`;
}
function pageWidgets(){
  if(section==='library')return widgetLibrary();
  const w=S.widgets.find(x=>x.id===selW)||S.widgets[0];
  selW=w?.id||null;
  const header=`<div class="cc-heading"><h2>桌面插件</h2><div class="sp"></div>${namedSw('on.widgets',S.on.widgets,'显示桌面插件')}<button class="btn pri" data-library>＋ 添加插件</button></div>`;
  if(!w)return header+'<div class="card">还没有插件，点击「添加插件」打开插件库。</div>';
  const left=`<aside class="cc-installed"><h3>已添加 · ${S.widgets.length}</h3>
    <div class="card wlist">${S.widgets.map(x=>`<div class="r ${x.id===selW?'on':''}" data-pick="${esc(x.id)}">
      <i class="i" style="color:${WTYPES[x.type].c}">${WTYPES[x.type].ic}</i>
      <span class="nm" title="${esc((x.title||WTYPES[x.type].n)+' · '+PRESETS[effPreset(x)]+(x.s.preset?'':'（跟随全局）'))}">${esc(x.type==='folder'&&x.title||WTYPES[x.type].n)}</span>
      <span class="ibtn ${x.vis?'':'off'}" data-wt="vis" title="${x.vis?'隐藏':'显示'}${WTYPES[x.type].n}"><i class="i">${x.vis?IC.eye:IC.eyeOff}</i></span>
    </div>`).join('')}</div>
    <div class="card">${set('','全部锁定','',`<div class="sw ${S.settings.lockAll?'on':''}" data-b="lockAll"></div>`)}</div>
    <button class="btn cc-wide" data-goto="components">组件权限与联动 ›</button></aside>`;
  const s=w.s;
  const actions=`<div class="row widget-actions" data-widget-actions="${esc(w.id)}">
    <h3>${WTYPES[w.type].n}</h3><span class="muted">${PRESETS[effPreset(w)]}${s.preset?'':' · 跟随全局'}</span><div class="sp"></div>
    <button class="ibtn ${w.top?'on':''}" data-wt="top" title="置顶 / 桌面层"><i class="i">&#xE718;</i></button>
    <button class="ibtn ${w.lock?'on':''}" data-wt="lock" title="锁定位置"><i class="i">&#xE72E;</i></button>
    <button class="ibtn" data-wt="locate" title="定位插件"><i class="i">&#xE81D;</i></button>
    <button class="ibtn" data-wt="del" title="移除"><i class="i">&#xE74D;</i></button></div>`;
  const tabs={look:'外观',content:'内容',place:'位置与管理'};
  const hasContent=ExtUI.has(w.type)||['clock','fps','folder','photo','weather','launch','sysentry','sys','lyrics'].includes(w.type);
  if(!hasContent)delete tabs.content;
  const active=Object.hasOwn(tabs,section)?section:'look';
  return `${header}<div class="cc-editor">${left}<section class="cc-detail">${actions}${CCPreview.widget(w)}
    ${ccTabs(tabs,active)}
    <section data-panel="look" ${active==='look'?'':'hidden'}>
    ${w.type==='photo'?'':presetCards('w',effPreset(w))}
    <div class="card" style="margin-top:8px">
    ${w.type==='photo'?'':set('','透明度','背景不透明度',rng('w.op',s.op,0,100,'%'))}
    ${w.type==='clock'||w.type==='weather'||w.type==='photo'?'':set('','强调色','进度条、高亮、勾选框颜色；默认跟随预设',col('w.ac',s.ac||PRESET_AC[effPreset(w)])+(s.ac?`<button class="btn sm" data-b="acReset">跟随预设</button>`:''))}
    ${w.type==='photo'?'':set('','背景色','留空则使用预设背景',col('w.bg',s.bg||'#1e1b3a')+(s.bg?`<button class="btn sm" data-b="bgReset">使用预设</button>`:''))}
    ${w.type==='photo'?'':set('','字体','',sel('w.font',FONTS,s.font))}
    ${w.type==='photo'?'':set('','字号','',rng('w.fs',s.fs,70,160,'%'))}
    ${set('','圆角','',rng('w.r',s.r??PRESET_R[effPreset(w)],0,40,'px'))}
    ${set('',w.type==='folder'?'文件夹封面':w.type==='photo'?'图片':'图片填充',w.type==='photo'?'图片铺满整个相框，不叠加文字或遮罩':s.img?'上传的图片铺满插件背景':'上传本地图片作为插件背景',s.img?seg('w.fit',{stretch:'拉伸填充',cover:'裁切填充'},s.fit==='stretch'?'stretch':'cover')+(s.fit!=='stretch'&&s.iw?` <button class="btn sm" data-b="crop">调整裁剪</button>`:'')+` <button class="btn sm" data-b="imgUp">更换</button><button class="btn sm" data-b="imgDel">移除</button>`:`<button class="btn sm" data-b="imgUp"><i class="i">&#xE898;</i>上传图片</button>`)}
    ${s.img&&!(w.type==='photo')?set('',w.type==='folder'?'展开背景遮罩':'图片遮罩',w.type==='folder'?'仅在展开时加深封面':'加深/提亮图片，保证文字清晰',rng('w.imgDim',s.imgDim??(w.type==='folder'?32:25),0,80,'%')):''}
    </div>
    <div class="row" style="gap:8px;flex-wrap:wrap">
      <button class="btn" data-b="syncAll">样式应用到全部插件</button>
      <button class="btn" data-b="wReset">恢复默认</button>
      <button class="btn" data-goto="home" data-target-tab="styles">全局样式 ›</button>
    </div></section>
    <section data-panel="content" ${active==='content'?'':'hidden'}>
    ${w.type==='fps'?fpsWidgetSettings(w):''}
    ${w.type==='folder'?`<div class="card">${set(WTYPES.folder.ic,'文件夹名称','',`<input class="tin" data-txt="w.title" value="${esc(w.title)}" placeholder="留空可隐藏桌面文字" maxlength="80">`)}${set(IC.eye,'收起时显示名称','',sw('w.showTitle',w.showTitle!==false))}${set(IC.file,'打开项目后自动收起','',sw('w.autoClose',w.autoClose!==false))}</div>`:''}
    ${ExtUI.has(w.type)?`<div class="card">${set('',WTYPES[w.type].n,'服务、桌面卡片、灵动岛提醒',`<button class="btn" data-ext-settings="${w.type}">组件设置</button> <button class="btn" data-goto="components">管理联动</button>`)}</div>`:''}
    <div class="card cc-specific">
    ${w.type==='ai_quota'?set('','卡片布局','仅此桌面卡片',seg('w.quotaLayout',{1:'翻页',2:'双平台',3:'三平台'},String(w.quotaLayout||1))):''}
    ${w.type==='photo'?set('','绑定路径',w.link?'双击相框打开：'+esc(w.link.p):'可选：绑定后双击相框打开程序、文件或文件夹；不绑定则只展示图片',`<input class="tin" data-lnk="1" value="${esc(w.link?w.link.p:'')}" placeholder="粘贴路径，或点右侧选择" spellcheck="false" style="width:200px"> <button class="btn sm" data-b="lnkPick">选择…</button>${w.link?'<button class="btn sm" data-b="lnkDel">解除</button>':''}`):''}
    ${w.type==='clock'?set('','时间格式','',seg('clock.h24',{true:'24 小时',false:'12 小时'},String(S.clock.h24))+'&nbsp;'+`<span class="chk ${S.clock.sec?'on':''}" data-ck="clock.sec"><i class="i">${S.clock.sec?IC.check:''}</i>显示秒</span>`):''}
    ${w.type==='launch'||w.type==='sysentry'?set('','排列方向',w.type==='launch'?'把桌面快捷方式或文件拖进 Dock 即可添加，自动均分间距':'',seg('w.dir',{h:'横向排列',v:'纵向排列'},w.s.dir==='v'?'v':'h')):''}
    ${w.type==='sys'?set('','显示项','',Object.entries({cpu:'CPU',mem:'内存',disk:'磁盘',net:'网络'}).map(([k,n])=>`<span class="chk ${S.sysItems[k]?'on':''}" data-ck="sysItems.${k}"><i class="i">${S.sysItems[k]?IC.check:''}</i>${n}</span>`).join('')):''}
    ${w.type==='lyrics'?set('','歌词样式','字号、颜色、模式等请在「音乐歌词」页调整',`<button class="btn sm" data-goto="music">前往</button>`):''}
    ${w.type==='weather'?set('','城市','从列表选择或直接输入；留空则使用「设置」中的默认城市',city('w.city',w.city,'默认：'+(S.settings.city||'未设置'))):''}
    ${w.type==='weather'?set('','天气信息来源','所有天气共用同一来源',`<button class="btn" data-goto="settings" data-focus-key="settings.wxSrc">${({cma:'中国气象局',openmeteo:'全球气象',wttr:'wttr.in'})[S.settings.wxSrc]||'选择'} ›</button>`):''}
    </div></section>
    <section data-panel="place" ${active==='place'?'':'hidden'}>
    <div class="card">
    ${set('','层级','置顶显示在所有窗口之上，或贴在桌面层',seg('w.top',{false:'桌面层',true:'置顶显示'},String(w.top)))}
    ${set('','尺寸','宽 × 高（像素），也可拖动插件右下角调整',`<input class="whin" type="number" data-wh="w" min="80" step="10" value="${Math.round(w.w)}"> × <input class="whin" type="number" data-wh="h" min="70" step="10" value="${Math.round(w.h)}">`)}
    </div>
  <div class="card">${set('&#xE7F4;','显示在','桌面插件整体显示在哪块屏幕上；扩展屏断开时自动回到主屏',dispPick('settings.deskDisp',S.settings.deskDisp))}</div>
  <p class="muted" style="margin:8px 2px 0;font-size:12px">拖动插件时会自动吸附屏幕边缘、中线和附近插件（出现粉色虚线）；按住 Shift 只横向或纵向移动，按住 Alt 不吸附。</p>
    </section></section></div>`;
}
