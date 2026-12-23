/* =================== 公共：常量、工具、状态与实时数据 =================== */
const $=s=>document.querySelector(s);
const X=window.xx;
const PRESETS={classic:'经典',neu:'拟态',glass:'玻璃',glass2:'玻璃2',amber:'茶珀',dark:'深色',gold:'流金',aurora:'极光',jade:'青岚',sand:'暖砂',minimal:'素白',mono:'墨白',liquid:'液态玻璃'};
const PRESET_AC={classic:'#6c5ce7',neu:'#7c83db',glass:'#a99bff',glass2:'#3fbf7f',amber:'#f09256',dark:'#8b7bff',gold:'#e8b963',aurora:'#22d3ee',jade:'#6ec49a',sand:'#c87a28',minimal:'#22c55e',mono:'#111111',liquid:'#7dd3fc'};
const PRESET_R={classic:14,neu:26,glass:18,glass2:18,amber:18,dark:14,gold:14,aurora:12,jade:16,sand:20,minimal:22,mono:10,liquid:22};
const FONTS=['Microsoft YaHei UI','SimSun','KaiTi','FangSong','Segoe UI','Consolas'];
const WTYPES={
  translate:{n:'划词翻译',ic:'\uE8C1',c:'#408cd9',d:'选词或输入文本，查看翻译历史',w:364,h:316},
  ai_quota:{n:'AI 额度',ic:'\uE9D9',c:'#976ad4',d:'查询余额与剩余额度',w:350,h:286},
  bilibili:{n:'哔哩哔哩',ic:'\uE714',c:'#ed76a5',d:'查看未读消息和每日登录',w:350,h:280},
  privacy:{n:'隐私传感器',ic:'\uE72E',c:'#169873',d:'查看摄像头、麦克风和定位占用',w:340,h:198},
  notify:{n:'系统通知',ic:'\uEA8F',c:'#557cca',d:'按应用汇总 Windows 通知',w:350,h:270},
  clock:{n:'时间与日期',ic:'',c:'#6c5ce7',d:'当前时间、日期、星期',w:300,h:140},
  weather:{n:'天气',ic:'',c:'#f0a030',d:'当前天气与未来 5 天趋势，城市可在设置中修改',w:300,h:180},
  sys:{n:'系统状态',ic:'',c:'#2fbf8f',d:'CPU、内存、磁盘、网络实时占用',w:300,h:190},
  music:{n:'音乐信息',ic:'',c:'#e6393f',d:'自动识别正在播放的音乐，可切歌、暂停',w:360,h:150},
  lyrics:{n:'歌词显示',ic:'',c:'#ff6b9a',d:'自动匹配歌词，随播放进度滚动',w:360,h:300},
  todo:{n:'待办',ic:'',c:'#3a8ee6',d:'快速记事、勾选完成或删除',w:300,h:250},
  launch:{n:'快捷启动',ic:'',c:'#8a63d2',d:'Dock 栏：把桌面快捷方式或文件拖进来，自动均分间距；可添加多个',w:420,h:96},
  folder:{n:'文件夹',ic:'\uE838',c:'#b07738',d:'点击展开，按项目整理文件、文件夹与快捷方式',w:136,h:136},
  organizer:{n:'收纳盒',ic:'\uE8B7',c:'#347a82',d:'拖入文件、程序或快捷方式，双击图标打开；随盒子尺寸自动排列',w:320,h:320},
  calendar:{n:'日历',ic:'',c:'#e57a3a',d:'月历视图，周末标识',w:300,h:290},
  fps:{n:'FPS 显示',ic:'',c:'#e0457b',d:'游戏帧率、帧耗时与所在屏幕刷新率',w:250,h:150},
  photo:{n:'相框',ic:'\uE91B',c:'#d9822b',d:'放一张图片铺满插件；可绑定程序 / 文件 / 文件夹，双击打开',w:300,h:220},
  sysentry:{n:'系统功能入口',ic:'',c:'#607080',d:'回收站、此电脑、系统设置、下载、控制面板',w:320,h:96},
};
const TWTYPES={
  time:{n:'时间显示',ic:'',forms:{'icon-text':'图标+文字',text:'纯文字'}},
  date:{n:'日期显示',ic:'',forms:{'icon-text':'图标+文字',text:'纯文字'}},
  weather:{n:'天气信息',ic:'',forms:{'icon-text':'图标+文字',text:'纯文字'}},
  lyric:{n:'歌词短句',ic:'',forms:{lyric:'仅显示歌词','icon-text':'图标+歌词'}},
  sys:{n:'系统资源',ic:'',forms:{'icon-text':'图标+数字',text:'纯文字'}},
  notify:{n:'待办提醒',ic:'',forms:{'icon-text':'图标+文字',text:'纯文字'}},
};
const SC={
  pc:{n:'此电脑',ic:'',bg:'#3a6ea5',p:'shell:MyComputerFolder'},bin:{n:'回收站',ic:'',bg:'#607080',p:'shell:RecycleBinFolder'},
  settings:{n:'设置',ic:'',bg:'#555a70',p:'ms-settings:'},dl:{n:'下载',ic:'',bg:'#c98a1a',p:'shell:Downloads'},
  cpanel:{n:'控制面板',ic:'',bg:'#4a6a5a',p:'control'},
};
const SYS_ITEMS=['bin','pc','settings','dl','cpanel'];
const IC={play:'',pause:'',prev:'',next:'',check:'',x:'',add:'',del:'',eye:'',eyeOff:'',pin:'',lock:'',img:'',crop:'',warn:'',style:'',edit:'',file:'',cc:''};

