// 星叙主进程：桌面插件层、任务栏挂件、控制中心、托盘与系统数据
const { app, BrowserWindow, ipcMain, screen, Tray, Menu, nativeImage, shell, globalShortcut, dialog, net, powerMonitor } = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');
const { spawn, execFileSync } = require('child_process');
const { pathToFileURL, fileURLToPath } = require('url');

const VERSION = require('./package.json').version;
// UAC 只启动这两个无窗口子任务；不会创建托盘、读取用户配置或进入单实例分支。
if (process.argv.includes('--grant-fps-group') || process.argv.includes('--fps-helper')) {
  const args=process.argv;
  app.whenReady().then(async()=>{
    if(args.includes('--fps-helper'))return require('./fps-helper').helper(args);
    return require('./fps-win').grant(args.find(a=>a.startsWith('--sid='))?.slice(6)||'');
  }).then(code=>app.exit(code),()=>app.exit(1));
  return;
}
app.setName('星叙');
app.setAppUserModelId('online.xueluo.xingxu');
// 调试时可用 XX_UD 指定独立的数据目录，与正在运行的正式版互不影响
app.setPath('userData', process.env.XX_DEBUG && process.env.XX_UD ? process.env.XX_UD : path.join(app.getPath('appData'), 'XingXu'));
const UD = app.getPath('userData');
const CFG = path.join(UD, 'config.json');
const IMG = path.join(UD, 'img');
const LRC = path.join(UD, 'lyrics');
const TMP = path.join(UD, 'tmp');
[UD, IMG, LRC, TMP].forEach(d => fs.mkdirSync(d, { recursive: true }));

const TaskbarColor = require('./tbcolor');
const tbc = new TaskbarColor(path.join(UD, 'taskbar-backup.txt'));
const TTB = require('./ttb');
const ttb = new TTB(path.join(__dirname, 'ttb'), path.join(UD, 'ttb-backup.json'));

// 卸载程序调用：还原任务栏后退出
if (process.argv.includes('--restore-taskbar')) {
  try { tbc.restoreSync(); } catch (_) {}
  try { ttb.restore(true); } catch (_) {}
  app.exit(0);
}
if (!app.requestSingleInstanceLock()) app.exit(0);

const islandState=require('./island-state');
let island;
let N = null; // native，在 ready 后加载
const W = {}; // desk / deskTop / bar / cc
let S = null, tray = null;
let fps=null, fpsPage=false, lastDisplays='';
const HIDDEN = process.argv.includes('--hidden');

/* ---------------- 状态 ---------------- */
function defState() {
  const wa = screen.getPrimaryDisplay().workAreaSize;
  const R = Math.max(wa.width - 340, 700);
  const w = (type, x, y, ww, hh) => ({ id: uid(), type, x, y, w: ww, h: hh, vis: true, top: false, lock: false, s: { preset: null, op: 80, ac: null, bg: null, font: 'Microsoft YaHei UI', fs: 100, r: null } });
  const t = (type, zone, width) => ({ id: uid(), type, zone, width: width || 0, form: type === 'lyric' ? 'lyric' : 'icon-text', tc: '', bo: 0, font: 'Microsoft YaHei UI' });
  return {
    v: 1,
    island:islandState.settings({},validPresets),
    on: { island:false, widgets: true, tb: false, tbw: true, dlyric: true, tlyric: true },
    preset: 'classic',
    widgets: [
      w('clock', R, 24, 310, 140),
      w('weather', R, 180, 310, 180),
      w('calendar', R, 376, 310, 290),
      w('music', R - 380, 24, 360, 150),
      w('sys', R - 380, 190, 360, 190),
      w('todo', R - 380, 396, 360, 250),
      Object.assign(w('launch', R, 682, 310, 96), { items: [] }),
      Object.assign(w('lyrics', R - 760, 24, 360, 300), { vis: false }),
      Object.assign(w('fps', R - 760, 340, 250, 150), { vis: false }),
      Object.assign(w('sysentry', R - 760, 506, 320, 96), { vis: false }),
    ],
    tb: { fill: 'solid', c1: '#2a1f6e', c2: '#7a3e8e', angle: 90, op: 60, style: 'classic', ac: '#6c5ce7' },
    tbOff: { l: 0, r: 0 },
    tbw: [t('weather', 'right'), t('lyric', 'right', 240), t('sys', 'right')],
    ly: defLyricDefaults(),
    clock: { h24: true, sec: true },
    sysItems: { cpu: true, mem: true, disk: true, net: true },
    todos: [{ id:uid(), t: '右键桌面插件，切换样式或调整大小', d: false }, { id:uid(), t: '把桌面快捷方式拖进快捷启动 Dock', d: false }],
    settings: { auto: true, fullpause: true, city: '深圳', wxSrc:'cma', fpsDisp:'follow', fpsRecord:true, fpsAutoElevate:false },
  };
}
let _u = Date.now(); function uid() { return 'k' + (_u++).toString(36); }
// 已删除的任务栏挂件类型（音乐状态、快捷按钮）从旧配置中移除
const TBW_REMOVED = ['music', 'quick'];
// 任务栏已不支持的样式 / 填充方式，换成最接近的（TranslucentTB 在 Win11 上"模糊"与亚克力效果相同）
const TB_PRESET = require('./ui/taskbar-presets');
const TB_STYLE_MAP = { neu: 'classic', mono: 'dark', indigo: 'sand' };
const validPresets = new Set([...Object.keys(TB_PRESET), 'neu', 'mono']);
function defLyricDefaults(){return { mode: 'full', fs: 15, c: null, hc: null, op: 100, top: false, align: 'left', coverColor:false, trans:true, effects: { scroll: true, fade: true, hl: true, glow:true }, offset: 0 };}
function migrate(o) {
  const todoIds=new Set();
  for(const todo of o.todos||[]){
    if(typeof todo.id!=='string'||!todo.id||todoIds.has(todo.id))todo.id=require('crypto').randomUUID();
    todoIds.add(todo.id);
  }
  o.ly={...defLyricDefaults(),...o.ly};
  o.ly.coverColor=o.ly.coverColor===true;o.ly.trans=typeof o.ly.trans==='boolean'?o.ly.trans:true;
  o.ly.effects={...defLyricDefaults().effects,...o.ly.effects};
  o.ly.effects.glow=typeof o.ly.effects.glow==='boolean'?o.ly.effects.glow:true;
  o.on.island=o.on.island===true;
  o.island=islandState.settings(o.island||{},validPresets,IMG);
  if (!validPresets.has(o.preset)) o.preset = 'sand';
  for (const w of o.widgets || []) {
    if (w?.s?.preset != null && !validPresets.has(w.s.preset)) w.s.preset = 'sand';
  }
  o.settings ||= {};
  if(!['cma','openmeteo','wttr'].includes(o.settings.wxSrc))o.settings.wxSrc='cma';
  o.settings.fpsDisp ??= 'follow';
  o.settings.fpsRecord ??= true;
  o.settings.fpsAutoElevate ??= false;
  if (Array.isArray(o.tbw)) o.tbw = o.tbw.filter(w => w && !TBW_REMOVED.includes(w.type));
  if (o.tb) {
    if (o.tb.fill === 'blur') o.tb.fill = 'translucent';
    const style = o.tb.style;
    const mapped = Object.hasOwn(TB_STYLE_MAP, style) ? TB_STYLE_MAP[style] : style;
    o.tb.style = Object.hasOwn(TB_PRESET, mapped) ? mapped : 'sand';
    if (o.tb.style === 'sand' && style !== 'sand') Object.assign(o.tb, TB_PRESET.sand);
  }
  return o;
}
let imageCleanupEnabled = false;
function loadState() {
  try {
    const o = JSON.parse(fs.readFileSync(CFG, 'utf8'));
    if (o && o.v === 1) { imageCleanupEnabled = true; return migrate(o); }
  } catch (e) { imageCleanupEnabled = e.code === 'ENOENT'; }
  return defState();
}
// 上传与窗口提交配置是两条 IPC。先保护新图，直到引用已落盘；中途退出留下的图在下次启动时回收。
const pendingImages = new Set();
const managedImageExtension = /\.(jpe?g|png|gif|bmp|webp|avif|apng|svg|ico)$/i;
let lastImageRefs;
function collectImages() {
  if (!imageCleanupEnabled || !Array.isArray(S.widgets) || !S.settings) return;
  const refs = new Set();
  for (const value of [S.settings.frostImg, ...S.widgets.map(w => w?.s?.img), ...(S.island?.customStickers||[]).map(x=>x.src)]) {
    if (typeof value !== 'string' || !value) continue;
    const file = /^file:/i.test(value) ? fileURLToPath(value) : path.resolve(IMG, value);
    if (path.dirname(file).toLowerCase() === IMG.toLowerCase()) refs.add(path.basename(file).toLowerCase());
  }
  for (const name of refs) pendingImages.delete(name);
  const key = JSON.stringify([...refs].sort());
  if (key === lastImageRefs || fs.lstatSync(IMG).isSymbolicLink()) return;
  let complete = true;
  for (const entry of fs.readdirSync(IMG, { withFileTypes: true })) {
    const name = entry.name.toLowerCase();
    if (!entry.isFile() || !managedImageExtension.test(name) || refs.has(name) || pendingImages.has(name)) continue;
    try { fs.unlinkSync(path.join(IMG, entry.name)); }
    catch (e) { if (e.code !== 'ENOENT') complete = false; }
  }
  lastImageRefs = complete ? key : undefined;
}
const {Undo,takeEntries}=require('./undo');
const undo=new Undo(()=>{if(!quitting)setImmediate(()=>{if(!quitting){syncLayers();saveState();}});});
let saveTimer = null;
function flushState() {
  clearTimeout(saveTimer);
  if (!S) return;
  try {
    fs.writeFileSync(CFG + '.tmp', JSON.stringify(S));
    fs.renameSync(CFG + '.tmp', CFG);
    if(undo.actions.size)return; // 短暂保留撤销条目使用的图片和图标。
    collectImages();
    if(imageCleanupEnabled && fps && !fps.history.error)collectIcons(S,fps.history.rows,fps.round);
  } catch (e) { console.error(e); }
}
function saveState() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(flushState, 400);
}

