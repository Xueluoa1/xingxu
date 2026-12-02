// Shell STA 独立持有本次手势的源窗口与数据对象。
const {Worker,isMainThread,parentPort,workerData}=require('node:worker_threads');
if(isMainThread){
  // OLE 在独立的 STA 线程运行。拖放期间 Electron 主线程仍可更新副屏穿透和处理插件投递。
  module.exports.dragFiles=(hwnd,paths,desktops)=>new Promise((resolve,reject)=>{
    const worker=new Worker(__filename,{workerData:{hwnd,paths,desktops}});
    worker.once('message',resolve);
    worker.once('error',reject);
    worker.once('exit',code=>{if(code)reject(new Error('Drag worker exited: '+code));else resolve(false);});
  });
  return;
}
const koffi=require('koffi');
const {withFileData}=require('./shelf-data');
const drag=koffi.load('shell32.dll').func('long __stdcall SHDoDragDrop(void *, void *, void *, uint32, _Out_ uint32 *)');
const ole=koffi.load('ole32.dll'),user=koffi.load('user32.dll');
const init=ole.func('long __stdcall OleInitialize(void *)'),end=ole.func('void __stdcall OleUninitialize()');
const key=user.func('short __stdcall GetAsyncKeyState(int)'),metric=user.func('int __stdcall GetSystemMetrics(int)');
const makeWindow=user.func('void * __stdcall CreateWindowExW(uint32,str16,str16,uint32,int,int,int,int,void *,void *,void *,void *)');
const show=user.func('int __stdcall ShowWindow(void *,int)');
const foreground=user.func('int __stdcall SetForegroundWindow(void *)');
const opacity=user.func('int __stdcall SetLayeredWindowAttributes(void *,uint32,uint8,uint32)');
const destroy=user.func('int __stdcall DestroyWindow(void *)');
const point=koffi.struct({x:'long',y:'long'});
const getCursor=user.func('__stdcall','GetCursorPos','int',[koffi.out(koffi.pointer(point))]);
const windowAt=user.func('__stdcall','WindowFromPoint','intptr',[point]);
const child=user.func('int __stdcall IsChild(intptr,intptr)');
if(init(null)<0)throw new Error('Cannot initialize drag apartment');
let source=null;
try{
  // Windows 将捕获和按键消息交给前台线程。给 STA 一个仅在本次手势存在的透明工具窗口。
  source=makeWindow(0x80080,'STATIC','',0x80000000,0,0,1,1,workerData.hwnd,null,null,null);
  if(!source)throw new Error('Cannot create drag source');
  opacity(source,0,0,2);show(source,5);foreground(source);
  let dropped=false,desktop=0;
  withFileData(workerData.paths,object=>{
    if(!(key(metric(23)?2:1)&0x8000)||(key(27)&0x8000))return;
    const effect=[0],allowed=1|4; // COPY | LINK
    const hr=drag(source,object,null,allowed,effect);
    if(hr<0)throw new Error('SHDoDragDrop failed: '+hr);
    dropped=hr===0x40100&&!!(effect[0]&allowed);
    if(dropped){
      const pt={};
      if(getCursor(pt)){
        const hit=windowAt(pt);
        for(const [id,hwnd] of workerData.desktops||[]){
          if(BigInt(hit)===hwnd||child(hwnd,hit)){desktop=id;break;}
        }
      }
    }
  });
  parentPort.postMessage({dropped,desktop});
}finally{if(source)destroy(source);end();}
