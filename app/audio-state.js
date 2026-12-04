// All COM interfaces are owned by one audio thread and released on that thread.
const koffi=require('koffi'),ole=koffi.load('ole32.dll');
const init=ole.func('long __stdcall CoInitializeEx(void *, uint32)'),end=ole.func('void __stdcall CoUninitialize()');
const create=ole.func('long __stdcall CoCreateInstance(void *,void *,uint32,void *,_Out_ void **)');
const release=koffi.load('shlwapi.dll').func('void __stdcall IUnknown_AtomicRelease(_Inout_ void **)');
const cls=Buffer.from('9503debc2fe57c468e3dc4579291692e','hex');
const iid=Buffer.from('d26456a91496354fa746de8db63617e6','hex');
const volumeId=Buffer.from('822cdf5c1e84464597220cf74078229a','hex');
const method=(name,args)=>koffi.proto('__stdcall',name,'long',['void *',...args]);
const device=method('DefaultEndpoint',['int','int','_Out_ void **']);
const activate=method('ActivateEndpoint',['void *','uint32','void *','_Out_ void **']);
const scalar=method('ReadScalar',['_Out_ float *']),mute=method('ReadMute',['_Out_ int *']);
const writeVolume=method('WriteScalar',['float','void *']),writeMute=method('WriteMute',['int','void *']);
function call(p,index,proto,...args){
  const v=koffi.decode(p,'void *');return koffi.call(koffi.decode(v,index*koffi.sizeof('void *'),'void *'),proto,p,...args);
}
const free=ole.func('void __stdcall CoTaskMemFree(void *)');
const getId=method('AudioEndpointId',['_Out_ void **']);
const {parentPort}=require('node:worker_threads');
const enumerator=[null],bindings=[null,null],checkAfter=[0,0];
let initialized=false;

function discard(flow){
  if(bindings[flow])release(bindings[flow].vol);
  bindings[flow]=null;
}
function closeAudio(){
  discard(0);discard(1);
  if(enumerator[0])release(enumerator);
  if(initialized)end();
  initialized=false;checkAfter.fill(0);
}
function bind(flow){
  const now=performance.now();
  if(now<checkAfter[flow])return bindings[flow]?.vol[0];
  checkAfter[flow]=now+5000;
  const dev=[null],id=[null],vol=[null];
  try{
    if(!enumerator[0]){
      if(!initialized){
        const hr=init(null,0);
        if(hr<0&&hr!==-2147417850)return null;
        initialized=hr>=0;
      }
      if(create(cls,null,1,iid,enumerator)<0)return null;
    }
    if(call(enumerator[0],4,device,flow,0,dev)<0||call(dev[0],5,getId,id)<0){discard(flow);return null;}
    const name=koffi.decode.string16(id[0]);
    if(bindings[flow]?.name!==name){
      discard(flow);
      if(call(dev[0],3,activate,volumeId,23,null,vol)<0)return null;
      bindings[flow]={name,vol};
    }
    return bindings[flow].vol[0];
  }finally{
    if(id[0])free(id[0]);
    if(dev[0])release(dev);
    if(vol[0]&&bindings[flow]?.vol!==vol)release(vol);
  }
}
function read(flow,cmd,delta){
  for(let attempt=0;attempt<2;attempt++){
    try{
      const p=bind(flow);
      if(!p)return null;
      const level=[0],muted=[0];
      if(call(p,15,mute,muted)>=0&&(flow===1||call(p,9,scalar,level)>=0)){
        if(cmd==='toggle'){
          muted[0]=muted[0]?0:1;
          // Never replay a write if the endpoint disappeared mid-call.
          if(call(p,14,writeMute,muted[0],null)<0){discard(flow);checkAfter[flow]=0;return null;}
        }else if(cmd==='step'){
          level[0]=Math.min(1,Math.max(0,level[0]+delta/100));
          if(call(p,7,writeVolume,level[0],null)<0){discard(flow);checkAfter[flow]=0;return null;}
        }
        return flow===1?!!muted[0]:{pct:Math.round(level[0]*100),muted:!!muted[0]};
      }
    }catch{}
    discard(flow);checkAfter[flow]=0;
  }
  return null;
}
function audioState(){return {speaker:read(0),mic:read(1)};}
if(parentPort){
  parentPort.on('message',({cmd,id,delta})=>{
    if(cmd==='close'){closeAudio();parentPort.close();return;}
    const value=cmd==='read'?audioState():read(0,cmd,delta);
    parentPort.postMessage({id,value});
  });
  parentPort.once('close',closeAudio);
}
module.exports={audioState,closeAudio};