function islandView(s){
  const {mailboxes:_,...isl}=s.island;
  return {preset:s.preset,island:isl,todos:s.todos,settings:{city:s.settings.city},ly:s.ly};
}
function broadcast(ch, data, exceptWc) {
  for(const [role,b] of Object.entries(W)){
    if(!b||b.isDestroyed()||b.webContents===exceptWc)continue;
    if(role==='island'&&(ch==='media'||ch==='lyrics')&&!S.island.music)continue;
    b.webContents.send(ch,role==='island'&&ch==='state'?islandView(data):data);
  }
}
// 壁纸副本：玻璃风格插件用它绘制磨砂背景（透明窗口无法直接模糊真实桌面）
// 来源优先级：Wallpaper Engine 当前壁纸（按插件所在显示器）> 系统壁纸
const walls=new Map();
let wallBusy=false;
const VID_EXT = /\.(mp4|webm|mkv|avi|mov|wmv|gif)$/i;
// 读取 Wallpaper Engine 配置，返回插件所在显示器正在使用的壁纸文件
let weExe = '', weAt = 0;
function wallpaperEngineFile(d) {
  if (Date.now() - weAt > 30e3) { weAt = Date.now(); try { weExe = N.processPath(['wallpaper32.exe', 'wallpaper64.exe']); } catch (_) { weExe = ''; } }
  if (!weExe) return '';
  let cfg;
  try { cfg = JSON.parse(fs.readFileSync(path.join(path.dirname(weExe), 'config.json'), 'utf8')); } catch (_) { return ''; }
  const users = Object.keys(cfg).filter(k => cfg[k] && cfg[k].general && cfg[k].general.wallpaperconfig);
  const u = users.includes(os.userInfo().username) ? os.userInfo().username : users[0];
  const sel = u && cfg[u].general.wallpaperconfig.selectedwallpapers;
  if (!sel) return '';
  const c = screen.dipToScreenPoint({ x: d.bounds.x + d.bounds.width / 2, y: d.bounds.y + d.bounds.height / 2 });
  const m = N.monitorIds(c.x, c.y);
  if (!m) return '';
  const keys = [...m.ids, m.dev].map(k => k.replace(/\\/g, '/'));
  for (const k of keys) if (sel[k] && sel[k].file) return sel[k].file;
  return '';
}
// 场景 / 网页壁纸取工程里的预览图；视频与动图交给系统缩略图取一帧
function stillOf(file) {
  if (/\.(pkg|json|html?)$/i.test(file)) {
    const dir = path.dirname(file);
    let prev = '';
    try { prev = JSON.parse(fs.readFileSync(path.join(dir, 'project.json'), 'utf8')).preview || ''; } catch (_) {}
    for (const f of [prev, 'preview.jpg', 'preview.png', 'preview.gif']) if (f && fs.existsSync(path.join(dir, f))) return path.join(dir, f);
    return '';
  }
  return file;
}
let wallTimer=null,wallGeneration=0;
async function makeWallImage(src,id,slot){
  const video=VID_EXT.test(src);
  let img;
  try{img=await nativeImage.createThumbnailFromPath(path.normalize(src),{width:960,height:540});}catch{}
  if(!video&&(!img||img.isEmpty()))img=nativeImage.createFromPath(src);
  if(!img||img.isEmpty())return '';
  const {width,height}=img.getSize(),scale=Math.min(1,960/width,540/height);
  if(scale<1)img=img.resize({width:Math.max(1,Math.floor(width*scale)),height:Math.max(1,Math.floor(height*scale)),quality:'good'});
  const dst=path.join(TMP,'wall-'+id+'-'+slot+'.jpg');
  fs.writeFileSync(dst,img.toJPEG(85));return dst;
}
let wallDemand='';
function updateWallpaperDemand(){
  const wanted=new Set(),glass=p=>['glass','glass2','amber','liquid'].includes(p);
  if(S.settings.frost!==false&&!S.settings.frostImg){
    if(S.widgets.some(w=>visibleWidget(w)&&!w.s.img&&glass(w.s.preset||S.preset)))wanted.add(deskDisplay().id);
    if(S.on.island&&!S.island.bg&&glass(S.island.preset||S.preset))wanted.add(islandDisplay().id);
  }
  const key=[...wanted].sort().join(',');
  if(key===wallDemand)return;
  wallDemand=key;wallGeneration++;
  for(const id of walls.keys())if(!wanted.has(id))walls.delete(id);
  for(const id of wanted)if(!walls.has(id))walls.set(id,{key:'',url:'',slot:0});
  if(!wanted.size){clearInterval(wallTimer);wallTimer=null;}
  else{wallTimer??=setInterval(syncWallpaper,10000);syncWallpaper();}
  broadcast('env',env());island?.send();
}
async function syncWallpaper(){
  if(!wallTimer||wallBusy)return;
  wallBusy=true;
  const generation=wallGeneration;
  try{
    for(const [id,wall] of walls){
      const d=screen.getAllDisplays().find(d=>d.id===id);if(!d)continue;
      let src='';
      try{const we=wallpaperEngineFile(d);if(we)src=stillOf(we);}catch{}
      if(!src||!fs.existsSync(src))src=N.wallpaperPath()||'';
      if(!src||!fs.existsSync(src))src=path.join(app.getPath('appData'),'Microsoft','Windows','Themes','TranscodedWallpaper');
      const stat=fs.statSync(src,{throwIfNoEntry:false}),key=stat?src+'|'+stat.mtimeMs:'';
      if(key===wall.key)continue;
      const slot=1-wall.slot,dst=stat?await makeWallImage(src,id,slot):'';
      if(generation!==wallGeneration)break;
      Object.assign(wall,{key,slot,url:dst?pathToFileURL(dst).href+'?v='+Date.now():''});
      broadcast('env',env());island?.send();
    }
  }catch(e){if(DEBUG)console.warn('[wall]',e.message);}
  finally{wallBusy=false;if(generation!==wallGeneration)syncWallpaper();}
}
/* ---------------- 显示器：桌面插件与任务栏挂件可分别放在主屏或扩展屏 ---------------- */
// 设置值为 'primary' 或显示器 id；所选显示器断开时回到主屏
function displayFor(key) {
  if (key && key !== 'primary') { const d = screen.getAllDisplays().find(x => String(x.id) === String(key)); if (d) return d; }
  return screen.getPrimaryDisplay();
}
const deskDisplay = () => displayFor(S && S.settings.deskDisp);
const barDisplay = () => displayFor(S && S.settings.tbwDisp);
const islandDisplay=()=>S.island.display==='follow'?deskDisplay():displayFor(S.island.display);
function displayList() {
  const p = screen.getPrimaryDisplay().id;
  let n = 0;
  return screen.getAllDisplays().sort((a, b) => (b.id === p) - (a.id === p) || a.bounds.x - b.bounds.x)
    .map(d => ({ id: d.id === p ? 'primary' : String(d.id), primary: d.id === p, hz:screenHz(d), no: d.id === p ? 0 : ++n, label: d.label || '', w: Math.round(d.bounds.width * d.scaleFactor), h: Math.round(d.bounds.height * d.scaleFactor) }));
}
function screenHz(d){
  const p=screen.dipToScreenPoint({x:d.bounds.x+Math.floor(d.bounds.width/2),y:d.bounds.y+Math.floor(d.bounds.height/2)});
  const physical=N?.displayHz(p.x,p.y);
  return Math.round(physical>1?physical:d.displayFrequency>1?d.displayFrequency:60);
}
function env() {
  const d = deskDisplay();
  const displays=displayList(),hz=displays.find(x=>x.id===(d.id===screen.getPrimaryDisplay().id?'primary':String(d.id)))?.hz||60;
  return { version: VERSION, hz, paused:fullscreen.desk, wa: d.workArea, bounds: d.bounds, sysLight: tbc.systemLight(), wall: walls.get(d.id)?.url||'', tb: tbResult, displays, deskDisp: d.id === screen.getPrimaryDisplay().id ? 'primary' : String(d.id) };
}
// 工作区变化只更新窗口，桌面层按当前可用空间显示已保存的布局。
let deskKey = '';
function fitDesktopLayer(b, wa) {
  const fits = () => {
    const r = b.getBounds();
    return r.x === wa.x && r.y === wa.y && r.width === wa.width && r.height === wa.height;
  };
  if (fits()) return;
  b.setBounds(wa);
  // 跨屏时第一次移动会更新窗口 DPI，在目标屏上再次核对尺寸。
  if (!fits()) b.setBounds(wa);
}
function placeDesk() {
  const d = deskDisplay(), wa = d.workArea, key = JSON.stringify([d.id, d.scaleFactor, d.rotation, wa]);
  if (key === deskKey) return;
  const changed = deskKey !== '';
  deskKey = key;
  for (const k of ['desk', 'deskTop']) { const b = W[k]; if (b && !b.isDestroyed()) fitDesktopLayer(b, wa); }
  broadcast('env', env());
  if (W.desk && !W.desk.isDestroyed()) N.pinToDesktop(W.desk);
  if (changed) { updateWallpaperDemand(); }
}

