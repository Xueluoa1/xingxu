const {app,BrowserWindow,ipcMain,screen,shell,Menu}=require('electron');
const path=require('path'),fs=require('fs');
const {PeriphBridge}=require('./periph-bridge');
const {bounds,localPath,limit,modes}=require('./island-state');
const {iconEntry}=require('./file-icons');
function available(p){
  if(!localPath(p))return false;
  try{const st=fs.statSync(p);return st.isFile()||st.isDirectory();}catch{return false;}
}
const pathKey=p=>path.normalize(p).replace(/\\+$/,'').toLowerCase();
class Island{
  constructor({windows,state,display,native,changed,fit,wallpaper,configure,updateHit}){
    this.shelfFocusable=false;this.inputFocusable=false;this.draggingOut=false;this.shelfPress=null;
    this.updateHit=updateHit;
    this.deliveries=new Map();
    this.serial=0;this.W=windows;this.state=state;this.display=display;this.native=native;this.changed=changed;this.fit=fit;this.wallpaper=wallpaper;this.configure=configure;
    this.bridge=new PeriphBridge(native,()=>{this.send();this.W.cc?.webContents.send('island:status',this.status());},(kind,device)=>{
      if(!this.cfg.alerts)return false;
      return this.notice({kind,device},4000);
    },undefined,path.join(app.getPath('userData'),'island-low.json'));
    ipcMain.handle('island:action',(e,cmd,arg)=>{
      if(this.owns(e))return this.action(cmd,arg);
      if(e.sender===this.W.cc?.webContents&&e.senderFrame===e.sender.mainFrame){
        if(cmd==='status')return this.status();
        if(cmd==='refresh'||cmd==='monitor')return this.action(cmd);
      }
      return false;
    });
    ipcMain.handle('island:drag',(e,gesture)=>this.owns(e)?this.pressFile(e,gesture):{ok:false,message:'无效的拖放来源'});
    ipcMain.on('island:release',(e,escape)=>{
      if(this.owns(e)&&this.shelfPress&&(escape===true||!this.native.shelfDragHeld()))this.releasePress();
    });
    ipcMain.on('island:offset',(e,phase)=>{if(this.owns(e))this.move(phase);});
    ipcMain.on('island:get',e=>{e.returnValue=this.owns(e)?this.snapshot():null;});
  }
  get cfg(){return this.state().island;}
  get win(){return this.W.island;}
  get holdingFile(){return !!this.shelfPress||this.draggingOut;}
  owns(e){return !!this.win&&e.sender===this.win.webContents&&e.senderFrame===e.sender.mainFrame;}
  status(){const p=this.bridge.state;return {installed:p.installed,online:p.online,canCollect:p.canCollect,collecting:p.collecting};}
  snapshot(){
    const d=this.display().bounds,b=this.win?.getBounds()||d;
    return {peripherals:this.bridge.state,offset:this.cfg.offset,full:!!this.full,notice:this.card||null,wall:this.wallpaper(),
      screen:{x:b.x-d.x,y:b.y-d.y,width:d.width,height:d.height}};
  }
  send(){if(this.win&&!this.win.isDestroyed())this.win.webContents.send('island:live',this.snapshot());}
  sync(){
    if(!this.state().on.island){this.stop();return;}
    if(!this.win){
      const b=new BrowserWindow({...bounds(this.display().bounds,this.cfg),show:false,frame:false,transparent:true,
        focusable:false,alwaysOnTop:true,skipTaskbar:true,hasShadow:false,resizable:false,fullscreenable:false,maximizable:false,minimizable:false,movable:false,
        webPreferences:{preload:path.join(__dirname,'preload.js'),spellcheck:false}});
      this.W.island=b;b._hit={rects:[],capture:false};b._ignore=true;b.setIgnoreMouseEvents(true,{forward:true});
      b.setAlwaysOnTop(true,'screen-saver');
      b.on('blur',()=>{
        if(this.win!==b||b.isDestroyed()||this.holdingFile)return;
        this.inputFocusable=false;this.syncFocusable();
      });
      b.on('closed',()=>{if(this.win===b){this.W.island=null;this.release();}});
      b.once('ready-to-show',()=>{if(this.win===b){b._ready=true;this.visibility();this.send();}});
      b.loadFile(path.join(__dirname,'ui/island.html'),{query:{role:'island'}}).catch(()=>{if(this.win===b)this.stop();});
      this.bridge.start();
      if(this.bridge.state.installed){const msg=this.native.batteryUpdatedMessage();if(msg)b.hookWindowMessage(msg,()=>this.bridge.schedule());}
    }
    const enabled=n=>n.kind==='track'?this.cfg.music&&this.cfg.trackAlerts:n.kind==='timer'?this.cfg.timerAlerts:this.cfg.alerts;
    if(this.queue)this.queue=this.queue.filter(([n])=>enabled(n));
    if(this.card&&!enabled(this.card))this.endNotice();
    this.place();this.checkFull();this.armTimer();
  }
  release(){
    this.releasePress();
    for(const delivery of this.deliveries.values())clearTimeout(delivery.timeout);
    this.deliveries.clear();
    this.shelfFocusable=false;this.inputFocusable=false;this.draggingOut=false;
    this.bridge.stop();clearTimeout(this.cardTimeout);clearTimeout(this.alarm);
    this.noticePanel=false;this.queue=[];this.card=this.full=this.dragOrigin=this.deadline=null;this.generation=(this.generation||0)+1;
  }
  stop(){if(!this.win)return;const b=this.win;this.W.island=null;this.release();b.destroy();}
  place(){if(!this.win)return;this.fit(this.win,bounds(this.display().bounds,this.cfg));this.send();}
  checkFull(){
    if(!this.win)return;
    const d=this.display(),r=screen.dipToScreenRect(null,d.bounds);
    const full=this.cfg.fullscreen!=='show'&&this.native.islandFullscreen({left:r.x,top:r.y,right:r.x+r.width,bottom:r.y+r.height});
    if(this.full!==full){this.full=full;this.send();}
    this.visibility();
  }
  visibility(){
    const b=this.win;if(!b?._ready)return;
    const show=this.holdingFile||!this.full||!!this.card||this.noticePanel||this.cfg.fullscreen==='mini';
    if(show&&!b.isVisible())b.showInactive();else if(!show&&b.isVisible())b.hide();
  }
  notice(data,ms){
    if(!this.win)return;
    // 低电量和计时完成优先保留；同时到达的外设提醒依次显示。
    if(this.card&&data.kind!=='track'&&data.kind!=='timer'){
      this.queue??=[];if(this.queue.length>=24)return false;
      this.queue.push([data,ms]);return true;
    }
    if(this.card&&this.card.kind!=='track'&&data.kind==='track')return;
    clearTimeout(this.cardTimeout);this.card={...data,id:++this.serial,until:Date.now()+ms};this.remaining=null;this.send();this.visibility();
    this.cardTimeout=setTimeout(()=>this.endNotice(),ms);
    return true;
  }
  endNotice(){
    clearTimeout(this.cardTimeout);this.card=null;this.remaining=null;
    const next=this.queue?.shift();
    if(next)this.notice(...next);else{this.send();this.visibility();}
  }
  holdNotice(id,hold){
    if(!this.card||id!==this.card.id)return;
    if(hold&&this.remaining==null){
      this.remaining=Math.max(1,this.card.until-Date.now());clearTimeout(this.cardTimeout);
    }else if(!hold&&this.remaining!=null){
      this.card.until=Date.now()+this.remaining;this.cardTimeout=setTimeout(()=>this.endNotice(),this.remaining);this.remaining=null;
    }
  }
  menu(itemPath){
    const option=(key,value,label)=>({label,type:'radio',checked:this.cfg[key]===value,click:()=>this.configure(key,value)});
    const item=this.cfg.shelf.find(i=>i.p===itemPath);
    let choice=null;
    const items=item?[['open','打开'],['reveal','在文件夹中显示'],['remove','移除']].map(([cmd,label])=>({label,click:()=>{choice=cmd;}})):[
      ...[['top','顶部'],['left','左侧'],['right','右侧']].map(([v,l])=>option('edge',v,l)),
      {type:'separator'},option('form','capsule','常驻胶囊'),option('form','strip','贴边呼吸条'),{type:'separator'},
      ...[['settings','打开灵动岛设置…'],['reset','恢复默认设置'],['hide','隐藏灵动岛']].map(([k,label])=>({label,click:()=>this.configure(k)}))
    ];
    return new Promise(resolve=>Menu.buildFromTemplate(items).popup({window:this.win,callback:()=>setImmediate(()=>resolve(choice))}));
  }
  armTimer(){
    const end=this.cfg.timer?.end||0;if(end===this.deadline)return;
    clearTimeout(this.alarm);this.deadline=end;
    if(end)this.alarm=setTimeout(()=>this.finishTimer(),Math.max(0,Math.min(86400000,end-Date.now())));
  }
  finishTimer(){
    const t=this.cfg.timer;if(!this.win||!t?.end)return;
    if(t.end>Date.now()){this.deadline=null;this.armTimer();return;}
    this.cfg.timer=null;this.deadline=null;this.changed();if(this.cfg.timerAlerts)this.notice({kind:'timer',minutes:t.minutes},4000);
  }
  move(phase){
    const d=this.display().bounds,side=this.cfg.edge!=='top',pt=screen.getCursorScreenPoint(),pos=side?pt.y:pt.x;
    if(phase==='begin'){this.dragOrigin={pos,offset:this.cfg.offset};return;}
    if(!this.dragOrigin)return;
    if(phase==='end'){this.dragOrigin=null;this.changed();return;}
    if(phase!=='update')return;
    const range=side?d.height:d.width;
    if(range>0){const raw=this.dragOrigin.offset+100*(pos-this.dragOrigin.pos)/range;
      const offset=Math.abs(raw)<=2?0:limit(raw,-45,45);if(this.cfg.offset!==offset){this.cfg.offset=offset;this.place();}}
  }
  async add(paths){
    if(!Array.isArray(paths))return 0;
    const b=this.win, generation=this.generation, list=this.cfg.shelf;
    let count=0,duplicates=0,full=0,invalid=0;
    for(const value of paths.slice(0,256)){
      const p=localPath(value),has=()=>list.some(i=>i.p.toLowerCase()===p.toLowerCase());
      if(!p||!available(p)){invalid++;continue;}
      if(has()){duplicates++;continue;}
      if(list.length>=24){full++;continue;}
      let icon={};try{icon=await iconEntry(p);}catch{}
      if(this.win!==b||this.generation!==generation||this.cfg.shelf!==list)break;
      if(has()){duplicates++;continue;}if(list.length>=24){full++;continue;}
      list.push({p,n:path.basename(p)||p,...icon});count++;
    }
    if(count)this.changed();return {count,duplicates,full,invalid};
  }
  syncFocusable(){
    const b=this.win,allow=this.holdingFile||this.shelfFocusable||this.inputFocusable;
    if(b&&!b.isDestroyed()&&b.isFocusable()!==allow)b.setFocusable(allow);
  }
  cursorInside(pt=screen.getCursorScreenPoint()){
    const b=this.win;
    if(!b||b.isDestroyed()||!b.isVisible())return false;
    const bounds=b.getContentBounds(),zoom=b.webContents.getZoomFactor();
    const x=(pt.x-bounds.x)/zoom,y=(pt.y-bounds.y)/zoom;
    return b._hit.rects.some(([l,t,w,h])=>x>=l&&y>=t&&x<l+w&&y<t+h);
  }
  pressFile(event,gesture){
    const {paths,x,y}=gesture||{},b=this.win;
    if(!this.shelfFocusable||!b.isVisible()||this.holdingFile||!Array.isArray(paths)||!paths.length||paths.length>24||
       !Number.isFinite(x)||!Number.isFinite(y))return {ok:false,hover:this.cursorInside(),message:'无效的文件选择'};
    if(!this.native.shelfDragHeld())return {ok:true,hover:this.cursorInside()};
    const bounds=b.getContentBounds(),zoom=event.sender.getZoomFactor(),dx=x*zoom,dy=y*zoom;
    if(dx<0||dy<0||dx>=bounds.width||dy>=bounds.height)return {ok:false,hover:this.cursorInside(),message:'无效的拖放起点'};
    if(b._ignore){b.setIgnoreMouseEvents(false);b._ignore=false;}
    return new Promise(resolve=>{
      this.shelfPress={paths,x:bounds.x+dx,y:bounds.y+dy,resolve};
      this.trackFile(screen.getCursorScreenPoint());
    });
  }
  releasePress(){
    if(!this.shelfPress)return;
    this.shelfPress.resolve({ok:true,hover:this.cursorInside()});this.shelfPress=null;
  }
  async trackFile(pt){
    const press=this.shelfPress;if(!press)return;
    if(!this.native.shelfDragHeld()){this.releasePress();this.visibility();return;}
    if(Math.max(Math.abs(pt.x-press.x),Math.abs(pt.y-press.y))<4)return;
    // 先交接给原生拖放。OLE 的嵌套消息循环也可能再次运行命中检测。
    this.shelfPress=null;this.draggingOut=true;
    const b=this.win;
    let result;
    try{
      result=await this.drag(press.paths);
    }catch(err){
      if(process.env.XX_DEBUG)console.warn('[island:drag]',err);
      result={ok:false,message:'无法拖出文件，请重试'};
    }finally{
      if(this.win===b){this.draggingOut=false;this.syncFocusable();this.visibility();}
      this.updateHit();
      press.resolve({...result,started:true,hover:this.win===b&&this.cursorInside()});
    }
  }
  async drag(paths){
    const requested=new Set(paths),chosen=this.cfg.shelf.filter(i=>requested.has(i.p)&&available(i.p));
    if(!chosen.length)return {ok:false,message:'原文件已移动或删除'};
    const b=this.win, cfg=this.cfg;
    const {dragFiles}=require('./shelf-drag');
    this.syncFocusable();
    if(!this.native.shelfDragHeld())return {ok:true};
    if(!b.isFocused())b.focus();
    this.updateHit();
    const hwnd=this.nativeHandle(b);
    const desks=[this.W.desk,this.W.deskTop].filter(w=>w&&!w.isDestroyed())
      .map(w=>({w,id:w.webContents.id}));
    const token=++this.serial;
    const delivery={cfg,chosen,pending:new Set(desks.map(d=>d.id)),internal:false,accepted:new Set()};
    this.deliveries.set(token,delivery);
    try{
      for(const {w} of desks)w.webContents.send('relay:shelfStart',{token,count:chosen.length});
      const targets=desks.map(({w,id})=>[id,this.nativeHandle(w)]);
      const result=await dragFiles(hwnd,chosen.map(i=>i.p),targets);
      if(!result?.dropped||this.deliveries.get(token)!==delivery)return {ok:true};
      delivery.dropped=true;delivery.internal||=!!result.desktop;
      for(const {w,id} of desks)if(w.isDestroyed())delivery.pending.delete(id);
      // Chromium may finish the native Drop before its renderer has finished saving icons.
      // The renderer replies after its drop handler commits; a missing internal receipt consumes nothing.
      if(delivery.pending.size){
        delivery.timeout=setTimeout(()=>this.settleDelivery(token,delivery),30000);
      }else this.settleDelivery(token,delivery);
    }finally{
      for(const {w} of desks)if(!w.isDestroyed())w.webContents.send('relay:shelfEnd',{token,dropped:!!delivery.dropped});
      if(!delivery.timeout)this.deliveries.delete(token);
    }
    return {ok:true};
  }
  nativeHandle(b){
    const h=b.getNativeWindowHandle();
    return h.length===8?h.readBigUInt64LE():BigInt(h.readUInt32LE());
  }
  receipt(sender,token,widget,paths){
    const d=this.deliveries.get(token);
    if(!d?.pending.has(sender))return;
    if(typeof widget==='string'&&paths===null){d.internal=true;return;}
    if(!d.dropped)return;
    d.pending.delete(sender);
    if(widget!==null){
      d.internal=true;
      const w=this.state().widgets.find(w=>w.id===widget);
      if(w&&Array.isArray(paths)){
        const bound=w.type==='photo'?[w.link]:['launch','folder','organizer'].includes(w.type)?w.items:[];
        const saved=new Set((bound||[]).filter(i=>typeof i?.p==='string').map(i=>pathKey(i.p)));
        for(const p of paths.slice(0,24)){
          if(typeof p==='string'&&saved.has(pathKey(p)))d.accepted.add(pathKey(p));
        }
      }
    }
    if(!d.pending.size)this.settleDelivery(token,d);
  }
  settleDelivery(token,d){
    clearTimeout(d.timeout);this.deliveries.delete(token);
    if(this.cfg!==d.cfg)return;
    const sent=new Set(d.chosen.filter(i=>!d.internal||d.accepted.has(pathKey(i.p))));
    const remaining=d.cfg.shelf.filter(i=>!sent.has(i));
    if(remaining.length!==d.cfg.shelf.length){d.cfg.shelf=remaining;this.changed();}
  }
  async action(cmd,arg){
    const cfg=this.cfg,s=this.state();
    switch(cmd){
      case 'menu':return this.menu(arg);
      case 'notice-hover':this.holdNotice(arg?.id,arg?.hold===true);return true;
      case 'notice-open':if(this.card?.id===arg){this.noticePanel=true;this.endNotice();}return true;
      case 'panel-closed':this.noticePanel=false;this.visibility();return true;
      case 'shelf-focusable':this.shelfFocusable=arg===true;this.syncFocusable();return true;
      case 'focus':this.inputFocusable=arg===true;this.syncFocusable();if(this.inputFocusable&&!this.win.isFocused())this.win.focus();return true;
      case 'shelf-add':return this.add(arg);
      case 'open':return cfg.shelf.some(i=>i.p===arg)&&available(arg)?(await shell.openPath(arg))||true:'文件已移动或删除';
      case 'compact':if(!modes.includes(arg)||!cfg.contents.includes(arg))return false;cfg.compact=arg;break;
      case 'todo-add':if(typeof arg!=='string'||!arg.trim())return false;s.todos.unshift({id:require('crypto').randomUUID(),t:arg.trim().slice(0,256),d:false});break;
      case 'todo-toggle':{
        if(!Number.isInteger(arg?.i)||arg.i<0||arg.i>=s.todos.length)return false;
        const item=s.todos[arg.i];if(item.t!==arg.t)return false;
        item.d=!item.d;break;
      }
      case 'timer-toggle':{
        const t=cfg.timer;if(!t)return false;
        if(t.end){if(t.end<=Date.now()){this.finishTimer();return true;}cfg.timer={minutes:t.minutes,left:Math.ceil((t.end-Date.now())/1000)};}
        else cfg.timer={minutes:t.minutes,end:Date.now()+t.left*1000};
        this.armTimer();break;
      }
      case 'timer':if(arg===0)cfg.timer=null;else if(Number.isInteger(arg)&&arg>=1&&arg<=1440)cfg.timer={minutes:arg,end:Date.now()+arg*60000};else return false;this.armTimer();break;
      case 'panel':case 'refresh':case 'monitor':return this.bridge.action(cmd==='monitor'?'open':cmd);
      default:return false;
    }
    this.changed();return true;
  }
}
module.exports=Island;