let _u=Date.now();function uid(){return 'k'+(_u++).toString(36)}
const pad=n=>String(n).padStart(2,'0');
const WK='日一二三四五六';
const esc=s=>String(s??'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const clamp=(v,a,b)=>Math.max(a,Math.min(b,v));
const fmt=s=>`${Math.floor(s/60)}:${pad(Math.floor(s%60))}`;
function hexA(h,a){const n=parseInt(h.slice(1),16);return `rgba(${n>>16},${n>>8&255},${n&255},${a})`}
const lum=h=>{const v=parseInt(h.slice(1),16);return((v>>16)*.299+(v>>8&255)*.587+(v&255)*.114)};
const parseLrc=LyricTimeline.parse;
function effPreset(w){return w.s.preset||S.preset}
const LIGHT_PRESETS=['classic','glass2','sand','minimal','mono','neu'];
const PRESET_BASE={classic:'#fafafd',neu:'#e9ecf2',glass:'#293848',glass2:'#e3f5f8',amber:'#32251d',dark:'#16161c',gold:'#1c1916',aurora:'#10192a',jade:'#1d2d29',sand:'#f0e7d8',minimal:'#ffffff',mono:'#ffffff',liquid:'#416477'};
const LY_HI={neu:'#5d64c9',amber:'#ffb37e',gold:'#f5c26b',aurora:'#38bdf8',jade:'#8ce0b5',sand:'#b8651b',minimal:'#111111',mono:'#000000'};
function lyC(light){return S.ly.c||(light?'#2e3238':'#ffffff')}
let coverUrl='',coverSeed=null,colors=new Map();
function clearCoverColor(){coverUrl='';coverSeed=null;colors.clear();}
function musicAccent(bg,enabled){
  const url=LIVE.media?.thumbUrl;
  if(!url){clearCoverColor();return null;}
  if(!enabled)return null;
  if(url!==coverUrl){
    coverUrl=url;coverSeed=null;colors.clear();
    X.coverSeed(url).then(seed=>{if(coverUrl!==url)return;coverSeed=seed;if(seed)window.onLive?.('cover');});
  }
  if(coverSeed&&!colors.has(bg)){if(colors.size>=32)colors.clear();colors.set(bg,CoverColor.palette(coverSeed,bg));}
  return colors.get(bg)?.ac||null;
}
function lyH(light,preset,bg){return S.ly.hc||musicAccent(bg||PRESET_BASE[preset]||(light?'#ececf2':'#20242d'),S.ly.coverColor)||LY_HI[preset]||(light?'#0f8a4c':'#f5c26b')}
const newStyle=()=>({preset:null,op:80,ac:null,bg:null,font:'Microsoft YaHei UI',fs:100,r:null});
function fmtRate(b){if(b<1024)return Math.round(b)+'B';if(b<1048576)return (b/1024).toFixed(b<10240?1:0)+'K';return (b/1048576).toFixed(1)+'M'}

/* ---- 状态：主进程持有，各窗口修改后提交，再由主进程广播给其他窗口 ---- */
let S=X.getState(),ENV=X.env();
const save=()=>X.setState(S);
// Paint a temporary scalar. Never include an uncommitted preview in another window's save.
X.on('previewStyle',msg=>{
  const key=msg?.key;if(typeof key!=='string')return;
  const [group,prop]=key.split('.');
  const value=msg.value,role=X.role;
  if(!(Number.isFinite(value)||typeof value==='string'&&/^#[0-9a-f]{6}$/i.test(value)))return;
  let target,draw;
  if(role.startsWith('desk')&&group==='w'&&['op','fs','r','imgDim','bg','ac'].includes(prop)){
    const w=S.widgets.find(v=>v.id===msg.id);if(!w||!mine(w))return;
    target=w.s;draw=()=>styleWidget(w);
  }else if(role.startsWith('desk')&&group==='ly'&&['fs','op','c','hc'].includes(prop)){
    target=S.ly;draw=()=>{for(const w of S.widgets)if(w.type==='lyrics'&&mine(w))styleWidget(w)};
  }else if(role==='bar'&&(group==='t'&&['tc','icc','nc','width','bo'].includes(prop)||group==='tbOff'&&['l','r'].includes(prop))){
    target=group==='t'?S.tbw.find(v=>v.id===msg.id):S.tbOff;draw=()=>render();
  }else if(role==='island'&&group==='island'&&['op','bg','ac','r','scale','gap','offset','thickness','stickerScale'].includes(prop)){
    target=S.island;draw=()=>render();
  }
  if(!target||!draw)return;
  const exists=Object.hasOwn(target,prop),previous=target[prop];
  try{target[prop]=value;draw()}finally{if(exists)target[prop]=previous;else delete target[prop]}
});
let undoPending=0,toastEpoch=0;
function clearToasts(){toastEpoch++;$('#toast')?.replaceChildren();}
function toast(ic,msg,action){
  let host=$('#toast');if(!host){host=document.createElement('div');host.id='toast';(X.role==='island'?$('#island'):document.body).append(host);}
  const row=document.createElement('div');row.innerHTML='<i class="i">'+ic+'</i><span>'+msg+'</span>';
  if(action){const button=document.createElement('button');button.type='button';button.textContent='撤销';
    button.onclick=async e=>{e.stopPropagation();button.disabled=true;if(await action()===false){button.disabled=false;return}remove();};row.append(button);}
  function remove(){if(!row.isConnected)return;row.remove();if(typeof reportHit==='function')reportHit();window.onToastChange?.();}
  host.append(row);if(typeof reportHit==='function')reportHit();
  setTimeout(remove,action?5000:2600);
}
async function removeWithUndo(kind,arg,msg){
  const epoch=toastEpoch;undoPending++;
  try{
    const token=await X.remove(kind,arg);
    if(token&&epoch===toastEpoch)toast(IC.del,msg,async()=>{const ok=await X.undo(token);if(!ok)toast(IC.warn,'未能撤销，请在有效期内重试');return ok;});
  }finally{undoPending--;window.onToastChange?.();}
}
async function fileAction(p,reveal=false){
  const result=await (reveal?X.reveal(p):X.open(p));
  if(result!==true)toast(IC.warn,esc(result||'无法打开目标'));
  return result===true;
}
X.on('feedback',msg=>toast(IC.warn,esc(msg)));
function seekMedia(sec){
  const m=LIVE.media;if(m&&m.dur>0&&Number.isFinite(sec))X.seek(clamp(sec,0,m.dur),m.title+'|'+m.artist);
}
// 拖动中只预览，松手提交一个 SMTC 命令。
let seekDrag=null;
function pointTime(el,x){const r=el.getBoundingClientRect();return clamp((x-r.left)/Math.max(1,r.width),0,1)*(LIVE.media?.dur||0);}
document.addEventListener('pointerdown',ev=>{
  const el=ev.target.closest('[data-seek]');if(!el||ev.button!==0||!LIVE.media?.dur)return;
  ev.preventDefault();ev.stopPropagation();el.setPointerCapture(ev.pointerId);
  seekDrag={el,id:ev.pointerId,key:LIVE.media.title+'|'+LIVE.media.artist,sec:pointTime(el,ev.clientX)};
},true);
document.addEventListener('pointermove',ev=>{
  const el=seekDrag?.el||ev.target.closest('[data-seek]');if(!el||!LIVE.media?.dur)return;
  const sec=pointTime(el,ev.clientX);el.title=fmt(sec);
  if(seekDrag?.id===ev.pointerId){seekDrag.sec=sec;const pct=sec/LIVE.media.dur;
    if(el.tagName==='PROGRESS')el.value=pct;else if(el.firstElementChild)el.firstElementChild.style.width=pct*100+'%';}
});
document.addEventListener('pointerup',ev=>{
  if(seekDrag?.id!==ev.pointerId)return;
  const {el,key}=seekDrag;seekDrag=null;
  if(LIVE.media&&key===LIVE.media.title+'|'+LIVE.media.artist)seekMedia(pointTime(el,ev.clientX));
});
document.addEventListener('lostpointercapture',ev=>{if(seekDrag?.id===ev.pointerId)seekDrag=null;});
/* ---- 实时数据：媒体、歌词、系统、天气 ---- */
const LIVE={media:ENV.media||null,lyr:ENV.lyrics||{lrc:'',src:'',total:0,searching:false},lines:parseLrc(ENV.lyrics?.lrc,ENV.lyrics?.tr),sys:{cpu:0,mem:0,disk:0,down:0,up:0},wx:ENV.weathers||{},paused:!!ENV.paused,fps:{permission:'none'}};
// 天气按城市分开：插件可单独指定城市，留空则跟随设置里的默认城市
const cityOf=w=>((w&&w.city)||S.settings.city||'').trim();
const wxFor=w=>LIVE.wx[cityOf(w)]||null;
const CITIES=['北京','上海','广州','深圳','杭州','南京','苏州','成都','重庆','武汉','西安','长沙','天津','郑州','青岛','厦门','福州','合肥','济南','沈阳','大连','哈尔滨','长春','石家庄','太原','南昌','昆明','贵阳','南宁','海口','三亚','兰州','西宁','银川','呼和浩特','乌鲁木齐','拉萨','宁波','无锡','佛山','东莞','珠海','香港','澳门','台北','东京','首尔','新加坡','伦敦','纽约'];
function fpsDisplay(key){
  const list=ENV.displays||[],id=!key||key==='follow'?ENV.deskDisp:key;
  return list.find(d=>d.id===id)||list.find(d=>d.primary)||{hz:ENV.hz||60};
}
function mediaPos(){const m=LIVE.media;if(!m)return 0;if(seekDrag&&seekDrag.key===m.title+'|'+m.artist)return seekDrag.sec;let p=m.pos||0;if(m.playing)p+=(Date.now()-m.at)/1000;return m.dur>0?Math.min(p,m.dur):p}
function curLyricIndex(){const t=mediaPos()+(S.ly.offset||0);let i=-1;for(let k=0;k<LIVE.lines.length;k++)if(LIVE.lines[k].t<=t)i=k;return i}
X.onMedia(m=>{LIVE.media=m;if(!m?.thumbUrl)clearCoverColor();window.onLive&&onLive('media')});
X.onLyrics(l=>{LIVE.lyr=l;LIVE.lines=parseLrc(l.lrc,l.tr);window.onLive&&onLive('lyrics')});
X.onSys(s=>{LIVE.sys=s;window.onLive&&onLive('sys')});
X.onWeatherDrop?.(keys=>{for(const key of keys)delete LIVE.wx[key]});
X.onWeather(w=>{if(w)LIVE.wx[w.q]=w;else LIVE.wx=Object.create(null);window.onLive&&onLive('weather')});
X.onFps(f=>{LIVE.fps=f;window.onLive?.('fps')});
X.onPause(p=>{LIVE.paused=p;window.onLive&&onLive('pause')});
X.onEnv(e=>{ENV=e;window.onLive&&onLive('env')});

// WMO 天气代码 → 图标与文字
function wx(code){
  if(code==null)return {e:'—',t:'暂无现象'};
  if(code===100)return {e:'🌪',t:'沙尘'};if(code===101)return {e:'🌫',t:'霾'};if(code===68)return {e:'🌨',t:'雨夹雪'};
  const T=[[0,'☀','晴'],[1,'🌤','晴间多云'],[2,'⛅','多云'],[3,'☁','阴'],[45,'🌫','雾'],[48,'🌫','雾凇'],[51,'🌦','小毛毛雨'],[53,'🌦','毛毛雨'],[55,'🌧','大毛毛雨'],
    [61,'🌧','小雨'],[63,'🌧','中雨'],[65,'🌧','大雨'],[66,'🌧','冻雨'],[67,'🌧','冻雨'],[71,'🌨','小雪'],[73,'🌨','中雪'],[75,'❄','大雪'],[77,'🌨','雪粒'],
    [80,'🌦','阵雨'],[81,'🌧','强阵雨'],[82,'⛈','暴雨'],[85,'🌨','阵雪'],[86,'❄','强阵雪'],[95,'⛈','雷阵雨'],[96,'⛈','雷阵雨伴冰雹'],[99,'⛈','强雷阵雨']];
  let r=T[0];for(const x of T)if(x[0]<=code)r=x;return{e:r[1],t:r[2]}}
const WEEK=d=>'周'+WK[new Date(d+'T00:00').getDay()];

/* 相框绑定路径：{p 路径, n 名称, icon 图标}；未绑定为 null */
async function linkOf(p){p=String(p||'').trim().replace(/^"(.*)"$/,'$1');if(!p)return null;
  const n=p.replace(/[\\/]+$/,'').split(/[\\/]/).pop().replace(/\.(lnk|url|exe)$/i,'')||p;
  return {p,n,...await itemIcon(p)}}
async function itemIcon(p){
  try{return await X.iconFor(p,true)}catch(_){}
  return {icon:''};
}

/* 任务栏「待办提醒」可选图标（Segoe Fluent Icons） */
const NOTIFY_ICONS=[['\uEA8F','铃铛'],['\uE73A','勾选框'],['\uE9D5','清单'],['\uE787','日历'],['\uE734','星标'],['\uE7C1','旗帜'],['\uE823','时钟'],['\uE8BD','消息']];
const NOTIFY_IC=w=>w.ic||NOTIFY_ICONS[0][0];

// Only visible, playing lines own a paint timer. All three lyric surfaces share it.
const singing=new Map();let singTimer=0;
function paintWords(el,row,t){
  const words=row.words?.length?row.words:[row];
  for(let i=0;i<words.length;i++){
    const word=words[i],node=el.children[i];if(!node)continue;
    const value=Math.max(0,Math.min(100,(t-word.t)*100/Math.max(.01,word.d??row.dur))).toFixed(1)+'%';
    if(node.style.getPropertyValue('--sung')!==value)node.style.setProperty('--sung',value);
  }
}
function singTick(){
  singTimer=0;const now=mediaPos()+(S.ly.offset||0);
  for(const [el,row] of singing){
    if(document.hidden||LIVE.paused||!LIVE.media?.playing||!el.isConnected||!el.getClientRects().length||el._lyric!==row){singing.delete(el);continue;}
    paintWords(el,row,now);
    if(now>=row.t+row.dur)singing.delete(el);
  }
  if(singing.size)singTimer=setTimeout(singTick,40);
}
function karaoke(el,row){
  const highlight=!!row&&!!S.ly.effects?.hl;
  el.classList.toggle('ly-glow',!!row&&!!LIVE.media?.playing&&!!S.ly.effects?.glow);
  if(el._lyric!==row||el._highlight!==highlight){
    el._lyric=row;el._highlight=highlight;singing.delete(el);
    if(row&&highlight){
      el.replaceChildren(...(row.words?.length?row.words:[{w:row.x}]).map(w=>{const b=document.createElement('b');b.className='ly-word';b.textContent=w.w;return b;}));
    }else if(row)el.textContent=row.x;else if(el.querySelector('.ly-word'))el.textContent=el.textContent;
  }
  if(!highlight)return;
  const pos=mediaPos()+(S.ly.offset||0);paintWords(el,row,pos);
  if(LIVE.media?.playing&&!document.hidden&&!LIVE.paused&&pos<row.t+row.dur&&el.getClientRects().length){
    singing.set(el,row);if(!singTimer)singTimer=setTimeout(singTick,40);
  }else singing.delete(el);
}
