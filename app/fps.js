const path=require('path');
const N=require('./native');
const {captures}=require('./fps-capture');
const {connectHelper}=require('./fps-helper');
const {Round,History}=require('./fps-stats');
const {fileIcon}=require('./file-icons');
const shellNames=/^(?:xingxu|electron|explorer|dwm|csrss|sihost|taskhostw|applicationframehost|lockapp|search(?:app|host|ui)|startmenuexperiencehost|shellexperiencehost|textinputhost|systemsettings|translucenttb|presentmon|wallpaper(?:32|64|engine)?|webwallpaper32|ui32|gamebar(?:ftserver|presencewriter)?|consent)\.exe$/i;
// 按完整的可执行文件名匹配；平台启动器与它启动的游戏分别识别。
const nonGames=new RegExp('^(?:'+[
  /chrome|msedge(?:webview2)?|firefox|brave|opera|vivaldi|browser|360chrome|360se|qqbrowser|sogouexplorer|quark|doubao/,
  /qq(?:music|nt)?|wechat|weixin|teams|ms-teams|discord|telegram|slack|dingtalk|feishu|lark|tim|wechatappex|wemeetapp|zoom/,
  /winword|excel|powerpnt|outlook|onenote|wps|et|wpp|code(?: - insiders)?|codex|cursor|devenv|idea64|notepad(?:\+\+)?|typora|obsidian|notion/,
  /cloudmusic|kugou|kwmusic|soda|qishui|lx-music-desktop|yesplaymusic|spotify|itunes|applemusic|foobar2000|aimp/,
  /mpv|vlc|potplayermini(?:64)?|potplayer(?:64)?|mpc-hc(?:64)?|bilibili|douyin|obs64|snipaste|pixpin|sharex|bandicam/,
  /aida64|hwinfo(?:64)?|cpuz|gpuz|msiafterburner|rtss|capframex/,
  /steam(?:webhelper|service)?|epicgameslauncher|unrealcefsubprocess|battle\.net|agent|riotclientservices|riotclientux(?:render)?|wegame|tgp_daemon|rail/,
  /eadesktop|eabackgroundservice|upc|galaxyclient|hyp|uu|uu_ball|leigod|qiyou|akspeedy/,
  /everything|listary|utools|7zfm|winrar|bandizip|nanazip|qbittorrent|thunder|baidunetdisk|aliyundrive|idman/,
  /taskmgr|powershell|pwsh|windowsterminal|cmd|conhost|wt|mintty/
].map(group=>group.source).join('|')+')\\.exe$','i');
function classify(p){
  if(!p||p.pid===process.pid||shellNames.test(path.basename(p.path))||/^(Progman|WorkerW|Shell_TrayWnd|Shell_SecondaryTrayWnd)$/.test(p.cls))return 'shell';
  return nonGames.test(path.basename(p.path))?'app':'game';
}
const blank=()=>({game:0,foreground:0});
class FpsMonitor{
  constructor(dir,state,notify,paused=()=>false,iconsChanged=()=>{}){
    this.iconsChanged=iconsChanged;this.state=state;this.notify=notify;this.paused=paused;this.history=new History(dir,require('./icon-cache').migrateIcon);
    this.error=this.history.error||'';
    this.group='none';this.helper=null;this.pending=null;this.page=false;this.target=blank();
    this.live={};this.local=captures(m=>this.receive(m));
    this.check();this.timer=setInterval(()=>this.tick(),500);
  }
  check(){try{this.group=N.permission();}catch(e){this.group='none';this.error=e.message;}this.checked=Date.now();return this.group;}
  get permission(){return this.helper?'helper':this.group;}
  stopGame(){
    if(this.round&&this.record){try{this.history.save(this.round);}catch(e){this.error='无法保存帧率记录 · '+e.message;}}
    if(this.round)this.iconsChanged();
    this.roundLease?.close();this.roundLease=null;this.round=null;this.roundTarget=null;this.exitSeen=0;
  }
  lock(p){
    if(this.game?.pid===p?.pid && this.lease?.alive())return;
    this.lease?.close();this.lease=null;
    this.game=p||null;
    if(p){this.lease=N.processLease(p.pid);if(!this.lease)this.game=null;}
  }
  receive(m){
    if(m.type==='stopped'&&m.slot==='game'&&this.round?.pid===m.pid&&!this.roundLease?.alive()){this.stopGame();return;}
    if(m.type==='error'){this.error=m.message;return;}
    if(m.type!=='frames'||!['game','foreground'].includes(m.slot)||!Number.isFinite(m.at)||!Array.isArray(m.bins)||!m.bins.length||m.bins.length>1000)return;
    if(!m.bins.every(b=>Array.isArray(b)&&Number.isSafeInteger(b[0])&&b[0]>=1e6&&b[0]<1e9&&Number.isInteger(b[1])&&b[1]>0&&b[1]<=1000))return;
    if(m.slot==='game'&&this.round?.pid===m.pid && this.game?.pid!==m.pid){this.round.add(m);return;}
    if(this.target[m.slot]!==m.pid)return;
    let count=0,ns=0;for(const [t,n] of m.bins){count+=n;ns+=t*n;}
    if(!ns)return;
    const fps=1e9*count/ns,old=this.live[m.slot];
    this.live[m.slot]={pid:m.pid,name:path.basename((m.slot==='game'?this.game:this.front)?.path||'','.exe'),
      fps,ms:ns/count/1e6,seen:Math.min(Date.now(),m.at+500),recent:[...(old?.pid===m.pid?old.recent:[]).slice(-39),fps]};
    this.error='';
    if(m.slot==='game'&&this.game && this.manualPid!==m.pid){
      if(this.round?.pid!==m.pid){
        this.stopGame();this.round=new Round(this.game,Math.min(Date.now(),m.at));this.record=this.state().settings.fpsRecord!==false;
        this.roundTarget=this.game;this.roundLease=N.processLease(m.pid);
        const r=this.round;fileIcon(this.game.path).then(icon=>{r.icon=icon;this.iconsChanged();}).catch(()=>{});
      }
      this.round.add(m);
    }
  }
  tick(){
    if(this.closing)return;
    try{
      const s=this.state(),record=s.settings.fpsRecord!==false;
      if(this.autoElevate===false && s.settings.fpsAutoElevate)this.prompted=false;
      this.autoElevate=s.settings.fpsAutoElevate;
      if(Date.now()-this.checked>30000)this.check();
      const widgets=s.on.widgets?s.widgets.filter(w=>w.type==='fps'&&w.vis&&(!this.paused()||w.top)):[];
      const island=s.on.island&&s.island;
      const needsGame=!!(island&&(island.contents.includes('fps')||island.fullscreen==='mini'))||record||this.page||widgets.some(w=>!['display','foreground'].includes(w.fpsMode));
      const needsFront=widgets.some(w=>w.fpsMode==='foreground');
      const allowed=this.group==='group'||!!this.helper;
      const front=(allowed||s.settings.fpsAutoElevate)&&(needsGame||needsFront)?N.foregroundProcess():null,kind=classify(front);
      if(this.lease && !this.lease.alive()){this.lock(null);this.manualPid=0;}
      const roundAlive=this.roundLease?.alive();
      if(this.round&&!roundAlive){this.exitSeen ||= Date.now();if(Date.now()-this.exitSeen>2500)this.stopGame();}
      if(this.manualPid && kind==='game' && front.pid!==this.manualPid)this.manualPid=0;
      if(needsGame && kind==='game' && allowed)this.lock(front);
      else if(!needsGame || !allowed)this.lock(null);
      else if(!this.game&&roundAlive)this.lock(this.roundTarget);
      if(this.round&&(!needsGame||!allowed))this.stopGame();
      if(this.round && this.record!==record){this.stopGame();this.manualPid=0;}
      this.front=kind!=='shell'?front:null;
      const game=this.game?.pid||0,foreground=allowed&&needsFront&&this.front?.pid!==game?this.front?.pid||0:0;
      this.target={game,foreground};
      if(this.helper)this.helper.set(this.target);else if(!this.pending)this.local(this.target);
      if(!allowed && !this.pending && s.settings.fpsAutoElevate===true && (needsGame&&kind==='game'||needsFront&&this.front) && !this.prompted){
        this.prompted=true;this.action('helper').catch(e=>this.error=e.message);
      }
      this.notify();
    }catch(e){this.error=e.message;this.notify();}
  }
  snapshot(detail=false){
    const fresh=slot=>{const m=this.live[slot];return m && m.pid===this.target[slot] && Date.now()-m.seen<=3000?m:null;};
    const game=fresh('game'),foreground=this.front?.pid===game?.pid?game:fresh('foreground');
    return {permission:this.permission,pending:!!this.pending,error:this.error||'',game,foreground,
      recording:!!(this.round&&this.record),round:this.round?.snapshot(Date.now(),detail)||null,
      ...(detail?{history:this.history.rows.map(({points,...head})=>head)}:{})};
  }
  async action(cmd,id){
    if(this.closing)return;
    if(cmd==='check'){this.error='';this.check();}
    else if(cmd==='end'){this.manualPid=this.game?.pid;this.stopGame();}
    else if(cmd==='delete' && typeof id==='string')this.history.remove(id);
    else if(cmd==='clear')this.history.remove(null);
    else if(cmd==='detail')return this.history.rows.find(r=>r.id===id)||null;
    else if(cmd==='stop'){
      this.prompted=true;
      if(this.helper)await this.helper.stop();
    }else if(cmd==='grant'||cmd==='helper'){
      if(this.pending||this.helper&&cmd==='helper')return;
      this.error='';this.prompted=true;
      this.pending=(async()=>{
        if(cmd==='grant'){
          const proc=await N.elevate(['--grant-fps-group','--sid='+N.userSid()]);
          const result=await proc.done;if(result)throw Error('加入性能日志用户组失败 ('+result+')');
        }else{
          await this.local(blank());
          if(this.closing)return;
          this.connectAbort=new AbortController();
          const h=await connectHelper(m=>this.receive(m),this.connectAbort.signal);
          if(this.closing){await h.stop();return;}
          this.helper=h;
          h.done.then(()=>{if(this.helper===h){this.helper=null;this.check();}});
        }
      })();
      try{await this.pending;}catch(e){this.error=e.message;}finally{this.pending=null;this.check();}
    }
    if(cmd==='clear'||cmd==='delete')this.iconsChanged();
    if(!this.closing)this.notify();
  }
  async close(){
    this.closing=true;clearInterval(this.timer);
    this.connectAbort?.abort();
    if(this.helper)await this.helper.stop();
    await this.local(blank());this.stopGame();this.lock(null);
  }
}
module.exports=FpsMonitor;
