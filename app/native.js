// Win32 接口（koffi FFI）
const koffi = require('koffi');
const user32 = koffi.load('user32.dll');
const doubleClickTime=user32.func('uint32 __stdcall GetDoubleClickTime()');
const dwm = koffi.load('dwmapi.dll');

const HWND = koffi.pointer('HWND', koffi.opaque());
const addClipboardListener=user32.func('int __stdcall AddClipboardFormatListener(HWND)');
const removeClipboardListener=user32.func('int __stdcall RemoveClipboardFormatListener(HWND)');
const registerClipboardFormat=user32.func('uint32 __stdcall RegisterClipboardFormatW(str16)');
const hasClipboardFormat=user32.func('int __stdcall IsClipboardFormatAvailable(uint32)');
const clipboardFormats=new Map();
const clipboardEvents={
  listen(win){return !!addClipboardListener(hwndOf(win));},
  unlisten(win){removeClipboardListener(hwndOf(win));},
  sequence:user32.func('uint32 __stdcall GetClipboardSequenceNumber()'),
  has(format){
    if(typeof format==='string'){
      if(!clipboardFormats.has(format))clipboardFormats.set(format,registerClipboardFormat(format));
      format=clipboardFormats.get(format);
    }
    return !!format&&!!hasClipboardFormat(format);
  }
};
const RECT = koffi.struct('RECT', { left: 'long', top: 'long', right: 'long', bottom: 'long' });
const ACCENT = koffi.struct('ACCENT_POLICY', { AccentState: 'int', AccentFlags: 'int', GradientColor: 'uint32', AnimationId: 'int' });
const WCAD = koffi.struct('WINDOWCOMPOSITIONATTRIBDATA', { Attrib: 'int', pvData: koffi.pointer(ACCENT), cbData: 'size_t' });

const FindWindowW = user32.func('HWND __stdcall FindWindowW(str16 cls, str16 name)');
const FindWindowExW = user32.func('HWND __stdcall FindWindowExW(HWND parent, HWND after, str16 cls, str16 name)');
const SetWindowLongPtrW = user32.func('intptr __stdcall SetWindowLongPtrW(HWND h, int idx, intptr v)');
const GetWindowLongPtrW = user32.func('intptr __stdcall GetWindowLongPtrW(HWND h, int idx)');
const SetWindowPos = user32.func('bool __stdcall SetWindowPos(HWND h, intptr after, int x, int y, int cx, int cy, uint flags)');
const GetWindowRect = user32.func('bool __stdcall GetWindowRect(HWND h, _Out_ RECT *r)');
const GetForegroundWindow = user32.func('HWND __stdcall GetForegroundWindow()');
const GetAsyncKeyState = user32.func('short __stdcall GetAsyncKeyState(int key)');
const GetKeyState=user32.func('short __stdcall GetKeyState(int)');
function lockKeys(){return {caps:!!(GetKeyState(20)&1),num:!!(GetKeyState(144)&1)};}
function leftButtonDown() { return (GetAsyncKeyState(1) & 0x8000) !== 0; }
const GetSystemMetrics = user32.func('int __stdcall GetSystemMetrics(int index)');
function shelfDragHeld() {
  const primary = GetSystemMetrics(23 /* SM_SWAPBUTTON */) ? 2 : 1;
  return !!(GetAsyncKeyState(primary) & 0x8000) && !(GetAsyncKeyState(0x1b) & 0x8000);
}
const GetClassNameW = user32.func('int __stdcall GetClassNameW(HWND h, _Out_ uint16_t *buf, int n)');
const GetShellWindow = user32.func('HWND __stdcall GetShellWindow()');
const SetWindowCompositionAttribute = user32.func('bool __stdcall SetWindowCompositionAttribute(HWND h, WINDOWCOMPOSITIONATTRIBDATA *d)');
const SendMessageTimeoutW = user32.func('intptr __stdcall SendMessageTimeoutW(intptr h, uint msg, uintptr w, str16 l, uint flags, uint timeout, _Out_ uintptr *res)');
const MonitorFromWindow = user32.func('intptr __stdcall MonitorFromWindow(HWND h, uint flags)');
const DwmGetWindowAttribute = dwm.func('long __stdcall DwmGetWindowAttribute(HWND h, uint attr, _Out_ RECT *r, uint cb)');