/* ---------------- 窗口 ---------------- */
const DEBUG = !!process.env.XX_DEBUG;
function debugLog(b, tag) {
  if (!DEBUG) return;
  b.webContents.on('console-message', e => console.log(`[${tag}] ${e.level} ${e.message} (${e.lineNumber})`));
  b.webContents.on('render-process-gone', (_e, d) => console.log(`[${tag}] gone`, d));
}
const UI = f => path.join(__dirname, 'ui', f);
function visibleWidget(w){return S.on.widgets && w.vis && (w.type!=='lyrics'||S.on.dlyric);}
function topWidget(w){return w.top || (w.type==='lyrics' && S.ly.top);}
let topIdle=null;
function ensureDeskTop(){
  if(!W.deskTop)W.deskTop=overlay('deskTop');
  return W.deskTop;
}
function retireLayer(role){
  const b=W[role];if(!b)return;
  W[role]=null;
  if(!b.isDestroyed())b.close();
}
function updateTopIdle(){
  const b=W.deskTop;if(!b)return;
  if(S.widgets.some(w=>visibleWidget(w)&&topWidget(w))||b._hit.capture||b._folderPicker||b._pendingRelay||undo.holds(b.webContents.id)){
    clearTimeout(topIdle);topIdle=null;
  }else if(!topIdle){
    topIdle=setTimeout(()=>{topIdle=null;if(W.deskTop===b)retireLayer('deskTop');},3000);
  }
}
function syncLayers(){
  island.sync();
  const visible=S.widgets.filter(visibleWidget);
  if(visible.some(w=>!topWidget(w))){if(!W.desk)W.desk=overlay('desk');}else if(!W.desk||!undo.holds(W.desk.webContents.id))retireLayer('desk');
  if(visible.some(topWidget))ensureDeskTop();
  updateTopIdle();
  if(S.on.tbw&&S.tbw.some(w=>w.type!=='lyric'||S.on.tlyric)){
    if(!W.bar){barShown=false;W.bar=makeBar();}
  }else retireLayer('bar');
}
async function sendTop(ch,data){
  const b=ensureDeskTop();b._pendingRelay=(b._pendingRelay||0)+1;updateTopIdle();
  try{
    if(await b._loaded && b===W.deskTop&&!b.isDestroyed()){
      fitDesktopLayer(b, deskDisplay().workArea);
      b.webContents.send('relay:'+ch,data);
    }
  }
  finally{b._pendingRelay--;updateTopIdle();}
}
function overlay(role) {
  const wa = deskDisplay().workArea;
  const b = new BrowserWindow({
    x: wa.x, y: wa.y, width: wa.width, height: wa.height, show: false, frame: false, transparent: true, resizable: false, movable: false,
    minimizable: false, maximizable: false, fullscreenable: false, skipTaskbar: true, hasShadow: false, type: 'toolbar', alwaysOnTop: role === 'deskTop',
    webPreferences: { preload: path.join(__dirname, 'preload.js'), spellcheck:false, backgroundThrottling: false },
  });
  // 按需新建的窗口可能被 Windows 限制成主屏大小，此时工作区缓存没有变化。
  fitDesktopLayer(b, wa);
  b._loaded=b.loadFile(UI('desk.html'), { query: { role } }).then(()=>true,()=>false);
  b.on('closed',()=>{if(W[role]&&W[role]!==b)return;W[role]=null;if(role==='deskTop'){clearTimeout(topIdle);topIdle=null;W.desk?.webContents.send('relay:folderSource',null);}});
  debugLog(b, role);
  b.setIgnoreMouseEvents(true, { forward: true });
  b._ignore = true; b._hit = { rects: [], capture: false };
  b.once('ready-to-show', () => {
    if(b!==W[role])return;
    fitDesktopLayer(b, deskDisplay().workArea);
    if (role === 'desk') { N.pinToDesktop(b); hookBottom(b); }
    else b.setAlwaysOnTop(true, 'pop-up-menu');
    if(role==='desk'||!fullscreen.desk)b.showInactive();
  });
  if (role === 'desk') b.on('focus', () => N.pinToDesktop(b));
  if (role === 'deskTop') b.on('blur', () => dismissFolder(b));
  return b;
}
// 桌面层窗口始终压在普通窗口之下：层级变化后（WM_WINDOWPOSCHANGED）在下一轮事件循环里放回桌面层。
// 不直接改写 WINDOWPOS 内存：主题切换时系统会大量重排窗口，在钩子里读写原生指针会导致进程崩溃
function hookBottom(b) {
  let pending = false;
  try {
    b.hookWindowMessage(0x0047, () => {
      if (pending) return;
      pending = true;
      setImmediate(() => { pending = false; if (!b.isDestroyed()) N.pinToDesktop(b); });
    });
  } catch (e) { console.error('hook', e); }
}
function makeBar() {
  const b = new BrowserWindow({
    x: 0, y: 0, width: 400, height: 48, show: false, frame: false, transparent: true, resizable: false, movable: false, minimizable: false,
    maximizable: false, fullscreenable: false, skipTaskbar: true, hasShadow: false, focusable: false, type: 'toolbar', alwaysOnTop: true,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), spellcheck:false, backgroundThrottling: false },
  });
  b.loadFile(UI('bar.html'), { query: { role: 'bar' } });
  debugLog(b, 'bar');
  b.setIgnoreMouseEvents(true, { forward: true });
  b._ignore = true; b._hit = { rects: [], capture: false };
  b.on('closed',()=>{if(W.bar===b)W.bar=null;});
  b.once('ready-to-show', () => { if(b!==W.bar)return;b.setAlwaysOnTop(true, 'screen-saver');placeBar(); });
  return b;
}
function openCC(page) {
  if (W.cc && !W.cc.isDestroyed()) {
    if (W.cc.isMinimized()) W.cc.restore();
    W.cc.show(); W.cc.focus();
    if (page) W.cc.webContents.send('relay:go', page);
    return;
  }
  ccPage=page?.split(':')[0]||'home';
  const b = new BrowserWindow({
    width: 1000, height: 660, show: false, frame: false, backgroundColor: '#eceef1', resizable: false, maximizable: false, fullscreenable: false,
    title: '星叙 · 控制中心', icon: path.join(__dirname, 'icon.ico'),
    webPreferences: { preload: path.join(__dirname, 'preload.js'), spellcheck:false },
  });
  b.once('ready-to-show',()=>{
    if(b!==W.cc)return;
    b.show();
    // Windows 隐藏启动可覆盖首次 ShowWindow 请求。
    if(!b.isVisible()&&!b.isMinimized())b.show();
  });
  b.loadFile(UI('cc.html'), { query: { role: 'cc', page: page || '' } });
  debugLog(b, 'cc');
  const syncVisibility=()=>setImmediate(()=>{if(W.cc!==b||b.isDestroyed())return;if(fps)fps.page=fpsPage&&b.isVisible()&&!b.isMinimized();syncMedia();});
  for(const event of ['restore','minimize','show','hide'])b.on(event,syncVisibility);
  b.on('closed', () => { W.cc = null; fpsPage=false;if(fps)fps.page=false;syncMedia(); });
  W.cc = b;
}

