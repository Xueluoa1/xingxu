const fs=require('fs');
const path=require('path');
const {randomUUID}=require('crypto');

// 桶内保留 CSV 间隔的纳秒整数。取尾部不足整桶时按实际帧数截取。
class SlowFrames {
  constructor(){this.bands=new Map();}
  add(ns,count){
    const index=Math.floor(ns/1e6);
    let b=this.bands.get(index);
    if(!b){b={n:0,sum:0,fine:new Map()};this.bands.set(index,b);}
    b.n+=count;b.sum+=ns*count;b.fine.set(ns,(b.fine.get(ns)||0)+count);
  }
  low(total){
    if(!total)return 0;
    const worst=Math.ceil(total/100);
    let left=worst,sum=0;
    for(const key of [...this.bands.keys()].sort((a,b)=>b-a)){
      const b=this.bands.get(key);
      if(left>=b.n){sum+=b.sum;left-=b.n;}
      else{
        for(const [ns,n] of [...b.fine].sort((a,b)=>b[0]-a[0])){
          const take=Math.min(left,n);sum+=take*ns;left-=take;if(!left)break;
        }
      }
      if(!left)break;
    }
    return worst*1e9/sum;
  }
}
function combine(a,b){
  const n=a.weight+b.weight;
  return {t:a.t,end:b.end,weight:n,fps:(a.fps*a.weight+b.fps*b.weight)/n,
    low:Math.min(a.low??a.min,b.low??b.min),ms:(a.ms*a.weight+b.ms*b.weight)/n,min:Math.min(a.min,b.min),max:Math.max(a.max,b.max)};
}
class Timeline {
  constructor(){this.points=[];this.step=1;}
  add(p){
    const pts=this.points,last=pts.at(-1);
    if(last && last.weight<this.step)pts[pts.length-1]=combine(last,p);
    else pts.push(p);
    if(pts.length>1800){
      const next=[];
      for(let i=0;i<pts.length;i+=2)next.push(pts[i+1]?combine(pts[i],pts[i+1]):pts[i]);
      this.points=next;this.step*=2;
    }
  }
}
class Round {
  constructor(target,start=Date.now()){
    this.id=randomUUID();this.pid=target.pid;this.name=path.win32.basename(target.path).replace(/\.exe$/i,'');
    this.start=start;this.icon='';this.frames=0;this.totalMs=0;this.min=Infinity;this.max=0;
    this.timeline=new Timeline();this.recent=[];this.tail=new SlowFrames();this.second=null;
  }
  add(batch){
    const t=Math.max(0,Math.floor((batch.at-this.start)/1000));
    if(this.second && this.second.t!==t)this.flush();
    const s=this.second ||= {t,n:0,ms:0,min:Infinity,max:0,bins:new Map()};
    for(const [ns,n] of batch.bins){
      s.bins.set(ns,(s.bins.get(ns)||0)+n);
      this.tail.add(ns,n);const ms=ns*n/1e6;
      this.frames+=n;this.totalMs+=ms;s.n+=n;s.ms+=ms;
      s.min=Math.min(s.min,1e9/ns);s.max=Math.max(s.max,1e9/ns);
    }
  }
  flush(){
    const s=this.second;if(!s?.n)return;
    const fps=s.n*1000/s.ms;
    if(fps<this.min){this.min=fps;this.minT=s.t;}
    if(fps>this.max){this.max=fps;this.maxT=s.t;}
    this.recent=this.recent.filter(p=>p.t>s.t-3);
    this.recent.push(s);
    const sampleCount=this.recent.reduce((n,p)=>n+p.n,0);
    const seconds=sampleCount>=100?this.recent:[s],tail=new SlowFrames();
    for(const part of seconds)for(const [ns,n] of part.bins)tail.add(ns,n);
    const low=tail.low(sampleCount>=100?sampleCount:s.n);
    this.timeline.add({low,t:s.t,end:s.t+1,fps,ms:s.ms/s.n,min:s.min,max:s.max,weight:1});
    this.second=null;
  }
  snapshot(now=Date.now(),points=true){
    return {id:this.id,pid:this.pid,name:this.name,icon:this.icon,start:this.start,end:now,
      duration:Math.max(0,(now-this.start)/1000),active:this.totalMs/1000,avg:this.frames?1000*this.frames/this.totalMs:0,
      min:Number.isFinite(this.min)?this.min:0,max:this.max,minT:this.minT,maxT:this.maxT,low:this.tail.low(this.frames),
      step:this.timeline.step,...(points?{points:this.timeline.points}:{})};
  }
}
class History {
  constructor(dir,migrateIcon){this.migrateIcon=migrateIcon;this.dir=dir;this.rows=[];try{fs.mkdirSync(dir,{recursive:true});this.load();}catch(e){this.error=e.message;}}
  assertDirectory(){if(fs.lstatSync(this.dir).isSymbolicLink())throw Error('帧率记录目录不能是链接');}
  load(){
    this.assertDirectory();
    const rows=[];
    for(const entry of fs.readdirSync(this.dir,{withFileTypes:true})){
      const file=path.join(this.dir,entry.name);
      if(!entry.isFile() && !entry.isSymbolicLink())continue;
      if(entry.isFile() && /^[a-f\d-]{36}\.json$/.test(entry.name)){
        try{
          const r=JSON.parse(fs.readFileSync(file,'utf8'));
          if(r.id+'.json'===entry.name && Number.isFinite(r.end) && r.active>=10 && Array.isArray(r.points)&&r.points.length<=1800){for(const p of r.points)p.low??=p.min;rows.push(r);continue;}
        }catch{}
      }
      fs.unlinkSync(file);
    }
    rows.sort((a,b)=>b.end-a.end);this.rows=rows.slice(0,5);
    if(this.migrateIcon)for(const row of this.rows){
      const url=this.migrateIcon(row.icon);
      if(url!==row.icon){const file=path.join(this.dir,row.id+'.json');row.icon=url;const tmp=file+'.'+randomUUID()+'.tmp';fs.writeFileSync(tmp,JSON.stringify(row),{flag:'wx'});fs.renameSync(tmp,file);}
    }
    for(const r of rows.slice(5))fs.unlinkSync(path.join(this.dir,r.id+'.json'));
  }
  save(round){
    round.flush();if(round.totalMs<10000)return;
    this.assertDirectory();
    const row=round.snapshot(),file=path.join(this.dir,row.id+'.json');
    fs.writeFileSync(file+'.tmp',JSON.stringify(row),{flag:'wx'});fs.renameSync(file+'.tmp',file);this.load();
  }
  restore(rows){
    this.assertDirectory();
    for(const row of rows){
      if(this.rows.some(r=>r.id===row.id))continue;
      const dest=path.join(this.dir,row.id+'.json'),tmp=dest+'.'+randomUUID()+'.tmp';
      if(fs.lstatSync(dest,{throwIfNoEntry:false}))continue;
      fs.writeFileSync(tmp,JSON.stringify(row),{flag:'wx'});fs.renameSync(tmp,dest);
    }
    this.load();
  }
  remove(id){
    this.assertDirectory();
    for(const r of this.rows)if(id===null || r.id===id)fs.unlinkSync(path.join(this.dir,r.id+'.json'));
    this.load();
  }
}
module.exports={Round,History,Timeline};
