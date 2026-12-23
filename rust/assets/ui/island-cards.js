const cardOrder=['music','hardware','weather','focus','shelf','clipboard'];
const cardLabels={music:'正在播放',hardware:'硬件实况',weather:'当地天气',focus:'专注',shelf:'叠卡坞',clipboard:'剪贴板'};
const historyCPU=[];
let deckPage='',shelfReturn='music',externalOrigin=null,deltaWheel=0,lastWheel=0,dotsTimeout;
function isDeck(){return S.island.style!=='workbench';}
function semanticPage(mode){return mode?.startsWith('quota')||['fps','system','battery','devices'].includes(mode)?'hardware':mode;}
function panelPage(page){return page==='hardware'?'devices':page;}
function showDeckPage(page){setOpen(true,panelPage(page));}
function deckRatio(page,p){
  page.style.setProperty('--ratio',Math.min(1,Math.max(0,Number(p)||0)));
}
function updateFan(){
  const list=S.island.shelf,fan=$('.shelf-fan'),latest=list.slice(-4).reverse();
  const keep=new Map(Array.from(fan.children,el=>[el.dataset.path,el]));
  latest.forEach((item,i)=>{
    let el=keep.get(item.p);
    if(!el){
      el=document.createElement('div');el.className='fan-file';el.tabIndex=0;el.dataset.path=item.p;
      el.innerHTML='<span></span><small></small><button aria-label="移除文件">×</button>';
    }
    const src=item.icon48||item.icon||'';
    if(el._icon!==src){el.firstChild.innerHTML=art(src,IC.file);el._icon=src;}
    if(el.children[1].textContent!==item.n)el.children[1].textContent=item.n;
    el.title=item.p;el.style.setProperty('--fan-i',i-(latest.length-1)/2);
    el.style.zIndex=latest.length-i;el.querySelector('button').dataset.remove=list.length-1-i;
    if(fan.children[i]!==el)fan.insertBefore(el,fan.children[i]||null);
    keep.delete(item.p);
  });
  for(const el of keep.values())el.remove();
  fan.dataset.empty=String(!latest.length);
  put('#dragStack',list.length?'⇧ 整叠拖出 ('+list.length+')':'拖入文件暂存');$('#dragStack').disabled=!list.length;
  $('#keepShelf').setAttribute('aria-pressed',S.island.shelfAutoRemove);
  $('#deckEmptyShelf').disabled=!list.length;put('#latestShelf',latest[0]?.n||'');$('#latestShelf').title=latest[0]?.n||'';
  put('#keepShelf',S.island.shelfAutoRemove?'☑ 投递后移出':'☐ 投递后保留');
}
function numberOrDash(n){return Number.isFinite(n)?Math.round(n):'—';}
function paintDeck(){
  const page=semanticPage(tab),node=$('#deck [data-page="'+page+'"]');if(!node)return;
  const style=S.island.style,s=S.island;
  put('#deckLabel',style==='terminal'?'~/xingxu/'+page:cardLabels[page]);
  const link=$('#dockLink');link.hidden=page!=='shelf'&&page!=='clipboard'&&!s.shelf.length;link.disabled=false;put('#dockLink',page==='clipboard'?'清空':page==='shelf'?'↩ 返回':'▱ '+s.shelf.length+' · 叠卡坞');
  if(deckPage!==page){
    for(const el of $('#deck').querySelectorAll('article'))el.hidden=el!==node;
    deckPage=page;
    const dots=$('#deckDots');movePill(dots.querySelector('b'),dots.querySelectorAll('i')[cardOrder.indexOf(page)]);
  }
  const pet=$('#petArt');pet.hidden=style!=='pixel'||page==='shelf'||page==='clipboard';
  if(!pet.hidden)html('#petArt',stickerArt(s.sticker==='none'?'cat':s.sticker,s.customStickers));
  if(page==='clipboard'){paintClipboard();return;}
  if(page==='shelf'){updateFan();return;}
  if(page==='music'){
    const m=LIVE.media,t=mediaPos(),ratio=m?.dur?t/m.dur:0,row=LIVE.lines[curLyricIndex()];
    put('#deckSong',m?.title||'暂无播放');put('#deckArtist',m?.artist||'');
    if(!row)put('#deckLyric','');karaoke($('#deckLyric'),row);put('#deckTrans',S.ly.trans&&row?.tr||'');
    const img=$('#recordCover'),src=m?.thumbUrl||'';
    html('#deckVolume',ico((live.audio||volumeRead)?.muted?'\uE74F':'\uE767'));
    if((img.getAttribute('src')||'')!==src){if(src)img.src=src;else img.removeAttribute('src');}img.hidden=!src;
    node.classList.toggle('playing',!!m?.playing);put('#deckPlay',m?.playing?'Ⅱ':'▶');animatePlay($('#deckPlay'),!!m?.playing);
    for(const btn of node.querySelectorAll('[data-media]'))btn.disabled=!m;
    put('#deckTime',fmt(t)+' / '+fmt(m?.dur||0));$('#deckSeek').value=ratio;deckRatio(node,ratio);
  }else if(page==='hardware'){
    const sys=LIVE.sys,d=lowDevices()[0],f=fpsInfo();
    put('#hwRead',d?d.pct+'% · '+d.name:'CPU '+numberOrDash(sys.cpu)+'%');
    put('#hwFps',f.n+' '+f.unit+'   /   1% Low '+numberOrDash(LIVE.fps.round?.low)+'   /   '+(Number.isFinite(f.g?.ms)?f.g.ms.toFixed(1):'—')+' ms');
    put('#hwRate','↓ '+fmtRate(sys.down)+'/s   ↑ '+fmtRate(sys.up)+'/s');
    const recent=(f.g?.recent||[]).slice(-18).filter(Number.isFinite);
    const fpsMax=Math.max(1,fpsDisplay(s.display).hz||60,...recent,f.n||0);
    put('#gaugeCpu',d?d.name.slice(0,6)+' '+d.pct+'%':'CPU '+numberOrDash(sys.cpu)+'%');
    $('#gaugeCpu').title=d?.name||'CPU';
    put('#gaugeMem',f.g?f.n+' FPS':'内存 '+numberOrDash(sys.mem)+'%');
    const levels=[d?.pct??sys.cpu,f.g?100*f.n/fpsMax:sys.mem];
    node.querySelectorAll('.dial circle:last-child').forEach((el,i)=>el.style.strokeDasharray=Math.max(0,Math.min(100,levels[i]||0))+' 100');
    const samples=recent.length?recent:historyCPU;
    const points=samples.length===1?[samples[0],samples[0]]:samples;
    const ceiling=recent.length?Math.max(1,...recent):100;
    node.querySelector('.spark').setAttribute('aria-label',recent.length?'最近游戏帧率':'最近 CPU 使用率');
    node.querySelector('polyline').setAttribute('points',points.map((v,i)=>i*100/(points.length-1)+','+(39-v/ceiling*38)).join(' '));
    deckRatio(node,(d?.pct??sys.cpu)/100);
  }else if(page==='weather'){
    const w=wxFor(),ok=w&&!w.err,sun=ok&&solarDay(w);
    put('#deckWx',ok?w.temp+'°  '+(w.text||wx(w.code).t):'暂无天气');
    put('#deckSun',[cityOf(),sun?.label].filter(Boolean).join(' · '));
    put('#sunHours',sun?'日出 '+sun.sunrise+'   /   日落 '+sun.sunset:'暂无日照数据');
    node.classList.toggle('no-sun',!sun);deckRatio(node,sun?.progress);
    const days=(w?.days||[]).filter(d=>Number.isFinite(d.max)).slice(0,7);
    const bars=$('.forecast-bars'),key=JSON.stringify(days.map(d=>[d.d,d.max]));
    if(bars.dataset.key!==key){bars.dataset.key=key;const min=Math.min(...days.map(d=>d.max)),max=Math.max(...days.map(d=>d.max));
      bars.replaceChildren(...days.map(d=>{const b=document.createElement('i');b.title=d.d+' · '+d.max+'°';b.style.height=(25+65*(d.max-min)/Math.max(1,max-min))+'%';return b;}));}
  }else{
    const timer=s.timer,left=timer?.end?Math.max(0,Math.ceil((timer.end-Date.now())/1000)):timer?.left??minutes*60;
    $('#deckResetTimer').hidden=!timer;put('#deckClock',fmt(left));put('#deckTimer',(style==='terminal'?'$ timer ':'')+(timer?.end?'暂停':timer?'继续':'开始'));
    if(style==='terminal'){
      const rows=S.todos.map((t,i)=>'<button data-todo="'+i+'" aria-pressed="'+!!t.d+'">'+(t.d?'[x] ':'[ ] ')+esc(t.t)+'</button>').join('');
      html('#cliTodos',rows||'<small>暂无待办</small>');
    }
    const i=S.todos.findIndex(t=>!t.d),todo=S.todos[i];put('#firstTodo',todo?'[ ] '+todo.t:'暂无待办');
    $('#firstTodo').disabled=!todo;$('#firstTodo').dataset.todo=i;deckRatio(node,timer?1-left/(timer.minutes*60):0);
  }
}
function showPageDots(){
  const dots=$('#deckDots');dots.classList.add('visible');clearTimeout(dotsTimeout);
  movePill(dots.querySelector('b'),dots.querySelectorAll('i')[cardOrder.indexOf(semanticPage(tab))]);
  dotsTimeout=setTimeout(()=>dots.classList.remove('visible'),900);
}