/* ---------------- 鼠标穿透：光标在插件上时接收鼠标，其余区域穿透到桌面 ---------------- */
function dismissFolder(b) {
  if (b._hit.folder && !b._folderPicker) b.webContents.send('relay:dismissFolder', b._hit.folder);
}
function hitLoop() {
  if(island?.coach&&N.coachEscape())island.finishCoach(false);
  const pt = screen.getCursorScreenPoint();
  for (const k of ['desk', 'deskTop', 'bar', 'island']) {
    if(k==='island'&&island?.shelfPress){
      island.trackFile(pt);
      if(island.shelfPress)continue;
    }
    const b = W[k]; if (!b || b.isDestroyed() || !b.isVisible()) continue;
    const bb = b.getBounds(), x = pt.x - bb.x, y = pt.y - bb.y, h = b._hit;
    const inside = x >= 0 && y >= 0 && x < bb.width && y < bb.height;
    // 部分任务栏空白区域不会改变前台窗口。仅在文件夹展开时检查外部新按下的左键。
    if (k === 'deskTop' && h.folder) {
      const down = N.leftButtonDown();
      if (!inside && down && b._folderButton === false) dismissFolder(b);
      b._folderButton = down;
    } else b._folderButton = undefined;
    const want = k==='island' ? island.cursorInside(pt) : h.capture || (inside && h.rects.some(r => x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]));
    if (want === !b._ignore) continue;
    b._ignore = !want;
    if (want) b.setIgnoreMouseEvents(false); else b.setIgnoreMouseEvents(true, { forward: true });
  }
}

/* ---------------- 任务栏挂件位置 ---------------- */
let barShown = true;
// 扩展屏任务栏没有托盘区，右侧是时钟，为它留出空间（DIP）
const SECONDARY_CLOCK = 150;
const dipRect = r => screen.screenToDipRect(null, { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top });
function placeBar() {
  const b = W.bar; if (!b || b.isDestroyed()) return;
  const d = barDisplay(), db = d.bounds;
  const hide = () => { if (barShown) { b.hide(); barShown = false; } };
  if (!S.on.tbw || fullscreen.bar) return hide();
  let ti = null, bar = null;
  for (const t of N.taskbars()) {
    if (!t.bar) continue;
    const r = dipRect(t.bar), cx = r.x + r.width / 2, cy = r.y + r.height / 2;
    if (cx >= db.x && cx < db.x + db.width && cy >= db.y && cy < db.y + db.height) { ti = t; bar = r; break; }
  }
  // 仅支持水平任务栏（底部 / 顶部）
  if (!ti || bar.width < bar.height || bar.height > 120) return hide();
  const right = ti.tray ? dipRect(ti.tray).x : bar.x + bar.width - SECONDARY_CLOCK;
  const r = { x: Math.round(bar.x), y: Math.round(bar.y), width: Math.max(100, Math.round(right - bar.x)), height: Math.round(bar.height) };
  const cur = b.getBounds();
  if (cur.x !== r.x || cur.y !== r.y || cur.width !== r.width || cur.height !== r.height) { b.setBounds(r); b.setBounds(r); }
  if (!barShown) { b.showInactive(); barShown = true; }
  N.bringTopmost(b);
}

/* ---------------- 全屏检测 ---------------- */
// 分别检测插件所在屏与挂件所在屏是否有全屏应用
const fullscreen = { desk: false, bar: false };
function isFull(d) { const sb = screen.dipToScreenRect(null, d.bounds); return !!(S.settings.fullpause && N.foregroundFullscreen({ left: sb.x, top: sb.y, right: sb.x + sb.width, bottom: sb.y + sb.height })); }
function fullLoop() {
  island.checkFull();
  const fd = isFull(deskDisplay()), fb = isFull(barDisplay());
  if (fb !== fullscreen.bar) { fullscreen.bar = fb; placeBar(); }
  syncTopVisibility(fd);
  if (fd === fullscreen.desk) return;
  fullscreen.desk = fd;
  broadcast('pause', fd);
}
function syncTopVisibility(paused){
  const b=W.deskTop;if(!b||b.isDestroyed())return;
  const visible=!paused || (S.on.widgets && S.widgets.some(w=>w.vis&&w.top&&w.type==='fps'));
  if(visible!==b.isVisible()){if(visible)b.showInactive();else b.hide();}
}

/* ---------------- 系统资源 ---------------- */
let lastCpu = os.cpus(), netPrev = null;
function sysLoop() {
  const c = os.cpus();
  let idle = 0, total = 0;
  c.forEach((x, i) => { const p = lastCpu[i] || x; for (const k in x.times) total += x.times[k] - p.times[k]; idle += x.times.idle - p.times.idle; });
  lastCpu = c;
  const cpu = total ? (1 - idle / total) * 100 : 0;
  const mem = (1 - os.freemem() / os.totalmem()) * 100;
  let disk = 0;
  try { const st = fs.statfsSync(process.env.SystemDrive + '\\'); disk = (1 - st.bavail / st.blocks) * 100; } catch (_) {}
  const now=performance.now(),rows=N.networkCounters();
  let down=0,up=0;
  if(rows && netPrev){
    const seconds=(now-netPrev.at)/1000;
    for(const [id,row] of rows){
      const old=netPrev.rows.get(id);
      if(old && seconds>0){down+=Number(row.rx>=old.rx?row.rx-old.rx:0n)/seconds;up+=Number(row.tx>=old.tx?row.tx-old.tx:0n)/seconds;}
    }
  }
  netPrev=rows?{rows,at:now}:null;
  broadcast('sys', { cpu, mem, disk, down, up });
}

