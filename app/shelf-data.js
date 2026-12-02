// Called inside an initialized Shell STA. The callback borrows the IDataObject.
const koffi=require('koffi');
const shell=koffi.load('shell32.dll'),kernel=koffi.load('kernel32.dll');
const parse=shell.func('long __stdcall SHParseDisplayName(str16, void *, _Out_ void **, uint32, void *)');
const fromLists=shell.func('long __stdcall SHCreateShellItemArrayFromIDLists(uint32, void **, _Out_ void **)');
const freePidl=koffi.load('ole32.dll').func('void __stdcall CoTaskMemFree(void *)');
const release=koffi.load('shlwapi.dll').func('void __stdcall IUnknown_AtomicRelease(_Inout_ void **)');
const bind=koffi.proto('__stdcall','ShelfBind','long',['void *','void *','void *','void *', '_Out_ void **']);
const dataHandler=Buffer.from('9fbdc0b824ed5c4583e6d5390c4fe8c4','hex');
const iidData=Buffer.from('0e01000000000000c000000000000046','hex');
const create=shell.func('long __stdcall SHCreateDataObject(void *, uint32, void *, void *, void *, _Out_ void **)');
const alloc=kernel.func('void * __stdcall GlobalAlloc(uint32, size_t)');
const lock=kernel.func('void * __stdcall GlobalLock(void *)');
const unlock=kernel.func('int __stdcall GlobalUnlock(void *)');
const free=kernel.func('void * __stdcall GlobalFree(void *)');
const copy=kernel.func('void __stdcall RtlMoveMemory(void *, const void *, size_t)');
const format=koffi.struct({cfFormat:'uint16',ptd:'void *',dwAspect:'uint32',lindex:'int32',tymed:'uint32'});
const medium=koffi.struct({tymed:'uint32',handle:'void *',pUnkForRelease:'void *'});
const setData=koffi.proto('__stdcall','ShelfSetData','long',['void *',koffi.pointer(format),koffi.pointer(medium),'int']);
const slot=(object,i)=>koffi.decode(koffi.decode(object,'void *'),i*koffi.sizeof('void *'),'void *');
const itemFromPath=shell.func('long __stdcall SHCreateItemFromParsingName(str16,void *,void *,_Out_ void **)');
const instance=koffi.load('ole32.dll').func('long __stdcall CoCreateInstance(void *,void *,uint32,void *,_Out_ void **)');
const gdi=koffi.load('gdi32.dll'),bitmapInfo=gdi.func('int __stdcall GetObjectW(void *,int,void *)');
const deleteBitmap=gdi.func('int __stdcall DeleteObject(void *)');
const size=koffi.struct({cx:'long',cy:'long'});
const image=koffi.struct({size,offset:size,bitmap:'void *',colorKey:'uint32'});
const getIcon=koffi.proto('__stdcall','ShelfIcon','long',['void *',size,'uint32','_Out_ void **']);
const initImage=koffi.proto('__stdcall','ShelfDragImage','long',['void *',koffi.pointer(image),'void *']);
const factoryId=Buffer.from('798bc1bc16ba2f4480c48a59c30c463b','hex');
const helperClass=Buffer.from('8a2757461b41d211839a00c04fd918d0','hex');
const helperId=Buffer.from('86f75bde7a47d211839d00c04fd918d0','hex');

function setDragImage(object,path){
  const factory=[null],helper=[null],bitmap=[null];
  try{
    if(itemFromPath(path,null,factoryId,factory)<0||instance(helperClass,null,1,helperId,helper)<0)return;
    if(koffi.call(slot(factory[0],3),getIcon,factory[0],{cx:48,cy:48},4,bitmap)<0||!bitmap[0])return;
    const info=Buffer.alloc(32);
    if(!bitmapInfo(bitmap[0],info.length,info))return;
    const desc={size:{cx:info.readInt32LE(4),cy:Math.abs(info.readInt32LE(8))},offset:{cx:8,cy:8},bitmap:bitmap[0],colorKey:0xffffffff};
    if(koffi.call(slot(helper[0],3),initImage,helper[0],desc,object)>=0)bitmap[0]=null;
  }finally{
    if(bitmap[0])deleteBitmap(bitmap[0]);
    if(helper[0])release(helper);
    if(factory[0])release(factory);
  }
}

function bindShellFiles(paths,object){
  const pidls=[],array=[null];
  try{
    try{
      for(const path of paths){
        const pidl=[null],hr=parse(path,null,pidl,0,null);
        if(pidl[0])pidls.push(pidl[0]);
        if(hr<0||!pidl[0])return false;
      }
      if(fromLists(pidls.length,pidls,array)<0||!array[0])return false;
    }finally{for(const p of pidls)freePidl(p);}
    return koffi.call(slot(array[0],3),bind,array[0],null,dataHandler,iidData,object)>=0&&!!object[0];
  }finally{if(array[0])release(array);}
}

function setFileList(object,paths){
  const names=Buffer.from(paths.join('\0')+'\0\0','utf16le');
  const bytes=Buffer.alloc(20+names.length); // DROPFILES, followed by UTF-16 paths
  bytes.writeUInt32LE(20);bytes.writeUInt32LE(1,16);names.copy(bytes,20);
  let handle=alloc(0x42,bytes.length); // GMEM_MOVEABLE | GMEM_ZEROINIT
  try{
    const data=handle&&lock(handle);
    if(!data)throw new Error('Cannot allocate file list');
    try{copy(data,bytes,bytes.length);}finally{unlock(handle);}
    const hr=koffi.call(slot(object,7),setData,object,{cfFormat:15,ptd:null,dwAspect:1,lindex:-1,tymed:1},
      {tymed:1,handle,pUnkForRelease:null},1);
    if(hr<0)throw new Error('Unable to set CF_HDROP: '+hr);
    handle=null; // IDataObject::SetData took ownership.
  }finally{if(handle)free(handle);}
}

function withFileData(paths,use){
  const object=[null];
  try{
    if(!bindShellFiles(paths,object)){
      if(object[0])release(object);
      if(create(null,0,null,null,iidData,object)<0||!object[0])throw new Error('SHCreateDataObject failed');
      setFileList(object[0],paths);
    }
    setDragImage(object[0],paths[0]);
    return use(object[0]);
  }finally{if(object[0])release(object);}
}
module.exports={withFileData};
