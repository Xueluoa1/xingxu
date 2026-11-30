const path=require('path');
const readline=require('readline');
const {spawn}=require('child_process');
const N=require('./native');
const EXE=path.join(__dirname,'presentmon','PresentMon.exe');
const sessions={game:'XingXuPresentMon',foreground:'XingXuPresentMonForeground'};
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
function columns(line){
  if(!line.includes('"'))return line.split(',');
  const fields=[];let field='',quoted=false;
  for(let i=0;i<line.length;i++){
    const c=line[i];
    if(c==='"'){if(quoted && line[i+1]==='"'){field+='"';i++;}else quoted=!quoted;}
    else if(c===','&&!quoted){fields.push(field);field='';}else field+=c;
  }
  fields.push(field);return fields;
}
// 使用 ETW 事件时间而非 stdout 到达速度。每半秒选择有最多有效呈现的交换链，避免叠加多个交换链。
class CsvFrames {
  constructor(pid,emit){this.pid=pid;this.emit=emit;this.chains=new Map();this.last=new Map();this.bucket=-1;}
  line(line){
    const c=columns(line.trim());
    if(c.includes('ProcessID')){this.header=Object.fromEntries(c.map((v,i)=>[v,i]));return;}
    const h=this.header;if(!h||Number(c[h.ProcessID])!==this.pid)return;
    const time=Number(c[h.CPUStartQPCTimeInMs ?? h.CPUStartQPCTime]),chain=c[h.SwapChainAddress];
    if(!chain||!Number.isFinite(time)||time<=0)return;
    if(this.first==null){this.first=time;this.wall=Date.now();}
    const prev=this.last.get(chain);this.last.set(chain,time);
    if(time-this.first<1000||prev==null)return;
    const ns=Math.round((time-prev)*1e6);
    if(ns<1e6||ns>=1e9)return; // 去除小于 1 ms 的重复呈现及跨空闲区间
    const bucket=Math.floor((time-this.first)/500);
    if(bucket<this.bucket)return;
    if(bucket!==this.bucket){this.flush();this.bucket=bucket;}
    let a=this.chains.get(chain);
    if(!a){a={count:0,bins:new Map()};this.chains.set(chain,a);}
    a.count++;a.bins.set(ns,(a.bins.get(ns)||0)+1);
  }
  flush(){
    let best=null;for(const a of this.chains.values())if(!best||a.count>best.count)best=a;
    if(best)this.emit({pid:this.pid,at:this.wall+this.bucket*500,bins:[...best.bins]});
    this.chains.clear();
  }
}
function terminate(name){
  return new Promise(resolve=>{
    const c=spawn(EXE,['--session_name',name,'--terminate_existing_session'],{windowsHide:true,stdio:'ignore'});
    const timer=setTimeout(()=>c.kill(),2500);
    const done=()=>{clearTimeout(timer);resolve();};c.once('error',done);c.once('close',done);
  });
}
class Capture {
  constructor(slot,send){this.slot=slot;this.name=sessions[slot];this.send=send;this.want=0;this.queue=Promise.resolve();this.retry=0;}
  target(pid){
    this.want=pid;
    if(this.queued)return this.queue;
    if(pid===(this.child?.pidTarget||0)||Date.now()<this.retry&&pid&&!this.child)return Promise.all([this.queue,this.cleanup]);
    this.queued=true;
    this.queue=this.queue.then(async()=>{
      while(this.want!==(this.child?.pidTarget||0)){
        if(this.child)await this.stopChild(this.child);
        await this.cleanup;
        if(this.want)this.start(this.want);
      }
    }).catch(e=>this.error(e.message)).finally(()=>{this.queued=false;});
    return this.queue;
  }
  error(message){this.retry=Date.now()+5000;this.send({type:'error',slot:this.slot,message:String(message).slice(-350)});}
  start(pid){
    const args=['--output_stdout','--no_console_stats','--no_track_gpu','--no_track_input','--exclude_dropped',
      '--qpc_time_ms','--session_name',this.name,'--stop_existing_session','--process_id',String(pid)];
    const p=spawn(EXE,args,{windowsHide:true,stdio:['ignore','pipe','pipe']});
    this.child=p;p.pidTarget=pid;
    p.once('spawn',()=>this.send({type:'started',slot:this.slot,pid,collector:p.pid}));
    const csv=new CsvFrames(pid,b=>this.send({type:'frames',slot:this.slot,...b}));
    let err='',lastLine=0;
    const idle=setInterval(()=>{if(csv.chains.size && Date.now()-lastLine>=600)csv.flush();},500);
    readline.createInterface({input:p.stdout,crlfDelay:Infinity}).on('line',s=>{lastLine=Date.now();csv.line(s);});
    p.stderr.on('data',d=>{err=(err+d).slice(-350);});
    p.on('error',e=>{err=e.message;});
    p.done=new Promise(resolve=>p.once('close',code=>{
      clearInterval(idle);csv.flush();if(this.child===p)this.child=null;
      if(!p.stopping){if(p.pid&&code!==0)this.cleanup=terminate(this.name);this.error(err||'采集器已退出 ('+code+')');}
      this.send({type:'stopped',slot:this.slot,pid});resolve();
    }));
  }
  async stopChild(p){
    p.stopping=true;
    const until=Date.now()+1200;
    while(this.child===p && Date.now()<until){
      if(p.pid && N.quitPresentMon(p.pid)){await Promise.race([p.done,sleep(600)]);break;}
      await Promise.race([p.done,sleep(80)]);
    }
    if(this.child===p){p.kill();await p.done;await terminate(this.name);}
  }
}
function captures(send){
  const slots={game:new Capture('game',send),foreground:new Capture('foreground',send)};
  return targets=>Promise.all(Object.entries(slots).map(([key,c])=>c.target(targets[key]||0)));
}
module.exports={captures,CsvFrames,EXE};