/* ---------------- 媒体（SMTC 助手） ---------------- */
let media = null, mediaProc = null, mediaKey = '';
const coverSamples=new Map();
let coverSession=Date.now();
function clearMediaCover(){
  // SMTC reuses the same local image files across playback sessions.
  coverSession++;coverSamples.clear();
}
let ccPage='home',mediaRetry=null;
function needsMedia(){
  return !quitting && (S.on.island&&S.island.music || S.widgets.some(w=>visibleWidget(w)&&(w.type==='music'||w.type==='lyrics')) ||
    S.on.tbw&&S.on.tlyric&&S.tbw.some(w=>w.type==='lyric') ||
    W.cc?.isVisible()&&!W.cc.isMinimized()&&['home','music'].includes(ccPage));
}
function syncMedia(){
  if(needsMedia()){if(!mediaProc&&!mediaRetry)startMedia();return;}
  clearTimeout(mediaRetry);mediaRetry=null;
  if(!mediaProc&&!media&&!lyr.key)return;
  const child=mediaProc;mediaProc=null;child?.kill();
  clearMediaCover();media=null;mediaKey='';clock=null;hint=null;tl=null;lyr={key:'',list:[],idx:0};
  broadcast('media',null);sendLyrics();
}
function startMedia() {
  const ps = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
  const child=mediaProc = spawn(ps, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', path.join(__dirname, 'media.ps1'), '-thumbDir', TMP], { windowsHide: true });
  let buf = '';
  mediaProc.stdout.setEncoding('utf8');
  mediaProc.stdout.on('data', d => {
    if(child!==mediaProc)return;
    buf += d; let i;
    while ((i = buf.indexOf('\n')) >= 0) { const l = buf.slice(0, i).trim(); buf = buf.slice(i + 1); if (l) onMediaLine(l); }
  });
  child.stdin.on('error',()=>{});
  child.on('error',e=>{if(DEBUG)console.log('[media]',e.message);});
  child.once('close',()=>{
    if(mediaProc!==child)return;
    clearMediaCover();mediaProc=null;
    if(needsMedia())mediaRetry=setTimeout(()=>{mediaRetry=null;syncMedia();},3000);
  });
}
function onMediaLine(l) {
  let o; try { o = JSON.parse(l); } catch (_) { return; }
  if(Object.hasOwn(o,'seek')){
    if(seekHint&&Math.abs(o.seek-seekHint.target)<.001&&!o.accepted){
      const sender=seekHint.sender;seekHint=null;clock=null;tl=null;
      if(!sender.isDestroyed())sender.send('relay:feedback','播放器未接受进度跳转');
    }
    return;
  }
  const m = o.media;
  if(media?.thumbUrl&&!m?.thumb)clearMediaCover();
  if (!m) { if (media) { media = null; mediaKey = ''; seekHint=null;clock=null; broadcast('media', null); } return; }
  m.thumbUrl = m.thumb ? pathToFileURL(m.thumb).href + '?t=' + encodeURIComponent(m.title + m.artist) + '&session=' + coverSession : '';
  smoothMedia(m);
  media = m;
  broadcast('media', m);
  const key = m.title + '|' + m.artist;
  if (key !== mediaKey) { if(S.on.island&&S.island.music&&S.island.trackAlerts)island.notice({kind:'track',title:m.title,artist:m.artist,cover:m.thumbUrl},3200); mediaKey = key; findLyrics(m); }
}

// 本地进度时钟：QQ 音乐等播放器的状态和时间轴更新滞后、有抖动，用自己的时钟平滑，只在明显跳变（拖动进度）时采用上报值
let clock = null, hint = null, tl = null, seekHint=null;
function smoothMedia(m) {
  const now = Date.now(), key = m.title + '|' + m.artist;
  // 播放状态以时间轴为准：QQ 音乐的播放 / 暂停状态要晚约 10 秒才更新，但时间轴每秒都在走
  if (m.upd > 0) {
    if (!tl || tl.key !== key) tl = { key, pos: m.pos, upd: m.upd, adv: 0, live: false };
    else if (m.upd !== tl.upd) {
      const d = m.pos - tl.pos, dt = (m.upd - tl.upd) / 1000;
      if (d > 0.2 && d < dt + 3) { tl.adv = now; tl.live = true; }
      tl.pos = m.pos; tl.upd = m.upd;
    }
    if (tl.live) m.playing = now - tl.adv < 3000;
  }
  if (hint && (now > hint.until || hint.key !== key || m.playing === hint.playing)) hint = null;
  if (hint) m.playing = hint.playing; // 刚点了播放 / 暂停，播放器还没报上来
  const pred = clock && clock.key === key ? clock.pos + (clock.playing ? (now - clock.t) / 1000 : 0) : null;
  const fresh = m.upd > 0 && now - m.upd < 3000;
  let pos = m.pos;
  const seeking=seekHint&&seekHint.key===key&&now<=seekHint.until&&pred!=null;
  if(seeking&&Math.abs(m.pos-pred)>1.6)pos=pred;
  else if (hint && pred != null) pos = pred;
  else if (m.playing) {
    if (pred != null && (!fresh || Math.abs(pos - pred) < 1.5)) pos = pred;
    else if (pred == null && !fresh && m.upd > 0) pos += Math.max(0, (now - m.upd) / 1000); // 不更新时间轴的播放器
  }
  if(seekHint&&(!seeking||Math.abs(m.pos-pred)<=1.6)){
    if(!seeking&&seekHint.key===key)pos=m.pos;
    seekHint=null;
  }
  if (m.dur > 0) pos = Math.min(m.dur, Math.max(0, pos));
  clock = { key, pos, playing: m.playing, t: now };
  m.pos = pos; m.at = now;
}
/* ---------------- 歌词：本地绑定 → 网易云 → LRCLIB ---------------- */
let lyr = { key: '', list: [], idx: 0 };
const lrcFile = key => path.join(LRC, Buffer.from(key).toString('base64url').slice(0, 120) + '.lrc');
// 先走 Electron 网络栈（跟随系统代理），失败再用 Node 直连
async function getJSON(url) {
  const opt = () => ({ headers: { 'User-Agent': 'Mozilla/5.0 XingXu/' + VERSION }, signal: AbortSignal.timeout(8000) });
  let r;
  try { r = await net.fetch(url, opt()); } catch (e) { if (DEBUG) console.log('net.fetch', url, e.message); r = await fetch(url, opt()); }
  if (!r.ok) throw new Error('HTTP ' + r.status);
  return r.json();
}
async function findLyrics(m) {
  const key = m.title + '|' + m.artist;
  lyr = { key, list: [], idx: 0 };
  sendLyrics();
  try { const t = fs.readFileSync(lrcFile(key), 'utf8'); lyr.list.push({ src: '本地绑定', lrc: t }); sendLyrics(); return; } catch (_) {}
  // 只采用歌名相近的结果，避免匹配到无关歌曲
  const norm = s => String(s || '').toLowerCase().replace(/\.(mp3|flac|wav|m4a|ogg|ape|aac|wma)$/i, '').replace(/[（(【\[].*?[)）】\]]/g, '').replace(/[\s\-_·.,，。!！?？'"]/g, '');
  const title = norm(m.title), artist = norm(m.artist);
  if (!title) { sendLyrics(); return; }
  const q = (m.title.replace(/\.(mp3|flac|wav|m4a|ogg|ape|aac|wma)$/i, '') + ' ' + (m.artist || '')).trim();
  const near = (a, b) => a && b && (a === b || (Math.min(a.length, b.length) >= 2 && (a.includes(b) || b.includes(a))));
  try {
    const r = await getJSON('https://music.163.com/api/search/get/web?type=1&limit=10&s=' + encodeURIComponent(q));
    const songs = ((r.result && r.result.songs) || [])
      .filter(s => near(norm(s.name), title))
      .map(s => ({ s, sc: artist && (s.artists || []).some(a => near(norm(a.name), artist)) ? 2 : 1 }))
      .sort((a, b) => b.sc - a.sc).map(x => x.s);
    for (const s of songs) {
      if (lyr.key !== key) return;
      try {
        const l = await getJSON('https://music.163.com/api/song/lyric?lv=-1&kv=-1&tv=-1&yv=-1&id=' + s.id);
        const t = l.yrc?.lyric || l.lrc?.lyric;
        if (lyr.key !== key) return;
        if (t && /\[\d+[:,]\d+/.test(t)) { lyr.list.push({ src: '网易云音乐 · ' + s.name + ' - ' + (s.artists || []).map(a => a.name).join('/'), tr:l.tlyric?.lyric||'', lrc: t }); if (lyr.list.length === 1) sendLyrics(); }
      } catch (_) {}
      if (lyr.list.length >= 3) break;
    }
  } catch (_) {}
  if (lyr.key !== key) return;
  if (!lyr.list.length) {
    try {
      const r = await getJSON('https://lrclib.net/api/search?track_name=' + encodeURIComponent(m.title) + '&artist_name=' + encodeURIComponent(m.artist || ''));
      if (lyr.key !== key) return;
      (r || []).filter(x => x.syncedLyrics && near(norm(x.trackName), title)).slice(0, 3).forEach(x => lyr.list.push({ src: 'LRCLIB · ' + x.trackName + ' - ' + x.artistName, lrc: x.syncedLyrics }));
    } catch (_) {}
  }
  sendLyrics();
}
function lyricsPayload() {
  const c = lyr.list[lyr.idx];
  return { key: lyr.key, lrc: c ? c.lrc : '', tr:c?.tr||'', src: c ? c.src : '', idx: lyr.idx, total: lyr.list.length, searching: !!lyr.key && !c };
}
function sendLyrics(){broadcast('lyrics',lyricsPayload());}

const {fetchCity}=require('./weather');
const weathers=Object.create(null);
// 用到的城市：默认城市 + 插件 / 挂件单独指定的城市
function weatherCities() {
  const set = new Set();
  const add = c => { c = String(c || '').trim(); if (c) set.add(c); };
  add(S.settings.city);
  S.widgets.forEach(w => { if (w.type === 'weather') add(w.city); });
  S.tbw.forEach(w => { if (w.type === 'weather') add(w.city); });
  return [...set];
}
const wxBusy=new Map();
let weatherSource;
async function fetchWeather(city,force){
  const old=weathers[city],src=weatherSource;
  if(wxBusy.has(city))return wxBusy.get(city);
  if(!force&&old&&Date.now()-old.at<(old.err?5:30)*60e3)return old;
  const ticket=Promise.resolve().then(async()=>{
  try{
    let r;
    try{r=await fetchCity(src,city,getJSON);}catch(e){if(DEBUG)console.log('[weather]',city,e.message);}
    if(wxBusy.get(city)!==ticket)return;
    if(!r && old&&!old.err)return {...old,err:'刷新失败，已保留上次天气'};
    const value=r&&!r.notFound?r:{city,err:r?.notFound?'未找到城市「'+city+'」':'天气获取失败，稍后重试'};
    const reading={...value,q:city,at:Date.now()};if(weatherCities().includes(city)){weathers[city]=reading;broadcast('weather',reading);}
    return reading;
  }finally{if(wxBusy.get(city)===ticket)wxBusy.delete(city);}
  });wxBusy.set(city,ticket);return ticket;
}
ipcMain.handle('weather:refresh',(e,city)=>{
  if(!trusted(e,'cc','desk','deskTop','bar')||typeof city!=='string'||city.length>80||!city.trim())return null;
  if(!trusted(e,'cc')&&!weatherCities().includes(city.trim()))return null;
  return fetchWeather(city.trim(),true);
});
function weatherLoop(force){
  if(weatherSource!==S.settings.wxSrc){
    weatherSource=S.settings.wxSrc;wxBusy.clear();
    for(const k of Object.keys(weathers))delete weathers[k];
    broadcast('weather',null);force=true;
  }
  weatherCities().forEach(c=>fetchWeather(c,force));
}

/* ---------------- 任务栏着色 ---------------- */
let tbKey = '', tbTimer = null, tbResult = null;
tbc.onDone = r => { tbResult = r; broadcast('env', env()); };
const useTTB = () => ttb.available();
function syncTaskbar() {
  const k = S.on.tb ? JSON.stringify([S.tb.c1, S.tb.fill, S.tb.op, !!S.settings.tbSysTheme, S.settings.tbFullNormal !== false]) : 'off';
  if (k === tbKey) return;
  clearTimeout(tbTimer);
  tbTimer = setTimeout(() => { tbKey = k; applyTaskbar(); }, 300);
}
async function applyTaskbar() {
  if (!useTTB()) { tbc.set(S.on.tb ? S.tb : null); return; } // 无 TranslucentTB 时退回注册表方式
  try {
    if (S.on.tb) {
      tbResult = ttb.apply(S.tb, { maxNormal: S.settings.tbFullNormal !== false, sysLight: tbc.systemLight() });
      if (S.settings.tbSysTheme && tbResult.light != null) tbc.setThemeOnly(tbResult.light).catch(() => {}); // 可选：同时切系统深浅色
      else if (tbc.hasBackup()) await tbc.restore();
    } else {
      ttb.restore();
      if (tbc.hasBackup()) await tbc.restore();
      tbResult = null;
    }
    broadcast('env', env());
  } catch (e) { if (DEBUG) console.log('[ttb]', e && e.message); }
}
// 显示器变化或唤醒后，TranslucentTB 常常只剩主屏生效：等新的任务栏布局稳定后重启 TTB 重新接管全部屏幕
let healTimer = null, healing = false;
function healTaskbar() {
  if (!S.on.tb || !useTTB()) return;
  clearTimeout(healTimer);
  healTimer = setTimeout(async () => {
    if (healing || !S.on.tb) return;
    healing = true;
    try { tbResult = await ttb.reapply(S.tb, { maxNormal: S.settings.tbFullNormal !== false, sysLight: tbc.systemLight() }); broadcast('env', env()); }
    catch (e) { if (DEBUG) console.log('[ttb] heal', e && e.message); }
    healing = false;
  }, 5000);
}
// 退出时交给独立进程还原任务栏，不拖慢退出
function restoreTaskbarDetached() {
  try { ttb.restore(true); } catch (_) {} // TTB 还原很快，直接内联
  if (!tbc.hasBackup()) return;
  const args = app.isPackaged ? ['--restore-taskbar'] : [app.getAppPath(), '--restore-taskbar'];
  try { spawn(process.execPath, args, { detached: true, stdio: 'ignore', windowsHide: true }).unref(); } catch (_) {}
}

/* ---------------- 托盘与快捷键 ---------------- */
function buildTray() {
  if (!tray) {
    tray = new Tray(path.join(__dirname, 'icon.ico'));
    tray.setToolTip('星叙');
    tray.on('click', () => openCC());
  }
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: '打开控制中心', click: () => openCC() },
    { type: 'separator' },
    { label: '显示灵动岛', type:'checkbox', checked:S.on.island, click:()=>toggle('island') },
    { label: '显示桌面插件', type: 'checkbox', checked: S.on.widgets, click: () => toggle('widgets') },
    { label: '任务栏美化', type: 'checkbox', checked: S.on.tb, click: () => toggle('tb') },
    { label: '任务栏挂件', type: 'checkbox', checked: S.on.tbw, click: () => toggle('tbw') },
    { type: 'separator' },
    { label: '开机自启动', type: 'checkbox', checked: S.settings.auto, click: () => { S.settings.auto = !S.settings.auto; applyState(null); } },
    { label: '退出星叙', click: () => app.quit() },
  ]));
}
function toggle(k) { S.on[k] = !S.on[k]; applyState(null); }
function applyState(fromWc) {
  syncLayers();syncMedia();updateWallpaperDemand();
  if(fullscreen.desk)syncTopVisibility(true);
  saveState();
  broadcast('state', S, fromWc);
  syncTaskbar();
  placeDesk();
  placeBar();
  buildTray();
  if (app.isPackaged) app.setLoginItemSettings({ openAtLogin: !!S.settings.auto, path: process.execPath, args: ['--hidden'], name: 'XingXu' });
  weatherLoop(false); // 只获取新出现的城市
}
function shortcuts() {
  const reg = (acc, fn) => { try { globalShortcut.register(acc, fn); } catch (_) {} };
  reg('Alt+Shift+I',()=>toggle('island'));
  reg('Alt+Shift+D', () => toggle('widgets'));
  reg('Alt+Shift+T', () => toggle('tb'));
  reg('Alt+Shift+L', () => { const w = S.widgets.find(x => x.type === 'lyrics'); if (w) { w.lock = !w.lock; applyState(null); } });
}

