const net=require('net');
const crypto=require('crypto');
const fs=require('fs');
const N=require('./native');
const {captures,EXE}=require('./fps-capture');
const prefix='\\\\.\\pipe\\xingxu-fps-';
function messages(socket,receive){
  let buffer='';
  socket.setEncoding('utf8');
  socket.on('data',data=>{
    buffer+=data;
    let n;
    try{
      while((n=buffer.indexOf('\n'))>=0){
        if(n>128*1024)throw Error();
        const line=buffer.slice(0,n);buffer=buffer.slice(n+1);receive(JSON.parse(line));
      }
      if(buffer.length>128*1024)throw Error();
    }catch{socket.destroy();}
  });
}
const send=(s,msg)=>{if(!s.destroyed && s.writable)s.write(JSON.stringify(msg)+'\n');};
function params(args,key){return args.find(v=>v.startsWith('--'+key+'='))?.slice(key.length+3);}
async function helper(args){
  const parent=Number(params(args,'parent')),pipe=params(args,'pipe')||'';
  if(!Number.isInteger(parent)||parent<=0||!pipe.startsWith(prefix+parent+'-')||!/^[a-f0-9]{32}$/.test(pipe.slice((prefix+parent+'-').length)))return 87;
  const lease=N.processLease(parent);
  if(!lease)return 1;
  try{
    if(N.imagePath(lease.handle).toLowerCase()!==process.execPath.toLowerCase())return 5;
    if(crypto.createHash('sha256').update(fs.readFileSync(EXE)).digest('hex')!=='b2a706bc6ad475749e3b7e3409263aa1e6906d45bdcf993f6dbc0f660188f1af')return 13;
    const socket=net.connect(pipe),set=captures(msg=>send(socket,msg));
    const timer=setInterval(()=>{if(!lease.alive())socket.destroy()},400);
    const timeout=setTimeout(()=>socket.destroy(),10000);
    let stopping=false;
    try{
      socket.once('connect',()=>{clearTimeout(timeout);send(socket,{type:'ready',pid:process.pid});});
      socket.on('error',()=>socket.destroy());
      messages(socket,msg=>{
        if(stopping||socket.destroyed)return;
        if(msg.type==='stop'){stopping=true;set({}).finally(()=>socket.end());return;}
        if(msg.type!=='targets'||!['game','foreground'].every(k=>Number.isInteger(msg[k])&&msg[k]>=0&&msg[k]<=0xffffffff)){socket.destroy();return;}
        set(msg);
      });
      await new Promise(resolve=>socket.once('close',resolve));
    }finally{clearTimeout(timeout);clearInterval(timer);await set({});}
    return 0;
  }finally{lease.close();}
}
async function connectHelper(receive,signal){
  const pipe=prefix+process.pid+'-'+crypto.randomBytes(16).toString('hex');
  let peer,ready,fail,done,accepted=false;
  const connected=new Promise((resolve,reject)=>{ready=resolve;fail=reject;});
  connected.catch(()=>{});
  const server=net.createServer(socket=>{
    if(peer){socket.destroy();return;}
    peer=socket;socket.on('error',()=>socket.destroy());
    messages(socket,msg=>{if(msg.type==='ready')ready(msg.pid);else if(accepted)receive(msg);});
    socket.once('close',()=>fail(Error('采集辅助进程已断开')));
  });
  await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(pipe,resolve)});
  const cancel=()=>{peer?.destroy();server.close();fail(Error('已停止连接采集辅助进程'));};
  signal?.addEventListener('abort',cancel,{once:true});
  let timeout;
  try{
    if(signal?.aborted)throw Error('已停止连接采集辅助进程');
    const proc=await N.elevate(['--fps-helper','--pipe='+pipe,'--parent='+process.pid]);
    done=proc.done;
    const pid=await Promise.race([connected,done.then(code=>{throw Error('采集辅助进程已退出 ('+code+')');}),
      new Promise((_,reject)=>{timeout=setTimeout(()=>reject(Error('连接辅助进程超时')),10000);})]);
    if(pid!==proc.pid)throw Error('采集辅助进程身份不匹配');
    accepted=true;
    return {done,set:targets=>send(peer,{type:'targets',...targets}),stop:async()=>{send(peer,{type:'stop'});await done;}};
  }catch(e){peer?.destroy();throw e;}
  finally{clearTimeout(timeout);signal?.removeEventListener('abort',cancel);if(server.listening)server.close();}
}
module.exports={helper,connectHelper};