const GWLP_HWNDPARENT = -8, GWL_EXSTYLE = -20;
const SWP_NOSIZE = 1, SWP_NOMOVE = 2, SWP_NOACTIVATE = 0x10;
const HWND_BOTTOM = 1, HWND_TOPMOST = -1;

function hwndOf(win) {
  const b = win.getNativeWindowHandle();
  return koffi.decode(b, HWND);
}
function addr(h) { return h ? Number(koffi.address(h)) : 0; }

const GetWindow = user32.func('HWND __stdcall GetWindow(HWND h, uint cmd)');
// 承载桌面图标的窗口：Progman，或开启壁纸动画 / 第三方壁纸时的某个 WorkerW
function iconsHost() {
  const pm = FindWindowW('Progman', null);
  if (pm && FindWindowExW(pm, null, 'SHELLDLL_DefView', null)) return pm;
  let w = null;
  while ((w = FindWindowExW(null, w, 'WorkerW', null))) if (FindWindowExW(w, null, 'SHELLDLL_DefView', null)) return w;
  return pm;
}
// 桌面层目标位置：紧贴在桌面图标窗口之上、所有普通窗口之下。
// 图标窗口上方若是管理员权限程序的窗口，SetWindowPos 会被拒绝（错误 5），需继续向上找一个可用的锚点
function pinToDesktop(win) {
  const h = hwndOf(win), self = addr(h);
  const host = iconsHost(); if (!host) return;
  let p = GetWindow(host, 3);
  for (let n = 0; p && n < 40; n++, p = GetWindow(p, 3)) {
    if (addr(p) === self) return;
    if (SetWindowPos(h, addr(p), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)) return;
  }
}
function unpinFromDesktop(win) { SetWindowLongPtrW(hwndOf(win), GWLP_HWNDPARENT, 0); }
function sendToBottom(win) {
  SetWindowPos(hwndOf(win), HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}
function bringTopmost(win) {
  SetWindowPos(hwndOf(win), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

function rectOf(h) { const r = {}; if (!h || !GetWindowRect(h, r)) return null; return r; }
function className(h) { const b = new Uint16Array(256); const n = GetClassNameW(h, b, 256); return String.fromCharCode(...b.slice(0, n)); }

// 任务栏与托盘区域（物理像素）
function taskbarInfo() {
  const tb = FindWindowW('Shell_TrayWnd', null);
  if (!tb) return null;
  const tray = FindWindowExW(tb, null, 'TrayNotifyWnd', null);
  return { bar: rectOf(tb), tray: rectOf(tray) };
}

// 全部任务栏：主屏 Shell_TrayWnd（带托盘区），扩展屏 Shell_SecondaryTrayWnd（无托盘，右侧为时钟）
function taskbars() {
  const out = [];
  const tb = FindWindowW('Shell_TrayWnd', null);
  if (tb) out.push({ primary: true, bar: rectOf(tb), tray: rectOf(FindWindowExW(tb, null, 'TrayNotifyWnd', null)) });
  let h = null;
  while ((h = FindWindowExW(null, h, 'Shell_SecondaryTrayWnd', null))) out.push({ primary: false, bar: rectOf(h), tray: null });
  return out;
}

// 前台窗口是否全屏（游戏 / 视频）
function foregroundFullscreen(screenRect) {
  const h = GetForegroundWindow();
  if (!h) return false;
  if (addr(h) === addr(GetShellWindow())) return false;
  const c = className(h);
  if (c === 'WorkerW' || c === 'Progman' || c === 'Shell_TrayWnd') return false;
  const r = rectOf(h);
  if (!r) return false;
  return r.left <= screenRect.left && r.top <= screenRect.top && r.right >= screenRect.right && r.bottom >= screenRect.bottom;
}

// SetWindowCompositionAttribute 任务栏着色（ACCENT 2 透明渐变 / 3 模糊 / 4 亚克力 / 0 关闭）
function setTaskbarAccent(state, abgr) {
  const list = [];
  const main = FindWindowW('Shell_TrayWnd', null);
  if (main) list.push(main);
  let s = null;
  while ((s = FindWindowExW(null, s, 'Shell_SecondaryTrayWnd', null))) list.push(s);
  const acc = { AccentState: state, AccentFlags: 2, GradientColor: abgr >>> 0, AnimationId: 0 };
  list.forEach(h => SetWindowCompositionAttribute(h, { Attrib: 19, pvData: acc, cbData: koffi.sizeof(ACCENT) }));
  return list.length;
}

// 广播系统颜色变更，让任务栏重新读取强调色设置
function broadcastColorChange() {
  const out = [0];
  SendMessageTimeoutW(0xffff, 0x001A, 0, 'ImmersiveColorSet', 2, 3000, out);
}
// 异步版本：交给独立进程广播（见 broadcast.js），主进程照常响应
function broadcastColorChangeAsync() {
  return new Promise(ok => {
    const { spawn } = require('child_process');
    const done = () => { clearTimeout(t); ok(); };
    let p;
    try { p = spawn(process.execPath, [require('path').join(__dirname, 'broadcast.js')], { env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' }, stdio: 'ignore', windowsHide: true }); }
    catch (_) { return ok(); }
    // 广播进程最多等 60 秒
    const t = setTimeout(() => { try { p.kill(); } catch (_) {} ok(); }, 60000);
    p.on('exit', done); p.on('error', done);
  });
}

// 当前系统壁纸路径
const SystemParametersInfoW = user32.func('bool __stdcall SystemParametersInfoW(uint act, uint p, _Out_ uint16_t *buf, uint ini)');
function wallpaperPath() {
  const b = new Uint16Array(520);
  if (!SystemParametersInfoW(0x73, 520, b, 0)) return '';
  let n = b.indexOf(0); if (n < 0) n = b.length;
  return String.fromCharCode(...b.slice(0, n));
}

// 某个屏幕点所在显示器的设备名（\\.\DISPLAY1）与接口名（\\?\DISPLAY#...），用于匹配动态壁纸软件的配置
const POINT = koffi.struct('POINT', { x: 'long', y: 'long' });
const MONITORINFOEXW = koffi.struct('MONITORINFOEXW', { cbSize: 'uint32', rcMonitor: RECT, rcWork: RECT, dwFlags: 'uint32', szDevice: koffi.array('uint16', 32) });
const DISPLAY_DEVICEW = koffi.struct('DISPLAY_DEVICEW', { cb: 'uint32', DeviceName: koffi.array('uint16', 32), DeviceString: koffi.array('uint16', 128), StateFlags: 'uint32', DeviceID: koffi.array('uint16', 128), DeviceKey: koffi.array('uint16', 128) });
const MonitorFromPoint = user32.func('intptr __stdcall MonitorFromPoint(POINT pt, uint32 flags)');
const GetMonitorInfoW = user32.func('bool __stdcall GetMonitorInfoW(intptr hMon, _Inout_ MONITORINFOEXW *mi)');
const EnumDisplayDevicesW = user32.func('bool __stdcall EnumDisplayDevicesW(str16 dev, uint32 i, _Inout_ DISPLAY_DEVICEW *dd, uint32 flags)');
const u16 = a => { const n = a.indexOf(0); return String.fromCharCode(...(n < 0 ? a : a.slice(0, n))); };
function monitorIds(x, y) {
  const h = MonitorFromPoint({ x: Math.round(x), y: Math.round(y) }, 2); // MONITOR_DEFAULTTONEAREST
  const mi = { cbSize: koffi.sizeof(MONITORINFOEXW) };
  if (!h || !GetMonitorInfoW(h, mi)) return null;
  const dev = u16(mi.szDevice), ids = [];
  for (let i = 0; i < 8; i++) {
    const dd = { cb: koffi.sizeof(DISPLAY_DEVICEW) };
    if (!EnumDisplayDevicesW(dev, i, dd, 1)) break; // EDD_GET_DEVICE_INTERFACE_NAME
    ids.push(u16(dd.DeviceID));
  }
  return { dev, ids };
}

// 查找正在运行的进程的完整路径（按文件名匹配，不区分大小写）
const psapi = koffi.load('psapi.dll');
const EnumProcesses = psapi.func('bool __stdcall EnumProcesses(_Out_ uint32_t *ids, uint32 cb, _Out_ uint32_t *needed)');
const OpenProcess = koffi.load('kernel32.dll').func('intptr __stdcall OpenProcess(uint32 access, bool inherit, uint32 pid)');
const CloseHandle = koffi.load('kernel32.dll').func('bool __stdcall CloseHandle(intptr h)');
const QueryFullProcessImageNameW = koffi.load('kernel32.dll').func('bool __stdcall QueryFullProcessImageNameW(intptr h, uint32 flags, _Out_ uint16_t *buf, _Inout_ uint32_t *size)');
const appModel = koffi.load('kernel32.dll');
const GetCurrentPackageFullName = appModel.func('long __stdcall GetCurrentPackageFullName(_Inout_ uint32_t *length, void *name)');
const GetPackagesByPackageFamily = appModel.func('long __stdcall GetPackagesByPackageFamily(str16 family, _Inout_ uint32_t *count, void *names, _Inout_ uint32_t *length, void *buffer)');
function hasPackageIdentity() {
  return GetCurrentPackageFullName([0], null) === 122; // ERROR_INSUFFICIENT_BUFFER：有包名
}
function isPackageInstalled(family) {
  const count = [0];
  const result = GetPackagesByPackageFamily(family, count, null, [0], null);
  return (result === 0 || result === 122) && count[0] > 0;
}
function imagePath(handle, buffer = new Uint16Array(32768)) {
  const size = [buffer.length];
  return QueryFullProcessImageNameW(handle, 0, buffer, size)
    ? String.fromCharCode(...buffer.subarray(0, size[0])) : '';
}
function findProcesses(matches, firstOnly = false) {
  const found = [];
  const buffer = new Uint16Array(32768);
  const ids = new Uint32Array(4096), need = [0];
  if (!EnumProcesses(ids, ids.byteLength, need)) return found;
  for (let i = 0; i < need[0] / 4; i++) {
    const h = OpenProcess(0x1000, false, ids[i]); // PROCESS_QUERY_LIMITED_INFORMATION
    if (!h) continue;
    try {
      const p = imagePath(h, buffer);
      if (p && matches(p)) {
        found.push({ pid: ids[i], path: p });
        if (firstOnly) break;
      }
    } finally { CloseHandle(h); }
  }
  return found;
}
function processPath(names) {
  const want = names.map(n => n.toLowerCase());
  return findProcesses(p => want.includes(p.split('\\').pop().toLowerCase()), true)[0]?.path || '';
}
const TerminateProcess = koffi.load('kernel32.dll').func('bool __stdcall TerminateProcess(intptr h, uint32 code)');
const GetWindowThreadProcessId = user32.func('uint32 __stdcall GetWindowThreadProcessId(HWND h, _Out_ uint32_t *pid)');
const RegisterWindowMessageW = user32.func('uint32 __stdcall RegisterWindowMessageW(str16 name)');
const PostMessageW = user32.func('bool __stdcall PostMessageW(HWND h, uint32 msg, uintptr w, intptr l)');
function controlTTB(proc, action) {
  // 在同一个打开的进程句柄上核对路径并操作，防止查找后 PID 被复用。
  const h = OpenProcess(action === 'stop' ? 0x1001 : 0x1000, false, proc.pid);
  if (!h) return false;
  try {
    if (imagePath(h).toLowerCase() !== proc.path.toLowerCase()) return false;
    if (action === 'stop') return !!TerminateProcess(h, 0);
    const refresh = action === 'refresh';
    const msg = refresh ? RegisterWindowMessageW('TaskbarCreated') : 0x10; // WM_CLOSE
    const cls = refresh ? 'TTB_WorkerWindow' : 'TrayWindow';
    let window = null;
    while (msg && (window = FindWindowExW(null, window, cls, null))) {
      const pid = [0];
      GetWindowThreadProcessId(window, pid);
      // 让 TTB 在自己的消息循环里刷新 XAML；同步发送会限制接收线程的 COM 调用。
      if (pid[0] === proc.pid) return !!PostMessageW(window, msg, 0, 0);
    }
    return false;
  } finally { CloseHandle(h); }
}

const enumSettings=user32.func('int __stdcall EnumDisplaySettingsW(str16,uint32,void *)');
function displayHz(x,y) {
  const mon=MonitorFromPoint({x:Math.round(x),y:Math.round(y)},2);
  const info={cbSize:koffi.sizeof(MONITORINFOEXW)};
  if(!mon || !GetMonitorInfoW(mon,info))return 0;
  const mode=Buffer.alloc(220); // DEVMODEW
  mode.writeUInt16LE(mode.length,68);
  return enumSettings(u16(info.szDevice),0xffffffff,mode) ? mode.readUInt32LE(184) : 0;
}
function foregroundProcess(){
  const win=GetForegroundWindow(), id=[0];
  if(!win || !GetWindowThreadProcessId(win,id))return null;
  const h=OpenProcess(0x1000,false,id[0]);
  if(!h)return null;
  try {const path=imagePath(h);return path ? {pid:id[0],path,cls:className(win)} : null;}
  finally {CloseHandle(h);}
}
const findMessage=user32.func('intptr __stdcall FindWindowExW(intptr,intptr,str16,str16)');
const windowPid=user32.func('uint32 __stdcall GetWindowThreadProcessId(intptr,_Out_ uint32 *)');
const post=user32.func('int __stdcall PostMessageW(intptr,uint32,uintptr,intptr)');
function quitPresentMon(pid){
  let win=0;
  while((win=findMessage(-3,win,'PresentMon','PresentMonWnd'))){
    const id=[0];windowPid(win,id);
    if(id[0]===pid)return !!post(win,0x12,0,0);
  }
  return false;
}
// MIB_IF_ROW2 来自 netioapi.h。由 koffi 计算对齐，直接读取表内计数，避免复制网卡名称等数据。
const ipHelper=koffi.load('iphlpapi.dll');
const getIfTable2=ipHelper.func('uint32 __stdcall GetIfTable2(_Out_ void **)');
const freeMibTable=ipHelper.func('void __stdcall FreeMibTable(void *)');
const ifRow=koffi.struct({
  luid:'uint64',index:'uint32',guid:'uint8[16]',alias:'uint16[257]',description:'uint16[257]',
  addrLen:'uint32',addr:'uint8[32]',permanent:'uint8[32]',mtu:'uint32',type:'uint32',
  tunnel:'uint32',medium:'uint32',physical:'uint32',access:'uint32',direction:'uint32',flags:'uint8',
  status:'uint32',admin:'uint32',media:'uint32',network:'uint8[16]',connection:'uint32',
  txSpeed:'uint64',rxSpeed:'uint64',rx:'uint64',inStats:'uint64[8]',tx:'uint64',outStats:'uint64[8]'
});
const ifTable=koffi.struct({count:'uint32',first:ifRow});
const ifFields=Object.fromEntries(['luid','type','status','flags','rx','tx'].map(k=>[k,koffi.offsetof(ifRow,k)]));
function networkCounters(){
  const ptr=[null];if(getIfTable2(ptr)!==0)return null;
  try{
    const count=koffi.decode(ptr[0],'uint32'),stride=koffi.sizeof(ifRow),start=koffi.offsetof(ifTable,'first');
    // Electron 不支持将系统分配的内存直接包装为外部 ArrayBuffer。
    const rows=new Map(),read=(offset,type)=>koffi.decode(ptr[0],offset,type);
    for(let i=0;i<count;i++){
      const p=start+i*stride;
      if(read(p+ifFields.type,'uint32')===24 || read(p+ifFields.status,'uint32')!==1)continue;
      // NDIS 过滤模块重复上报底层网卡的计数。
      if(read(p+ifFields.flags,'uint8')&2)continue;
      rows.set(read(p+ifFields.luid,'uint64'),{rx:BigInt(read(p+ifFields.rx,'uint64')),tx:BigInt(read(p+ifFields.tx,'uint64'))});
    }
    return rows;
  }finally{freeMibTable(ptr[0]);}
}

// 屏幕中央的实际顶层窗口也能识别在另一显示器操作时仍铺满本屏的视频。
const windowAt=user32.func('HWND __stdcall WindowFromPoint(POINT pt)');
const rootOf=user32.func('HWND __stdcall GetAncestor(HWND h,uint flags)');
function islandFullscreen(r){
  const hit=windowAt({x:Math.floor((r.left+r.right)/2),y:Math.floor((r.top+r.bottom)/2)});
  if(!hit)return false;
  const h=rootOf(hit,2);if(!h)return false;
  const pid=[0];GetWindowThreadProcessId(h,pid);
  if(pid[0]===process.pid||['Progman','WorkerW','Shell_TrayWnd','Shell_SecondaryTrayWnd'].includes(className(h)))return false;
  const frame={};if(DwmGetWindowAttribute(h,9,frame,16)!==0&&!GetWindowRect(h,frame))return false;
  return frame.left<=r.left&&frame.top<=r.top&&frame.right>=r.right&&frame.bottom>=r.bottom;
}
function batteryUpdatedMessage(){return RegisterWindowMessageW('DeviceBatteryBridge_Updated');}
const fileAttributes=appModel.func('uint32 __stdcall GetFileAttributesW(str16)');
const regGetString=koffi.load('advapi32.dll').func('long __stdcall RegGetValueW(intptr,str16,str16,uint32,void *,_Out_ uint16_t *,_Inout_ uint32_t *)');
function batteryInstallInfo(){
  const key='Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\DeviceBatteryViewer';
  function value(name){
    const buf=new Uint16Array(32768),bytes=[buf.byteLength];
    const result=regGetString(-2147483647,key,name,6,null,buf,bytes); // HKCU，REG_SZ / REG_EXPAND_SZ
    return result===0?String.fromCharCode(...buf.subarray(0,Math.max(0,bytes[0]/2-1))):'';
  }
  return {location:value('InstallLocation'),uninstall:value('UninstallString')};
}
const createJob=appModel.func('intptr __stdcall CreateJobObjectW(void *,str16)');
const setJobInfo=appModel.func('bool __stdcall SetInformationJobObject(intptr,int,void *,uint32)');
const assignJob=appModel.func('bool __stdcall AssignProcessToJobObject(intptr,intptr)');
// 单文件发行包可能启动解包后的子进程。最后一个 job 句柄关闭时，一并回收本次采集的后代。
function collectorJob(pid){
  if(!pid)return null;
  const process=OpenProcess(0x101,false,pid); // SET_QUOTA | TERMINATE
  if(!process)return null;
  let job=createJob(null,null);
  try{
    if(!job)return null;
    const limits=Buffer.alloc(koffi.sizeof('uintptr')===8?144:112);
    limits.writeUInt32LE(0x2000,16); // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if(!setJobInfo(job,9,limits,limits.length)||!assignJob(job,process)){CloseHandle(job);return null;}
    return ()=>{if(job){CloseHandle(job);job=0;}};
  }finally{CloseHandle(process);}
}
function batteryMessage(action){
  const window=FindWindowW('DeviceBatteryTrayWnd',null);
  if(action==='probe')return !!window;
  const name=action==='open'?'DeviceBatteryTray_OpenUI':action==='refresh'?'DeviceBatteryTray_RefreshNow':null;
  if(!window||!name)return false;
  const msg=RegisterWindowMessageW(name);
  return !!msg&&!!PostMessageW(window,msg,0,0);
}

module.exports = { clipboardEvents, doubleClickTime, coachEscape:()=>!!(GetAsyncKeyState(27)&0x8000), lockKeys, ...require('./audio-client'), shelfDragHeld, islandFullscreen, batteryUpdatedMessage, batteryMessage, fileAttributes, batteryInstallInfo, collectorJob, networkCounters, ...require('./fps-win'), displayHz, foregroundProcess, quitPresentMon, imagePath, wallpaperPath, monitorIds, processPath, findProcesses, controlTTB, hasPackageIdentity, isPackageInstalled, pinToDesktop, unpinFromDesktop, sendToBottom, bringTopmost, taskbarInfo, taskbars, foregroundFullscreen, setTaskbarAccent, broadcastColorChange, broadcastColorChangeAsync, hwndOf, leftButtonDown };
