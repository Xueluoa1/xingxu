const fs=require('fs'), path=require('path');
const {spawn}=require('child_process');
const names=['xingxu_bridge_v1.json','battery_snapshot_v1.json','tray_config.json','tray_pid.txt'];
const {discover,safePath}=require('./periph-entry');
const idleState=()=>({installed:false,online:false,canCollect:false,collecting:false,devices:[],threshold:20});
const text=(x,n=120)=>typeof x==='string'?x.slice(0,n):'';
function read(dir,name){
  const file=path.join(dir,name), stat=fs.lstatSync(file,{throwIfNoEntry:false});
  if(!stat)return null;
  if(!stat.isFile()||stat.size>1024*1024)throw Error('快照格式无效');
  const value=JSON.parse(fs.readFileSync(file,'utf8').replace(/^\uFEFF/,''));
  if(!value||typeof value!=='object'||Array.isArray(value))throw Error('快照格式无效');
  return value;
}
function parse(data,cfg={}){
  const rows=data.devices??data.readings;if(!Array.isArray(rows))throw Error('缺少设备列表');
  const hidden=new Set(Array.isArray(cfg.hidden_devices)?cfg.hidden_devices:[]);
  const devices=[],seen=new Set();
  for(const r of rows.slice(0,256)){
    if(!r||typeof r!=='object')continue;
    const id=text(r.id||r.key||r.device_id);if(!id||seen.has(id)||hidden.has(id)||r.hidden)continue;
    seen.add(id);
    const name=text(cfg.custom_models?.[id])||text(cfg.device_names?.[id])||text(r.name||r.title)||id;
    const hint=[r.type,r.device_type,r.title,r.detail,name,r.subtitle,r.connection,r.transport,id].map(x=>text(x)).join(' ');
    const type=['mouse','keyboard','headset','gamepad','other'].includes(r.kind)?(r.kind==='other'?'device':r.kind):/手柄|gamepad|xinput|controller/i.test(hint)?'gamepad':r.is_headset||/耳机|耳麦|headset/i.test(hint)?'headset':/键盘|keyboard/i.test(hint)?'keyboard':/鼠标|mouse|harpe|razer viper/i.test(hint)?'mouse':'device';
    const connection=['2.4G','BT','XInput','HID'].includes(r.connection)?r.connection:/xinput/i.test(hint)?'XInput':/bluetooth|蓝牙|\bBT\b/i.test(hint)?'BT':/2[.]4|接收器|receiver|无线|dongle/i.test(hint)?'2.4G':'HID';
    const val=r.percent??r.percentage??r.battery_percent??r.level;
    const pct=Number.isFinite(val)&&val>=0&&val<=100?Math.round(val):null;
    const status=text(r.status), full=r.full===true||r.is_full===true||/充满|已满|^full$/i.test(status);
    const charging=r.charging===true||r.is_charging===true||/充电中|^charging$/i.test(status);
    const ts=r.updated_at??r.last_seen, stamp=typeof ts==='number'?(ts<1e11?ts*1000:ts):Date.parse(ts);
    devices.push({id,name,type,connection,pct,label:text(r.level_label||r.label,24),charging,full,
      stale:!!(r.stale||r.sleeping||r.connected===false||r.online===false),at:Number.isFinite(stamp)?stamp:0});
  }
  const t=data.notify_threshold??data.threshold??cfg.notify_threshold;
  return {devices,threshold:Number.isFinite(t)?Math.max(0,Math.min(100,t)):20};
}
class PeriphBridge{
  constructor(native,update,notify,dir,cycleFile){
    this.native=native;this.update=update;this.notify=notify;
    this.dir=dir||(process.env.LOCALAPPDATA&&path.join(process.env.LOCALAPPDATA,'Programs','DeviceBatteryViewer'));
    this.state=idleState();this.lastStart=-Infinity;this.lastTrayRequest=-Infinity;
    this.low=new Set();this.cycleFile=cycleFile;this.active=false;
  }
  start(){
    if(this.active)return;
    this.active=true;
    if(this.cycleFile){
      try{const keys=JSON.parse(fs.readFileSync(this.cycleFile,'utf8'));
        if(Array.isArray(keys))this.low=new Set(keys.slice(-256).filter(k=>typeof k==='string'&&k.length<=120));
      }catch{}
    }
    this.scan();
    if(this.state.installed){
      this.poll=setInterval(()=>this.scan(),30000);
      this.poll.unref();
    }
  }
  watch(){
    if(this.watcher)return;
    try{
      this.watcher=fs.watch(this.dir,(_event,file)=>{
        if(!file||names.includes(String(file).toLowerCase()))this.schedule();
      });
      this.watcher.on('error',()=>{this.watcher?.close();this.watcher=null;});
    }catch{}
  }
  schedule(){
    if(!this.active)return;
    clearTimeout(this.debounce);
    this.debounce=setTimeout(()=>this.scan(),120);
  }
  stop(){
    this.active=false;clearInterval(this.poll);clearInterval(this.onceTimer);clearTimeout(this.debounce);
    this.watcher?.close();this.watcher=null;this.poll=null;this.onceTimer=null;
    this.cancelRun();this.previous=null;this.snapshotKey=null;this.collectError='';this.entry=null;
    this.state=idleState();
  }
  cancelRun(reason=''){
    const run=this.run;
    if(!run||run.cancelled)return;
    run.cancelled=true;clearTimeout(run.timeout);this.collectError=reason;
    if(run.closeJob){run.closeJob();return;}
    if(!run.child.pid||run.child.exitCode!==null||run.child.signalCode!==null)return;
    // 某些宿主限制嵌套作业，只回收本次启动的 PID 及其解包子进程。
    const kill=spawn(path.join(process.env.SystemRoot,'System32','taskkill.exe'),['/T','/F','/PID',String(run.child.pid)],{windowsHide:true,stdio:'ignore'});
    kill.once('error',()=>run.child.kill());
    kill.once('exit',code=>{if(code)run.child.kill();});
  }
  publish(s){
    if(JSON.stringify(s)!==JSON.stringify(this.state)){this.state=s;this.update(s);}
  }
  collect(entry,reason){
    if(this.run)return '电量采集正在进行';
    const gap=reason==='refresh'?10000:30000;
    const now=performance.now();
    const remaining=gap-(now-this.lastStart);
    if(remaining>0)return '请在 '+Math.ceil(remaining/1000)+' 秒后刷新';
    // 再次探测，覆盖发现入口期间用户刚好打开托盘的情况。
    if(this.native.batteryMessage('probe')){this.schedule();return '监视器已上线';}
    this.lastStart=now;this.collectError='';
    let child;
    try{child=spawn(entry.exe,[...entry.args,'--once'],{cwd:entry.dir,windowsHide:true,stdio:'ignore',shell:false});}
    catch{this.collectError='无法启动静默采集';return this.collectError;}
    const run={child,key:this.snapshotKey};
    this.run=run;
    run.closeJob=this.native.collectorJob(child.pid);
    child.once('error',()=>{run.failed=true;});
    child.once('close',code=>{
      clearTimeout(run.timeout);run.closeJob?.();
      if(this.run!==run)return;
      this.run=null;
      if(!this.active)return;
      if(!run.cancelled&&(run.failed||code!==0))this.collectError='静默采集失败，已保留上次读数';
      this.scan('finished',run);
    });
    run.timeout=setTimeout(()=>this.cancelRun('静默采集超时，已保留上次读数'),15000);
    return '已开始静默采集';
  }
  scan(reason='observe',finished=null){
    if(!this.active||!this.dir)return;
    const online=this.native.batteryMessage('probe');
    const base={...idleState(),online,devices:this.state.devices,threshold:this.state.threshold};
    let dirExists=false,blocked=false,recorded=null,key=null;
    try{
      dirExists=!!fs.lstatSync(this.dir,{throwIfNoEntry:false});
      blocked=dirExists&&!safePath(this.dir,this.native,true);
      if(blocked)throw Error('不安全的数据目录');
      if(dirExists){
        this.watch();
        const standard=read(this.dir,names[0]);
        if(standard&&standard.schema!=='xingxu_periph_bridge_v1')throw Error('未知桥接版本');
        recorded=standard?.exe_path;
        const data=standard||read(this.dir,names[1]);
        if(data){
          Object.assign(base,parse(data,standard?{}:read(this.dir,names[2])||{}));
          key=JSON.stringify([data.revision,data.scanned_at,data.updated_at,base.devices]);
        }
      }
    }catch{base.error='电量快照暂不可读';}
    this.entry=online||blocked?null:discover(this.native,this.dir,recorded);
    base.canCollect=!!this.entry;
    base.installed=!!(online||dirExists||this.entry);
    if(!base.installed){
      this.stop();this.update(this.state);return '未找到外设监视器';
    }
    const fresh=key!==null&&key!==this.snapshotKey;
    const initialized=this.snapshotKey!=null;
    if(key!==null)this.snapshotKey=key;
    if(!base.error&&key!==null&&(online||fresh&&(initialized||this.run||finished))){
      this.compareDevices(base);
    }
    if(finished&&!finished.cancelled&&!this.collectError&&key===finished.key)this.collectError='监视器未写入新快照，已保留上次读数';
    let result;
    if(online||!this.entry){
      clearInterval(this.onceTimer);this.onceTimer=null;this.cancelRun();this.collectError='';
      if(online&&(reason==='refresh'||reason==='panel')){
        const now=performance.now(),gap=reason==='refresh'?10000:30000;
        if(now-this.lastTrayRequest>=gap){
          this.lastTrayRequest=now;
          result=this.native.batteryMessage('refresh')?'已发送刷新请求':'监视器未响应';
        }else result='已请求刷新，请稍后再试';
      }
    }else{
      if(!this.onceTimer){
        this.onceTimer=setInterval(()=>this.scan('auto'),120000);
        this.onceTimer.unref();
        if(reason==='observe')reason='auto';
      }
      if(['auto','panel','refresh'].includes(reason))result=this.collect(this.entry,reason);
    }
    base.collecting=!!this.run&&!this.run.cancelled&&!online;
    if(!base.error&&this.collectError)base.error=this.collectError;
    this.publish(base);
    return result;
  }
  compareDevices(base){
    const current=new Map();let changed=false;
    for(const d of base.devices){
      current.set(d.id,d);if(d.stale)continue;
      const old=this.previous?.get(d.id);let event='';
      if(d.full||((d.charging||old?.charging)&&d.pct!==null&&(d.pct>base.threshold||old?.pct!=null&&d.pct>old.pct))){
        if(this.low.delete(d.id))changed=true;
      }
      if(!d.charging&&!d.full&&d.pct!==null&&d.pct<=base.threshold&&!this.low.has(d.id))event='low';
      else if(old&&d.full&&!old.full)event='full';
      else if(old&&d.charging&&!old.charging)event='charging';
      else if(this.previous&&(!old||old.stale)&&d.connection!=='HID')event='connected';
      if(event&&this.notify(event,d)!==false&&event==='low'){this.low.add(d.id);changed=true;}
    }
    this.previous=current;
    if(changed&&this.cycleFile){
      try{fs.writeFileSync(this.cycleFile+'.tmp',JSON.stringify([...this.low].slice(-256)));fs.renameSync(this.cycleFile+'.tmp',this.cycleFile);}catch{}
    }
  }
  async action(kind){
    if(!this.active||!['open','refresh','panel'].includes(kind))return '未找到外设监视器';
    const result=this.scan(kind);
    if(kind!=='open')return result||(this.state.online?'实时联动中':'未找到静默采集入口');
    if(this.native.batteryMessage('probe'))return this.native.batteryMessage('open')?'已发送打开请求':'监视器未响应';
    const entry=this.entry;
    if(!entry)return '未找到监视器启动程序';
    return new Promise(resolve=>{
      const child=spawn(entry.exe,[...entry.args,'--ui'],{cwd:entry.dir,detached:true,windowsHide:true,stdio:'ignore',shell:false});
      child.once('error',()=>resolve('无法启动监视器'));
      child.once('spawn',()=>{child.unref();resolve('已启动监视器');});
    });
  }
}
module.exports={PeriphBridge,parse};
