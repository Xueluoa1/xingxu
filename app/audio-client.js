// Keep native device activation and service RPCs off Electron's event loop.
const {Worker}=require('node:worker_threads');
const path=require('node:path');
let current=null,sequence=0,idle;

function closeAudio(){
  clearTimeout(idle);
  if(!current)return;
  const {worker,pending}=current;current=null;
  for(const resolve of pending.values())resolve(null);
  pending.clear();worker.postMessage({cmd:'close'});
}

function request(cmd,delta){
  clearTimeout(idle);
  if(!current){
    let worker;
    try{worker=new Worker(path.join(__dirname,'audio-state.js'));}catch{return Promise.resolve(null);}
    const pending=new Map();
    current={worker,pending};
    worker.on('message',({id,value})=>{
      const resolve=pending.get(id);
      if(resolve){pending.delete(id);resolve(value);}
      if(current?.worker===worker&&!pending.size){
        // Manual controls also work when background OSD polling is disabled.
        idle=setTimeout(closeAudio,8000);idle.unref();
      }
    });
    const finish=()=>{
      if(current?.worker===worker)current=null;
      for(const resolve of pending.values())resolve(null);
      pending.clear();
    };
    worker.on('error',finish);worker.on('exit',finish);
    worker.unref();
  }
  const {worker,pending}=current,id=++sequence;
  return new Promise(resolve=>{
    pending.set(id,resolve);
    try{worker.postMessage({id,cmd,delta});}
    catch{pending.delete(id);resolve(null);}
  });
}
module.exports={audioState:()=>request('read'),speakerState:()=>request('speaker'),adjustAudio:(cmd,delta)=>request(cmd,delta),closeAudio};