/* ---------------- IPC ---------------- */
function resetIsland(){ S.island={...islandState.defIsland(),shelf:S.island.shelf,customStickers:S.island.customStickers,mailboxes:S.island.mailboxes};S.on.island=true;applyState(null); }
ipcMain.on('island:configure',(e,{key,value})=>{
  if(!trusted(e,'cc'))return;
  if(key==='reset'){resetIsland();return;}
  if(key==='enabled')S.on.island=value===true;
  else if(Object.hasOwn(S.island,key)&&!['shelf','timer','mailboxes','customStickers'].includes(key)){
    const clean=islandState.settings({...S.island,[key]:value},validPresets,IMG);
    S.island[key]=clean[key];
  }else return;
  applyState(e.sender);
});
function trusted(e,...roles){
  return e.senderFrame===e.sender.mainFrame&&roles.some(k=>W[k]?.webContents===e.sender);
}
ipcMain.on('island:drop-receipt',(e,token,widget,paths)=>{
  if(trusted(e,'desk','deskTop'))island?.receipt(e.sender.id,token,widget,paths);
});
ipcMain.handle('edit:remove',(e,kind,arg={})=>{
  if(!trusted(e,'desk','deskTop','cc','island')||!arg||typeof arg!=='object')return false;
  const owner=e.sender.id;let restore;
  const desktop=trusted(e,'desk','deskTop','cc');
  if(kind==='widget'&&desktop){
    restore=takeEntries(S.widgets,w=>w.id===arg.id,()=>S.widgets,w=>w.id);
  }else if(kind==='item'&&desktop){
    const box=()=>S.widgets.find(w=>w.id===arg.id&&['folder','organizer','launch'].includes(w.type));
    if(box()?.items)restore=takeEntries(box().items,i=>i.p===arg.path,()=>box()?.items,i=>i.p);
  }else if(kind==='shelf'&&trusted(e,'cc','island')){
    let paths;
    if(Object.hasOwn(arg,'paths')){
      if(!Array.isArray(arg.paths)||arg.paths.length>24||!arg.paths.every(p=>typeof p==='string'))return false;
      paths=new Set(arg.paths.map(p=>p.toLowerCase()));
    }
    restore=takeEntries(S.island.shelf,item=>!paths||paths.has(item.p.toLowerCase()),()=>S.island.shelf,item=>item.p.toLowerCase(),24);
  }else if(kind==='todo'){
    restore=takeEntries(S.todos,(t,i)=>i===arg.i&&t.t===arg.t&&(!arg.id||t.id===arg.id),()=>S.todos,t=>t.id);
  }else if(kind==='tbw'&&trusted(e,'cc')){
    restore=takeEntries(S.tbw,w=>w.id===arg.id,()=>S.tbw,w=>w.id);
  }else if(kind==='completed'){
    restore=takeEntries(S.todos,t=>t.d,()=>S.todos);
  }else if(kind==='history'&&trusted(e,'cc')){
    const rows=fps.history.rows.filter(r=>arg.id===null||r.id===arg.id);
    if(rows.length){fps.history.remove(arg.id);restore=()=>fps.history.restore(rows);sendFps();}
  }
  if(!restore)return false;
  const token=undo.remember(owner,restore);applyState(null);return token;
});
ipcMain.handle('edit:undo',(e,token)=>{
  if(!trusted(e,'desk','deskTop','cc','island')||!undo.restore(e.sender.id,token))return false;
  applyState(null);sendFps();return true;
});
ipcMain.on('island:todos',e=>{
  if(!trusted(e,'bar'))return;
  if(!S.on.island||!W.island){openCC('home');return;}
  island.noticePanel=true;island.visibility();
  const b=W.island,open=()=>{if(W.island===b)b.webContents.send('relay:focusTodos');};
  if(b.webContents.isLoading())b.webContents.once('did-finish-load',open);else open();
});
// Share the first interested renderer's 48px canvas sample across desktop, bar and island.
ipcMain.handle('cover:seed',(e,url)=>{
  if(!trusted(e,'desk','deskTop','bar','island','cc')||!media?.thumbUrl||url!==media.thumbUrl)return null;
  if(!coverSamples.has(url)){
    const job=e.sender.executeJavaScript('CoverColor.sample('+JSON.stringify(url)+')').then(seed=>
      typeof seed==='string'&&/^#[0-9a-f]{6}$/i.test(seed)?seed:null).catch(()=>{coverSamples.delete(url);return null;});
    coverSamples.set(url,job);if(coverSamples.size>16)coverSamples.delete(coverSamples.keys().next().value);
  }
  return coverSamples.get(url);
});
ipcMain.on('state:get', e => { e.returnValue = e.sender===W.island?.webContents?islandView(S):S; });
ipcMain.on('state:set', (e, s, followGlobal) => {
  if (!s || s.v !== 1) return;
  // 其他窗口可能仍持有拖动前的快照。已有插件的位置只由桌面拖动更新。
  const positions = new Map(S.widgets.map(w => [w.id, w]));
  for (const w of s.widgets) {
    const saved = positions.get(w.id);
    if (saved) { w.x = saved.x; w.y = saved.y; }
  }
  const owned=S.island;
  s.on.island=S.on.island;
  S = migrate(s);
  S.island=owned;
  if(followGlobal===true&&trusted(e,'cc'))Object.assign(S.island,{preset:null,bg:null,ac:null});
  applyState(e.sender);
});
ipcMain.on('widget:geometry', (e, { id, x, y, w, h }) => {
  if (![W.desk, W.deskTop].some(b => b && !b.isDestroyed() && b.webContents === e.sender)) return;
  const widget = S.widgets.find(item => item.id === id);
  if (!widget || widget.lock || S.settings.lockAll) return;
  if (Number.isFinite(x) && Number.isFinite(y)) Object.assign(widget, { x, y });
  else if (Number.isFinite(w) && Number.isFinite(h) && w >= 80 && h >= 70) Object.assign(widget, { w, h });
  else return;
  flushState();
  broadcast('state', S);
});
ipcMain.on('env:get', e => {
  if(e.sender===W.island?.webContents){e.returnValue={...env(),media:S.island.music?media:null,lyrics:S.island.music?lyricsPayload():null,weathers};return;}
  e.returnValue = { ...env(), media, lyrics:lyricsPayload(), weathers };
});
ipcMain.on('relay', (e, { to, ch, data }) => {
  if (to === 'main') { if (ch === 'cc') openCC(data);
    if (ch === 'focusFolder' && e.sender === W.deskTop?.webContents && S.on.widgets && !fullscreen.desk && S.widgets.some(w => w.type === 'folder' && w.id === data && w.vis)) W.deskTop.focus();
    return; }
  if(to==='deskTop' && (ch==='folderExpand'||ch==='crop') && [W.desk,W.cc].some(w=>w?.webContents===e.sender)){
    const w=S.widgets.find(w=>w.id===(ch==='crop'?data:data?.id));
    if(w && (ch==='crop'?w.s?.img:w.type==='folder'&&visibleWidget(w)))sendTop(ch,data);
    return;
  }
  for (const k in W) { const b = W[k]; if (b && !b.isDestroyed() && b.webContents !== e.sender && (to === 'all' || to === k || (to === 'desks' && k.startsWith('desk')))) b.webContents.send('relay:' + ch, data); }
});
ipcMain.on('hit', (e, h) => { const b = BrowserWindow.fromWebContents(e.sender); if (b) { b._hit = h;if(b===W.deskTop)updateTopIdle();hitLoop(); } });
ipcMain.handle('folder:pick', async (e, token, kind) => {
  const b = W.deskTop;
  if (!b || e.sender !== b.webContents || !token || b._hit.folder !== token || b._folderPicker || !['cover','files'].includes(kind)) return [];
  const cover = kind === 'cover';
  b._folderPicker = true;
  try {
    const options = cover
      ? { title:'选择文件夹封面', properties:['openFile','dontAddToRecent'], filters:[{name:'图片',extensions:['jpg','jpeg','jfif','png','gif','webp','bmp','avif','svg','ico']}] }
      : { title:'添加文件', properties:['openFile','multiSelections','dontAddToRecent'] };
    const result = await dialog.showOpenDialog(b, options);
    if (result.canceled || b.isDestroyed() || b._hit.folder !== token) return [];
    return cover ? result.filePaths.map(p => pathToFileURL(p).href) : result.filePaths;
  } finally {
    b._folderPicker = false;updateTopIdle();
  }
});
ipcMain.on('media:seek',(e,{sec,key}={})=>{
  if(!trusted(e,'cc','desk','deskTop','island')||!mediaProc?.stdin.writable||!media||!Number.isFinite(sec)||sec<0||!(media.dur>0)||key!==mediaKey)return;
  const target=Math.min(media.dur,Math.round(sec*1000)/1000),now=Date.now();
  seekHint={key,target,until:now+8000,sender:e.sender};tl=null;
  clock={key,pos:target,t:now,playing:media.playing};media={...media,pos:target,at:now};
  mediaProc.stdin.write('seek:'+target+'\n');broadcast('media',media);
});
ipcMain.on('media:cmd', (e, c) => {
  if (!trusted(e,'desk','deskTop','cc','bar','island')||!mediaProc || !['play', 'next', 'prev'].includes(c)) return;
  mediaProc.stdin.write(c + '\n');
  // 先按预期状态显示，播放器的状态上报可能晚十秒左右
  if (c === 'play' && media) { hint = { key: media.title + '|' + media.artist, playing: !media.playing, until: Date.now() + 15000 }; const m = { ...media, upd: 0 }; smoothMedia(m); media = m; broadcast('media', m); }
});
ipcMain.handle('lyric:bind', (e, text) => {
  if (!trusted(e,'cc') || !lyr.key || typeof text!=='string' || !text.trim() || Buffer.byteLength(text,'utf8')>2*1024*1024) return false;
  fs.writeFileSync(lrcFile(lyr.key), text, 'utf8');
  lyr.list.unshift({ src: '本地绑定', lrc: text }); lyr.idx = 0; sendLyrics(); return true;
});
ipcMain.handle('lyric:next', () => { if (lyr.list.length > 1) { lyr.idx = (lyr.idx + 1) % lyr.list.length; sendLyrics(); } return lyr.list.length; });
ipcMain.handle('file:action',async(e,cmd,p)=>{
  if(!trusted(e,'desk','deskTop','cc','island')||!['open','reveal'].includes(cmd)||typeof p!=='string')return false;
  try{
    if(cmd==='open'){
      if(['shell:MyComputerFolder','shell:RecycleBinFolder','shell:Downloads'].includes(p)){spawn('explorer.exe',[p],{detached:true}).unref();return true;}
      if(['ms-settings:','ms-screenclip:'].includes(p)){await shell.openExternal(p);return true;}
      if(['control','calc'].includes(p)){spawn(p+'.exe',[],{detached:true}).unref();return true;}
    }
    const file=islandState.localPath(p);
    const known=S.island.shelf.some(i=>i.p===p)||S.widgets.some(w=>w.link?.p===p||w.items?.some(i=>i.p===p));
    if(!file||!known)return '无效的本地路径';
    const stat=fs.lstatSync(file,{throwIfNoEntry:false});
    if(!stat)return '目标文件已移动或不存在';
    if(!require('./periph-entry').safePath(file,N,stat.isDirectory()))return '无法访问此路径';
    if(cmd==='reveal'){shell.showItemInFolder(file);return true;}
    return (await shell.openPath(file))||true;
  }catch{return '无法访问目标文件';}
});
ipcMain.on('url', (_e, u) => { if (/^https:\/\//.test(u)) shell.openExternal(u); });
const { collectIcons, exportState, onIdleSweep }=require('./icon-cache');
const { fileIcon, iconEntry, refreshOrganizerIcons } = require('./file-icons');
ipcMain.handle('icon', (_e, p, withSizes) => withSizes ? iconEntry(p) : fileIcon(p));
ipcMain.handle('img:save', (_e, d) => {
  const m = /^data:image\/(\w+);base64,(.+)$/.exec(d || ''); if (!m) return '';
  const f = path.join(IMG, uid() + '.' + (m[1] === 'jpeg' ? 'jpg' : m[1]));
  fs.writeFileSync(f, Buffer.from(m[2], 'base64'), {flag:'wx'});
  pendingImages.add(path.basename(f).toLowerCase());
  return pathToFileURL(f).href;
});
ipcMain.on('win', (e, c) => {
  const b = BrowserWindow.fromWebContents(e.sender);
  if (c === 'min' && b) b.minimize();
  if (c === 'close' && b) b.close();
});
ipcMain.handle('cfg:export', async e => {
  const r = await dialog.showSaveDialog(BrowserWindow.fromWebContents(e.sender), { defaultPath: '星叙配置.json', filters: [{ name: 'JSON', extensions: ['json'] }] });
  if (r.canceled) return false;
  fs.writeFileSync(r.filePath, JSON.stringify(exportState(S), null, 2)); return true;
});
ipcMain.handle('cfg:import', async e => {
  const r = await dialog.showOpenDialog(BrowserWindow.fromWebContents(e.sender), { filters: [{ name: 'JSON', extensions: ['json'] }], properties: ['openFile'] });
  if (r.canceled) return null;
  try {
    const o = JSON.parse(fs.readFileSync(r.filePaths[0], 'utf8'));
    if (o.v !== 1 || !Array.isArray(o.widgets) || !o.settings) return false;
    const next = migrate(o);
    await refreshOrganizerIcons(next);
    undo.clear();S = next;island?.pruneMailSecrets();
    imageCleanupEnabled = true;
    applyState(null);
    return true;
  } catch (_) { return false; }
});
ipcMain.handle('cfg:reset', () => { undo.clear();island?.clearMailSecrets();S = defState(); fps?.history.load(); imageCleanupEnabled = true; applyState(null); return true; });
function sendFps(){
  let summary;
  for(const key of ['desk','deskTop','cc','island']){
    const b=W[key];if(!b||b.isDestroyed())continue;
    if(key==='island'||key==='cc'&&b.isVisible()&&!b.isMinimized()||(S.on.widgets&&key!=='cc'&&S.widgets.some(w=>w.vis&&w.type==='fps'&&!!w.top===(key==='deskTop'))))
      b.webContents.send('fps',key==='cc'&&fps.page?fps.snapshot(true):(summary??=fps.snapshot()));
  }
}
ipcMain.on('cc:page',(e,page)=>{
  if(e.sender!==W.cc?.webContents||!fps)return;
  ccPage=page;syncMedia();fpsPage=page==='fps';fps.page=fpsPage&&W.cc.isVisible()&&!W.cc.isMinimized();sendFps();
});
ipcMain.handle('fps:action',(e,cmd,id)=>{
  if(e.sender!==W.cc?.webContents || !fps)return;
  return fps.action(cmd,id);
});
ipcMain.on('quit', () => app.quit());
ipcMain.on('tb:heal', () => { clearTimeout(healTimer); healTimer = null; if (S.on.tb && useTTB() && !healing) { healing = true; ttb.reapply(S.tb, { maxNormal: S.settings.tbFullNormal !== false, sysLight: tbc.systemLight() }).then(r => { tbResult = r; broadcast('env', env()); }).catch(() => {}).finally(() => { healing = false; }); } });

/* ---------------- 生命周期 ---------------- */
let quitting = false;
app.on('second-instance', () => openCC());
app.whenReady().then(async () => {
  N = require('./native');
  S = loadState();
  onIdleSweep(flushState);
  if (await refreshOrganizerIcons(S)) flushState();
  fps=new (require('./fps'))(path.join(UD,'fps'),()=>S,sendFps,()=>fullscreen.desk,saveState);


  island=new (require('./island'))({windows:W,state:()=>S,native:N,updateHit:hitLoop,tempDir:TMP,imageDir:IMG,pendingImages,
    display:islandDisplay, wallpaper:()=>S.settings.frost===false?'':S.settings.frostImg||walls.get(islandDisplay().id)?.url||'',
    configure:(key,value)=>{if(key==='reset')resetIsland();else if(key==='settings')openCC('island');else if(key==='hide')toggle('island');else{S.island[key]=value;applyState(null);}},
    changed:kind=>{if(kind==='images')lastImageRefs=undefined;saveState();broadcast('state',S);},fit:fitDesktopLayer});
  island.pruneMailSecrets();
  shortcuts();

  applyState(null);
  if (!HIDDEN) openCC();
  let osdTick=0;
  setInterval(()=>{
    hitLoop();
    if(!S.on.island||!S.island.osdAlerts||island.sleeping)return;
    osdTick=(osdTick+1)%28;
    if(osdTick%4===0)island.pollLocks();
    if(osdTick%14===0)island.pollAudio();
  },33);
  setInterval(placeBar, 1000);
  setInterval(fullLoop, 1500);
  setInterval(()=>{const key=JSON.stringify(displayList());if(key!==lastDisplays){lastDisplays=key;broadcast('env',env());}},3000);
  setInterval(sysLoop, 1000);
  setInterval(() => weatherLoop(false), 5 * 60e3);
  setInterval(() => { if (W.desk && !W.desk.isDestroyed()) N.pinToDesktop(W.desk); }, 2000);
  weatherLoop(true);
  // 调试：按脚本改状态（仅 XX_DEBUG 且指定 XX_DRIVE 时）
  if (DEBUG && process.env.XX_DRIVE) require(process.env.XX_DRIVE)({ get S() { return S; }, applyState, tbc });
  const onDisplays = () => { updateWallpaperDemand();island.place();island.checkFull(); deskKey = deskKey && 'x'; placeDesk(); placeBar(); healTaskbar(); };
  screen.on('display-metrics-changed', (_e, _d, m) => { if (m.some(x => x === 'bounds' || x === 'scaleFactor' || x === 'rotation')) onDisplays(); else { placeDesk(); placeBar(); } });
  screen.on('display-added', onDisplays);
  screen.on('display-removed', onDisplays);
  for(const [block,start,end] of [['lock','lock-screen','unlock-screen'],['sleep','suspend','resume']]){
    powerMonitor.on(start,()=>island.power(true,block));
    powerMonitor.on(end,()=>island.power(false,block));
  }
  powerMonitor.on('resume', ()=>{healTaskbar();island.finishTimer();island.checkFull();});
  powerMonitor.on('unlock-screen', healTaskbar);
});
if (DEBUG) {
  app.on('child-process-gone', (_e, d) => console.log('[child] gone', JSON.stringify(d)));
  process.on('uncaughtException', e => console.log('[main] uncaught', e && e.stack));
  process.on('exit', c => console.log('[main] exit', c));
}
app.on('window-all-closed', () => {}); // 常驻托盘
let cleanupDone=false;
app.on('before-quit', e => {
  if(cleanupDone)return;
  e.preventDefault();if(quitting)return;quitting=true;
  Promise.allSettled([fps?.close(),ttb.pendingShellLaunch?.done]).then(()=>{cleanupDone=true;app.quit();});
});
app.on('will-quit', () => {
  island?.stop();
  globalShortcut.unregisterAll();
  flushState();
  try { if (mediaProc) mediaProc.kill(); } catch (_) {}
  restoreTaskbarDetached();
});
