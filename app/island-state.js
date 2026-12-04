const path = require('path').win32;
const modes=['music','fps','system','battery','weather'];
function selectCompact(cfg,mode){
  if(!modes.includes(mode)||(mode==='music'&&!cfg.music))return false;
  if(!cfg.contents.includes(mode))cfg.contents.push(mode);
  cfg.compact=mode;
  return true;
}
function defIsland(){
  return {display:'follow',edge:'top',offset:0,gap:8,form:'capsule',thickness:5,trigger:'hover',delay:240,fullscreen:'hide',
    clipboardEnabled:true,clipboardAlerts:true,style:'workbench',sticker:'none',customStickers:[],stickerGlobal:true,stickerPixelated:true,stickerScale:100,shelfAutoRemove:true,
    preset:null,op:92,scale:100,r:null,font:'Microsoft YaHei UI',bg:null,ac:null,
    contents:[...modes],compact:'auto',music:true,autoMusic:true,autoFps:true,alerts:true,trackAlerts:true,timerAlerts:true,coverColor:true,osdAlerts:true,tutorialDone:false,otpAlerts:false,mailboxes:[],shelf:[],timer:null};
}
const limit=(n,lo,hi,fallback=lo)=>Number.isFinite(n)?Math.max(lo,Math.min(hi,Math.round(n))):fallback;

// OLE 仅接收本地盘符绝对路径，排除网络路径、设备别名、备用数据流及控制字符。
function localPath(value) {
  if(typeof value!=='string'||value.length>32767||!/^[a-z]:[\\/]/i.test(value)||/[<>:"|?*\x00-\x1f]/.test(value.slice(2)))return '';
  const p=path.normalize(value);
  if(p.split('\\').slice(1).some(v=>/^(con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:[ .]|$)/i.test(v)))return '';
  return p;
}
function settings(raw={},presets,imageDir) {
  const s=defIsland();
  for(const k of ['clipboardEnabled','clipboardAlerts','stickerGlobal','stickerPixelated','shelfAutoRemove','music','autoMusic','autoFps','alerts','trackAlerts','timerAlerts','coverColor','osdAlerts','tutorialDone','otpAlerts'])if(typeof raw[k]==='boolean')s[k]=raw[k];
  for(const [key,values] of Object.entries({edge:['top','left','right'],form:['capsule','strip','notch','split'],style:['workbench','glow','pixel','terminal','vinyl'],trigger:['hover','click','double'],
    font:['Microsoft YaHei UI','SimSun','KaiTi','FangSong','Segoe UI','Consolas']}))if(values.includes(raw[key]))s[key]=raw[key];
  if(['hide','mini','show'].includes(raw.fullscreen))s.fullscreen=raw.fullscreen;
  else if(raw.avoid===false)s.fullscreen='show';else if(raw.miniFps)s.fullscreen='mini';
  for(const [k,min,max] of [['offset',-45,45],['delay',100,800],['gap',0,24],['op',20,100],['scale',80,135],['thickness',3,8]]){
    const value=k==='offset'&&Object.hasOwn(raw,'avoid')?Math.round(raw.offset*.45):raw[k];
    s[k]=limit(value,min,max,s[k]);
  }
  if(Number.isFinite(raw.r))s.r=limit(raw.r,10,34);
  for(const k of ['ac','bg'])if(/^#[0-9a-f]{6}$/i.test(raw[k]))s[k]=raw[k];
  s.stickerScale=limit(raw.stickerScale,80,130,100);
  const ids=new Set(['none','cat','nyan','pudding','ghost']);
  for(const item of Array.isArray(raw.customStickers)?raw.customStickers:[]){
    if(typeof item?.id!=='string'||!/^custom_[a-z0-9_-]{4,32}$/i.test(item.id)||ids.has(item.id)||!require('./stickers').managedSticker(item.src,imageDir))continue;
    ids.add(item.id);s.customStickers.push({id:item.id,name:String(item.name||'贴纸').slice(0,24),src:item.src});
    if(s.customStickers.length===16)break;
  }
  if(ids.has(raw.sticker))s.sticker=raw.sticker;
  const mailSeen=new Set();
  for(const m of Array.isArray(raw.mailboxes)?raw.mailboxes:[]){
    const id=typeof m?.id==='string'&&/^[a-z0-9_-]{4,40}$/i.test(m.id)?m.id:'';
    const email=typeof m?.email==='string'?m.email.trim().slice(0,128):'';
    const host=typeof m?.host==='string'?m.host.trim().toLowerCase().slice(0,128):'';
    const port=Number.isInteger(m?.port)&&m.port>=1&&m.port<=65535?m.port:993;
    if(!id||!email||!host||mailSeen.has(email.toLowerCase()))continue;
    if(!/^[^\s@"'\\\x00-\x1f\x7f<>]{1,64}@[a-z0-9](?:[a-z0-9.-]{0,118}[a-z0-9])?\.[a-z]{2,24}$/i.test(email))continue;
    if(!/^(?:127\.0\.0\.1|localhost|[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+)$/i.test(host))continue;
    mailSeen.add(email.toLowerCase());
    s.mailboxes.push({id,email,host,port,enabled:m.enabled!==false});
    if(s.mailboxes.length===8)break;
  }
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
function remainingShelf(delivery){
  const {cfg,chosen,internal,accepted}=delivery;
  if(cfg.shelfAutoRemove===false)return cfg.shelf;
  const sent=new Set(chosen.filter(i=>!internal||accepted.has(path.normalize(i.p).replace(/\\+$/,'').toLowerCase())));
  return cfg.shelf.filter(i=>!sent.has(i));
}
function bounds(d,s) {
  const side=s.edge!=='top',z=s.scale/100;
  // Screen 和 BrowserWindow 均使用 DIP，Chromium 再按显示器 DPI 栅格化。
  const gap=s.form==='notch'?0:s.gap,card=s.style&&s.style!=='workbench';
  const padding=Math.max(64,64*z);
  const width=Math.min(d.width,Math.ceil(((side?(card?408:332):424)+(side?gap:0))*z+padding));
  const height=Math.min(d.height,Math.ceil(((side?276:204)+(side?0:gap))*z+padding));
  const along=side?d.height:d.width,extent=side?height:width;
  const start=Math.max(0,Math.min(along-extent,Math.round(along*(.5+s.offset/100)-extent/2)));
  return {x:d.x+(side?(s.edge==='right'?d.width-width:0):start),y:d.y+(side?start:0),width,height};
}
module.exports={defIsland,settings,bounds,localPath,limit,modes,selectCompact,remainingShelf};
