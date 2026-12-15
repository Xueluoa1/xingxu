/* 帧率监控与 FPS 插件共用授权设置。历史曲线仅在选中时读取。 */
const fpsPermissions={group:'已获系统采集权限',helper:'管理员采集器已连接',pending_relogin:'已加入性能日志组，注销或重启后生效',none:'尚未授权游戏帧率采集'};
const fpsMetrics=[['max','最高帧'],['min','最低帧'],['avg','平均帧'],['low','1% Low']];
const rate=n=>Number.isFinite(n)&&n>0?n.toFixed(1):'—';
const elapsed=n=>`${pad(Math.floor((n||0)/60))}:${pad(Math.floor((n||0)%60))}`;
const fpsButton=(cmd,label)=>`<button type="button" class="btn sm" data-fps="${cmd}">${label}</button>`;
const fpsHistoryWarning=()=>`<div class="fps-error" role="status" data-history-warning hidden><span></span> ${fpsButton('retry','立即重试')}</div>`;
function fpsAccessCard(){
  return `<div class="card fps-access"><div class="fps-tools"><b data-access-state></b>${fpsButton('check','重新检测')}</div>
  <div class="fps-methods"><section><b>加入性能日志用户组</b><p>推荐。授权一次，注销或重启 Windows 后长期生效。</p>${fpsButton('grant','一键加入性能日志组')}</section>
  <section><b>管理员采集器</b><p>立即生效，本次运行期间切换游戏无需重复授权。</p>${fpsButton('helper','立即提权启动采集')}</section></div>
  ${set('','需要时自动请求管理员采集','检测到目标程序时请求 Windows 授权',sw('settings.fpsAutoElevate',!!S.settings.fpsAutoElevate))}
  <div class="fps-error" role="status" hidden></div></div>`;
}
function fpsDispSelect(key,value='follow'){
  const displays=ENV.displays||[];
  const options=[['follow','跟随桌面插件所在屏'],...displays.map(d=>[d.id,esc(dispName(d))])];
  return sel(key,options,value==='follow'||displays.some(d=>d.id===value)?value:'primary');
}
function fpsWidgetSettings(w){
  return `<h3>FPS 显示</h3><div class="card">${set('','采集内容','',seg('w.fpsMode',{game:'智能游戏',foreground:'前台程序',display:'仅屏幕刷新率'},w.fpsMode||'game'))}${set('','刷新率来源屏幕','',fpsDispSelect('w.fpsDisp',w.fpsDisp))}</div>
    ${fpsHistoryWarning()}${fpsAccessCard()}${fpsButton('page','查看详细曲线与最近 5 局记录 →')}`;
}
function fpsIcon(src){
  return typeof src==='string'&&/^(?:http:\/\/xingxu\.localhost\/image\/|data:image\/png;base64,)/i.test(src)?`<img class="fps-icon" alt="" src="${esc(src)}">`:'<i class="fps-icon i" aria-hidden="true">&#xE7FC;</i>';
}
const fpsStats=r=>fpsMetrics.map(([k,label])=>`<div><small>${label}</small><b>${rate(r?.[k])}</b></div>`).join('');
function pageFps(){
  return `<h2>帧率监控</h2>
    ${fpsHistoryWarning()}
    <div class="card"><div class="fps-tools"><h3>桌面刷新率</h3><span id="fps-screen-select"></span></div><div class="fps-reading" id="fps-screen-value"></div></div>
    <div id="fps-guide" hidden>采集游戏帧率需要授权。${fpsButton('access','设置采集权限')}</div>
    <div class="card"><div class="fps-tools"><h3 id="fps-chart-title">游戏实时监控曲线</h3>${fpsButton('live','返回游戏实时曲线')}</div><div id="fps-now"></div>
    <div class="fps-legend"><span>平均帧 FPS</span><span>1% Low 帧</span></div>
    <div id="fps-plot"><svg viewBox="0 0 700 192" role="img" aria-label="游戏 FPS 与 1% Low 曲线"></svg><output hidden></output></div>
    <div class="fps-stats" id="fps-stats"></div></div>
    <div class="card"><div class="fps-tools"><h3>最近 5 局游戏</h3>${fpsButton('clear','清空记录')}</div><p class="muted">有效渲染满 10 秒自动归档，最多保留最近 5 局。</p><div id="fps-history"></div></div>
    <h3 id="fps-settings">记录与授权</h3><div class="card">${set('','自动监测并记录游戏帧率','游戏退出或结束本局后保存',sw('settings.fpsRecord',S.settings.fpsRecord!==false))}</div>${fpsAccessCard()}`;
}
let fpsSelected=null,fpsDetail=null,plotData=null,hoverFraction=null;
function replaceFps(el,html){if(el._html!==html){el.innerHTML=html;el._html=html;}}
function updateFpsPage(){
  const f=LIVE.fps,card=$('.fps-access');
  if(!card)return;
  const auth=f.permission==='group'||f.permission==='helper';
  card.querySelector('[data-access-state]').textContent=f.pending?'等待 Windows 授权…':fpsPermissions[f.permission]||fpsPermissions.none;
  const helper=card.querySelector('[data-fps=helper],[data-fps=stop]');
  helper.dataset.fps=f.permission==='helper'?'stop':'helper';
  helper.textContent=f.permission==='helper'?'停止管理员采集':'立即提权启动采集';
  helper.disabled=f.pending||f.permission==='group';
  card.querySelector('[data-fps=grant]').disabled=f.pending||f.permission==='group'||f.permission==='pending_relogin';
  const error=card.querySelector('.fps-error');error.textContent=f.error||'';error.hidden=!f.error;
  const warning=$('[data-history-warning]');
  if(warning){
    const message=f.historyError||'',label=warning.querySelector('span');
    if(label.textContent!==message)label.textContent=message;
    warning.hidden=!message;
  }
  if(page!=='fps')return;
  $('#fps-guide').hidden=auth;
  const r=f.round,g=f.game;
  const hz=fpsDisplay(S.settings.fpsDisp).hz||ENV.hz||60;
  replaceFps($('#fps-screen-select'),fpsDispSelect('settings.fpsDisp',S.settings.fpsDisp));
  replaceFps($('#fps-screen-value'),`<strong>${hz}</strong> Hz <span>${(1000/hz).toFixed(1)} ms</span>`);
  if(Array.isArray(f.history)){
    if(fpsSelected&&!f.history.some(row=>row.id===fpsSelected)){fpsSelected=null;fpsDetail=null;}
    replaceFps($('#fps-history'),f.history.map(row=>`<div class="fps-history-row"><button type="button" class="fps-select ${row.id===fpsSelected?'selected':''}" data-record="${esc(row.id)}">
      ${fpsIcon(row.icon)}<span class="fps-name"><b>${esc(row.name)}</b><small>${esc(new Date(row.start).toLocaleString())} · ${elapsed(row.duration)}</small></span><span class="fps-stats">${fpsStats(row)}</span></button>
      <button class="btn sm" type="button" data-delete="${esc(row.id)}" aria-label="删除此局记录">删除</button></div>`).join('')||'<p class="muted">完成一局游戏后，可在这里查看整场曲线。</p>');
    $('[data-fps=clear]').disabled=!f.history.length;
  }
  $('[data-fps=live]').hidden=!fpsSelected;
  $('#fps-chart-title').textContent=fpsSelected?'历史游戏曲线 · '+(fpsDetail?.name||'读取中…'):'游戏实时监控曲线';
  const row=fpsSelected?fpsDetail:r;
  const title=fpsSelected?row?.name:g?.name||row?.name;
  const state=fpsSelected?'历史对局':!g?'后台暂停':f.recording?'正在记录':'实时监测';
  const gameValue=g&&!fpsSelected?`<div class="fps-reading"><strong>${Math.round(g.fps)}</strong> FPS <span>${rate(g.ms)} ms</span></div>`:'';
  replaceFps($('#fps-now'),title?`<div class="fps-tools"><div class="fps-identity">${fpsIcon(row?.icon)}<div><b>${esc(title)}</b><small>${state} · ${elapsed(row?.duration)}</small></div></div>${!fpsSelected&&f.recording?fpsButton('end','结束本局记录'):''}</div>${gameValue}`:'');
  replaceFps($('#fps-stats'),fpsStats(row));
  drawFpsPlot(row);
}
function drawFpsPlot(row){
  const plot=$('#fps-plot'),svg=plot.querySelector('svg'),pts=row?.points||[];
  const end=Math.max(1,Math.ceil(row?.duration||0),pts.at(-1)?.end||0);
  const key=[fpsSelected,row?.id,end,pts.length,pts.at(-1)?.end,row?.avg].join('|');
  if(plot._key===key)return;
  plot._key=key;
  if(!pts.length){plotData=null;svg.innerHTML='<text x="350" y="96" text-anchor="middle">'+(fpsSelected?'正在读取对局采样…':row?'等待有效游戏帧…':'当前未检测到运行中的游戏 · 启动游戏后自动绘制实时帧率与 1% Low 曲线')+'</text>';plot.querySelector('output').hidden=true;return;}
  const top=Math.max(20,Math.ceil(Math.max(row.max,...pts.map(p=>p.max))/20)*20);
  const x=t=>42+632*t/end,y=v=>152-122*v/top,xy=p=>`${x(p.t).toFixed(1)},${y(p.fps).toFixed(1)}`;
  const groups=[];for(const p of pts){if(!groups.length||p.t>groups.at(-1).at(-1).end+1)groups.push([]);groups.at(-1).push(p);}
  let h='<defs><linearGradient id="fps-fill" x2="0%" y2="100%"><stop stop-color="currentColor" stop-opacity=".33"/><stop offset="1" stop-color="currentColor" stop-opacity=".03"/></linearGradient></defs>';
  for(let i=0;i<=4;i++){const v=top*i/4;
    h+=`<path class="gridline" d="M42 ${y(v)}H674"/><text x="36" y="${y(v)+4}" text-anchor="end">${v}</text><text x="${x(end*i/4)}" y="177" text-anchor="middle">${elapsed(end*i/4)}</text>`;}
  for(const group of groups){
    const coords=group.map(xy).join(' '),a=x(group[0].t),b=x(group.at(-1).t);
    h+=`<polygon points="${a},152 ${coords} ${b},152" fill="url(#fps-fill)"/><polyline points="${coords}" fill="none" stroke="currentColor" stroke-width="2"/><polyline class="fps-low" points="${group.map(p=>`${x(p.t).toFixed(1)},${y(p.low??p.min).toFixed(1)}`).join(' ')}" fill="none"/>`;
  }
  h+=`<path class="avgline" d="M42 ${y(row.avg)}H674"/><text x="674" y="${Math.max(13,y(row.avg)-5)}" text-anchor="end">平均 ${rate(row.avg)}</text>`;
  for(const [key,label,dy] of [['max','峰',-7],['min','谷',15]]){
    if(!Number.isFinite(row[key+'T']))continue;
    const px=x(row[key+'T']),py=y(row[key]);
    h+=`<circle cx="${px}" cy="${py}" r="3" fill="currentColor"/><text x="${Math.min(610,px+5)}" y="${py+dy}">${label} ${rate(row[key])}</text>`;
  }
  svg.innerHTML=h+'<g id="fps-cursor" visibility="hidden"><path class="cross"/><circle r="4" fill="currentColor"/><circle r="4" fill="var(--fps-low)"/></g>';
  plotData={pts,end,x,y};if(hoverFraction!==null)inspectFpsPoint(plot,hoverFraction);
}
function inspectFpsPoint(plot,fraction){
  if(!plotData)return;
  const {pts,end,x}=plotData,t=clamp((fraction*700-42)/632,0,1)*end;
  const p=pts.reduce((best,p)=>Math.abs(p.t-t)<Math.abs(best.t-t)?p:best);
  const cx=x(p.t),line=plot.querySelector('.cross');line.setAttribute('d',`M${cx} 20V152`);const cursor=line.parentElement;cursor.setAttribute('visibility','visible');
  [...cursor.querySelectorAll('circle')].forEach((dot,i)=>{dot.setAttribute('cx',cx);dot.setAttribute('cy',plotData.y(i?(p.low??p.min):p.fps));});
  const tip=plot.querySelector('output');
  tip.textContent=`${elapsed(p.t)}${p.weight>1?' – '+elapsed(p.end):''}   平均 ${rate(p.fps)} FPS\n1% Low ${rate(p.low??p.min)} FPS\n最低 ${rate(p.min)}  ·  最高 ${rate(p.max)}\n帧耗时 ${rate(p.ms)} ms`;
  tip.hidden=false;
  tip.style.left=clamp(cx/700*plot.clientWidth-58,0,Math.max(0,plot.clientWidth-tip.offsetWidth))+'px';
}
document.addEventListener('pointermove',ev=>{
  const plot=ev.target.closest('#fps-plot');
  if(plot){const b=plot.getBoundingClientRect();hoverFraction=(ev.clientX-b.left)/b.width;inspectFpsPoint(plot,hoverFraction);}
  else if(hoverFraction!==null){hoverFraction=null;const tip=$('#fps-plot output');if(tip)tip.hidden=true;$('#fps-cursor')?.setAttribute('visibility','hidden');}
});
document.addEventListener('click',async ev=>{
  const btn=ev.target.closest('[data-fps],[data-record],[data-delete]');if(!btn)return;
  try{
    if(btn.dataset.record){const id=btn.dataset.record;if(id===fpsSelected){fpsSelected=null;fpsDetail=null;updateFpsPage();return;}fpsSelected=id;fpsDetail=null;updateFpsPage();const row=await X.fpsAction('detail',id);if(fpsSelected===id){fpsDetail=row;updateFpsPage();$('#fps-chart-title')?.scrollIntoView({block:'start'});}return;}
    if(btn.dataset.delete){await removeWithUndo('history',{id:btn.dataset.delete},'已删除帧率记录');return;}
    const cmd=btn.dataset.fps;
    if(cmd==='clear'){await removeWithUndo('history',{id:null},'已清空帧率记录');return;}
    if(cmd==='live'){fpsSelected=null;fpsDetail=null;updateFpsPage();}
    else if(cmd==='access')$('#fps-settings').scrollIntoView();
    else if(cmd==='page')go('fps');
    else await X.fpsAction(cmd);
  }catch(e){toast(IC.warn,'帧率操作失败 · '+e.message);}
});

document.addEventListener('keydown',e=>{if(page==='fps'&&fpsSelected&&e.key==='Escape'){fpsSelected=null;fpsDetail=null;updateFpsPage();}});
