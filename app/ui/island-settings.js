const capsuleNames={music:'音乐律动',fps:'游戏 FPS',system:'网速负载',battery:'外设电量',weather:'天气时间'};
let islandStatus={};
function paintIslandStatus(p){
  islandStatus=p||{};const el=$('#islandStatus');if(!el)return;
  el.textContent=!S.on.island?'灵动岛已关闭':p?.online?'实时联动中':p?.collecting?'星叙按需静默采集中':p?.canCollect?'星叙按需采集 · 待命':p?.installed?'离线缓存':'未检测到监视器';
  const btn=k=>document.querySelector('[data-island="'+k+'"]');
  btn('refresh').disabled=!S.on.island||!(p?.canCollect||p?.online)||p.collecting;
  btn('monitor').disabled=!S.on.island||!p?.installed;
}
X.onIslandStatus(paintIslandStatus);
function pageIsland(){
  const s=S.island,p=s.preset||S.preset;
  const row=(name,ctl,sub='')=>set('',name,sub,ctl),btn=(k,label)=>'<button class="btn sm" data-island="'+k+'">'+label+'</button>';
  const toggle=(name,k)=>row(name,sw('island.'+k,s[k]));
  const slider=(name,k,min,max,unit,val=s[k],extra='')=>row(name,rng('island.'+k,val,min,max,unit)+extra);
  const segment=(name,k,labels)=>row(name,seg('island.'+k,labels,s[k]));
  const checks=Object.entries(capsuleNames).map(([k,n])=>{
    const on=s.contents.includes(k);return '<button class="chk '+(on?'on':'')+'" aria-pressed="'+on+'" data-imode="'+k+'"><i class="i">'+(on?IC.check:'')+'</i>'+n+'</button>';
  }).join('');
  queueMicrotask(()=>{paintIslandStatus(islandStatus);X.island('status').then(paintIslandStatus);});
  return '<h2>灵动岛</h2><h3>启用与停靠位置</h3><div class="card">'+
    row('启用灵动岛',sw('on.island',S.on.island),'Alt + Shift + I 快速显隐')+
    row('显示在',sel('island.display',[['follow','跟随桌面插件所在屏'],...ENV.displays.map(d=>[d.id,esc(dispName(d))])],s.display))+
    segment('吸附边缘','edge',{top:'顶部',left:'左侧',right:'右侧'})+
    slider('边缘位置偏移','offset',-45,45,'%',s.offset,btn('center','居中'))+
    slider('距屏幕边缘间距','gap',0,24,' px')+'</div>'+
    '<h3>外观与样式</h3><div class="card">'+row('样式预设',btn('global',s.preset?'跟随全局样式预设':'✓ 跟随全局样式预设'))+
    presetCards('island',p)+slider('背景不透明度','op',20,100,'%')+slider('整体缩放比例','scale',80,135,'%')+
    row('强调色',col('island.ac',s.ac||PRESET_AC[p])+btn('ac','跟随预设'))+
    row('自定义背景色',col('island.bg',s.bg||(LIGHT_PRESETS.includes(p)?'#fafafd':'#16161c'))+btn('bg','使用预设'))+
    slider('展开面板圆角','r',10,34,' px',s.r??(p==='mono'?14:26),btn('r','默认'))+row('字体',sel('island.font',FONTS,s.font))+'</div>'+
    '<h3>形态与防误触交互</h3><div class="card">'+segment('收起态形态','form',{capsule:'常驻胶囊',strip:'贴边呼吸条'})+
    (s.form==='strip'?slider('呼吸条粗细','thickness',3,8,' px'):'')+
    segment('展开触发方式','trigger',{hover:'悬停展开',click:'单击展开',double:'双击展开'})+
    (s.trigger==='hover'?slider('悬停展开延迟','delay',100,800,' ms'):'')+
    segment('全屏游戏 / 视频时','fullscreen',{hide:'自动隐藏',mini:'仅保留迷你态',show:'保持显示'})+'</div>'+
    '<h3>胶囊内容与灵动提醒</h3><div class="card">'+row('胶囊轮换内容',checks)+
    toggle('启用音乐与歌词','music')+toggle('播放音乐时优先显示音乐胶囊','autoMusic')+toggle('运行游戏时优先显示 FPS 胶囊','autoFps')+
    toggle('切歌自动弹卡','trackAlerts')+toggle('无线外设低电量与充电弹窗','alerts')+toggle('番茄专注完成弹窗','timerAlerts')+
    row('外设监视器',btn('refresh','立即刷新电量')+btn('monitor','打开外设监视器'),'<span id="islandStatus"></span>')+'</div>'+
    '<div style="display:flex;gap:8px;margin-top:12px">'+btn('reset','<i class="i">&#xE777;</i> 恢复灵动岛默认设置')+btn('clear','清空中转站暂存（'+s.shelf.length+' 项）')+'</div>';
}
async function islandSettingAction(button){
  const key=button.dataset.island;
  if(key==='clear'){await removeWithUndo('shelf',{},'已清空中转站');return;}
  if(key==='reset'){
    if(!confirmAgain(button,'确认恢复灵动岛默认？'))return;
    X.islandConfig(key);toast(IC.check,'已恢复灵动岛默认设置，中转文件已保留');return;
  }
  if(key==='refresh'||key==='monitor'){const msg=await X.island(key);if(msg)toast(IC.check,esc(msg));return;}
  const k={center:'offset',global:'preset',ac:'ac',bg:'bg',r:'r'}[key];if(!k)return;
  applyKey('island.'+k,key==='center'?0:null);renderPage();
}
