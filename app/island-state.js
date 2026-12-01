const path = require('path').win32;
const modes=['music','fps','system','battery','weather'];
function defIsland(){
  return {display:'follow',edge:'top',offset:0,gap:8,form:'capsule',thickness:5,trigger:'hover',delay:240,fullscreen:'hide',
    preset:null,op:92,scale:100,r:null,font:'Microsoft YaHei UI',bg:null,ac:null,
    contents:[...modes],compact:'auto',music:true,autoMusic:true,autoFps:true,alerts:true,trackAlerts:true,timerAlerts:true,shelf:[],timer:null};
}
const limit=(n,lo,hi,fallback=lo)=>Number.isFinite(n)?Math.max(lo,Math.min(hi,Math.round(n))):fallback;

// OLE 仅接收本地盘符绝对路径，排除网络路径、设备别名、备用数据流及控制字符。
function localPath(value) {
  if(typeof value!=='string'||value.length>32767||!/^[a-z]:[\\/]/i.test(value)||/[<>:"|?*\x00-\x1f]/.test(value.slice(2)))return '';
  const p=path.normalize(value);
  if(p.split('\\').slice(1).some(v=>/^(con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:[ .]|$)/i.test(v)))return '';
  return p;
}
function settings(raw={},presets) {
  const s=defIsland();
  for(const k of ['music','autoMusic','autoFps','alerts','trackAlerts','timerAlerts'])if(typeof raw[k]==='boolean')s[k]=raw[k];
  for(const [key,values] of Object.entries({edge:['top','left','right'],form:['capsule','strip'],trigger:['hover','click','double'],
    font:['Microsoft YaHei UI','SimSun','KaiTi','FangSong','Segoe UI','Consolas']}))if(values.includes(raw[key]))s[key]=raw[key];
  if(['hide','mini','show'].includes(raw.fullscreen))s.fullscreen=raw.fullscreen;
  else if(raw.avoid===false)s.fullscreen='show';else if(raw.miniFps)s.fullscreen='mini';
  for(const [k,min,max] of [['offset',-45,45],['delay',100,800],['gap',0,24],['op',20,100],['scale',80,135],['thickness',3,8]]){
    const value=k==='offset'&&Object.hasOwn(raw,'avoid')?Math.round(raw.offset*.45):raw[k];
    s[k]=limit(value,min,max,s[k]);
  }
  if(Number.isFinite(raw.r))s.r=limit(raw.r,10,34);
  for(const k of ['ac','bg'])if(/^#[0-9a-f]{6}$/i.test(raw[k]))s[k]=raw[k];
  if(Array.isArray(raw.contents)){const list=modes.filter(k=>raw.contents.includes(k));if(list.length)s.contents=list;}
  if(s.contents.includes(raw.compact))s.compact=raw.compact;
  if(presets.has(raw.preset))s.preset=raw.preset;
  if(raw.display==='primary'||/^-?\d{1,15}$/.test(String(raw.display)))s.display=String(raw.display);
  const shelf=raw.shelf??raw.items;
  const seen=new Set();
  for(const item of Array.isArray(shelf)?shelf:[]){
    const p=localPath(item?.p);if(!p||seen.has(p.toLowerCase()))continue;
    seen.add(p.toLowerCase());s.shelf.push({p,n:path.basename(p)||p,icon:item.icon,icon48:item.icon48,iconVersion:item.iconVersion});
    if(s.shelf.length===24)break;
  }
  const t=raw.timer;
  if(Number.isSafeInteger(t?.end)&&t.end>0&&Number.isInteger(t.minutes)&&t.minutes>=1&&t.minutes<=1440)s.timer={end:t.end,minutes:t.minutes};
  if(!s.timer&&Number.isInteger(t?.minutes)&&t.minutes>=1&&t.minutes<=1440&&Number.isInteger(t.left)&&t.left>0&&t.left<=t.minutes*60)s.timer={minutes:t.minutes,left:t.left};
  return s;
}
function bounds(d,s) {
  const side=s.edge!=='top',z=s.scale/100;
  // Screen 和 BrowserWindow 均使用 DIP，Chromium 再按显示器 DPI 栅格化。
  const width=Math.min(d.width,Math.ceil(((side?332:424)+56+(side?s.gap:0))*z));
  const height=Math.min(d.height,Math.ceil(((side?276:204)+56+(side?0:s.gap))*z));
  const along=side?d.height:d.width,extent=side?height:width;
  const start=Math.max(0,Math.min(along-extent,Math.round(along*(.5+s.offset/100)-extent/2)));
  return {x:d.x+(side?(s.edge==='right'?d.width-width:0):start),y:d.y+(side?start:0),width,height};
}
module.exports={defIsland,settings,bounds,localPath,limit,modes};
