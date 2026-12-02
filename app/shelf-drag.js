// CF_HDROP 同时支持文件、文件夹及来自不同父目录的多选。
const {Worker,isMainThread,parentPort,workerData}=require('node:worker_threads');
if(isMainThread){
  // OLE 在独立的 STA 线程运行。拖放期间 Electron 主线程仍可更新副屏穿透和处理插件投递。
  module.exports.dragFiles=(hwnd,paths)=>new Promise((resolve,reject)=>{
    const worker=new Worker(__filename,{workerData:{hwnd,paths}});
    worker.once('message',resolve);
    worker.once('error',reject);
    worker.once('exit',code=>{if(code)reject(new Error('Drag worker exited: '+code));else resolve(false);});
  });
  return;
}
const koffi=require('koffi');
const shell=koffi.load('shell32.dll'),kernel=koffi.load('kernel32.dll');
const create=shell.func('long __stdcall SHCreateDataObject(void *, uint32, void *, void *, void *, _Out_ void **)');
const drag=shell.func('long __stdcall SHDoDragDrop(void *, void *, void *, uint32, _Out_ uint32 *)');
const release=koffi.load('shlwapi.dll').func('void __stdcall IUnknown_AtomicRelease(_Inout_ void **)');
const alloc=kernel.func('void * __stdcall GlobalAlloc(uint32, size_t)');
const lock=kernel.func('void * __stdcall GlobalLock(void *)');
const unlock=kernel.func('int __stdcall GlobalUnlock(void *)');
const free=kernel.func('void * __stdcall GlobalFree(void *)');
const copy=kernel.func('void __stdcall RtlMoveMemory(void *, const void *, size_t)');
const format=koffi.struct({cfFormat:'uint16',ptd:'void *',dwAspect:'uint32',lindex:'int32',tymed:'uint32'});
const medium=koffi.struct({tymed:'uint32',handle:'void *',pUnkForRelease:'void *'});
const setData=koffi.proto('__stdcall','ShelfSetData','long',['void *',koffi.pointer(format),koffi.pointer(medium),'int']);
const iidDataObject=Buffer.from('0e01000000000000c000000000000046','hex');

function dragFiles(hwnd,paths){
  const object=[null],effect=[0];
  if(create(null,0,null,null,iidDataObject,object)<0)throw new Error('SHCreateDataObject failed');
  let handle=null;
  try{
    const names=Buffer.from(paths.join('\0')+'\0\0','utf16le');
    const headerSize=20; // DROPFILES.pFiles, pt, fNC, fWide
    const bytes=headerSize+names.length;
    handle=alloc(0x42,bytes); // GMEM_MOVEABLE | GMEM_ZEROINIT
    const data=handle&&lock(handle);
    if(!data)throw new Error('Cannot allocate file list');
    try{
      const contents=Buffer.alloc(bytes);
      contents.writeUInt32LE(headerSize,0);contents.writeUInt32LE(1,16);names.copy(contents,headerSize);
      copy(data,contents,bytes);
    }finally{unlock(handle);}
    const table=koffi.decode(object[0],'void *');
    const method=koffi.decode(table,7*koffi.sizeof('void *'),'void *'); // IDataObject::SetData
    const hr=koffi.call(method,setData,object[0],{cfFormat:15,ptd:null,dwAspect:1,lindex:-1,tymed:1},
      {tymed:1,handle,pUnkForRelease:null},1);
    if(hr<0)throw new Error('Unable to set CF_HDROP: '+hr);
    handle=null; // IDataObject owns the HGLOBAL.
    const allowed=1|4; // COPY | LINK
    const result=drag(hwnd,object[0],null,allowed,effect);
    if(result<0)throw new Error('SHDoDragDrop failed: '+result);
    return result===0x40100 && !!(effect[0]&allowed); // DRAGDROP_S_DROP
  }finally{if(handle)free(handle);release(object);}
}
const ole=koffi.load('ole32.dll'),user=koffi.load('user32.dll');
const init=ole.func('long __stdcall OleInitialize(void *)'),end=ole.func('void __stdcall OleUninitialize()');
const key=user.func('short __stdcall GetAsyncKeyState(int)'),metric=user.func('int __stdcall GetSystemMetrics(int)');
const makeWindow=user.func('void * __stdcall CreateWindowExW(uint32,str16,str16,uint32,int,int,int,int,void *,void *,void *,void *)');
const show=user.func('int __stdcall ShowWindow(void *,int)');
const foreground=user.func('int __stdcall SetForegroundWindow(void *)');
const opacity=user.func('int __stdcall SetLayeredWindowAttributes(void *,uint32,uint8,uint32)');
const destroy=user.func('int __stdcall DestroyWindow(void *)');
if(init(null)<0)throw new Error('Cannot initialize drag apartment');
let source=null;
try{
  // Windows 将捕获和按键消息交给前台线程。给 STA 一个仅在本次手势存在的透明工具窗口。
  source=makeWindow(0x80080,'STATIC','',0x80000000,0,0,1,1,workerData.hwnd,null,null,null);
  if(!source)throw new Error('Cannot create drag source');
  opacity(source,0,0,2);show(source,5);foreground(source);
  const pressed=(key(metric(23)?2:1)&0x8000)&&!(key(27)&0x8000);
  parentPort.postMessage(!!pressed&&dragFiles(source,workerData.paths));
}finally{if(source)destroy(source);end();}
