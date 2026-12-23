// This file is loaded only by cc.html. Previews consume the state already supplied
// to the control center, without starting a second data source or animation loop.
const CCPreview=(()=>{
 const vis=k=>S.on.widgets&&S.widgets.find(w=>w.type===k&&w.vis);
 const goButton=(label,dest,cls='')=>`<button class="${cls}" data-goto="${esc(dest)}">${label}</button>`;
 let expanded=false;
 function time(){
   const d=new Date(),h=d.getHours();
   return `${pad(S.clock.h24?h:(h%12||12))}:${pad(d.getMinutes())}${S.clock.h24?'':h<12?' AM':' PM'}`;
 }
 function date(){const d=new Date();return `${d.getMonth()+1} 月 ${d.getDate()} 日　星期${'日一二三四五六'[d.getDay()]}`}
 function weather(city){
   const q=city||S.settings.city,w=LIVE.wx[q];
   return esc(w?.temp!=null?`${w.city||q}　${Math.round(w.temp)}°　${w.text||wx(w.code).t}`:q||'天气');
 }
 function tick(){
   const clock=$('[data-mini-clock]');
   if(clock){
     const t=time();
     if(t!==clock.textContent){
       clock.textContent=t;
       const day=$('[data-mini-date]');if(day)day.textContent=date();
     }
   }
 }
 function pill(edit){
   if(!edit&&!S.on.island)return '';
   const s=S.island,form=s.form,open=edit&&expanded;
   const pos=s.edge==='top'?`left:${clamp(50+s.offset,13,87)}%;top:${form==='notch'?0:s.gap}px;transform:translateX(-50%)`:
      `${s.edge}:${s.gap}px;top:${clamp(50+s.offset,30,70)}%;transform:translateY(-50%)`;
   const mode=s.contents?.[0]||'music',p=s.preset||S.preset;
   const label=mode==='music'?'<i class="i">&#xE8D6;</i>　▏▍▆▎▌':esc(capsuleNames[mode]||'灵动岛');
   const sticker=s.sticker&&s.sticker!=='none'?stickerArt(s.sticker,s.customStickers):'';
   return `<button class="cc-pill ${open?'expanded':form}" ${edit?'data-expand':'data-goto="island"'} aria-label="${edit?'预览展开与收起':'设置灵动岛'}" style="${pos};--size:${s.scale/100};--thickness:${s.thickness||4}px;--pill-bg:${esc(s.bg||'#0a0a10')};--pill-op:${s.op}%;--pill-color:${esc(s.ac||PRESET_AC[p])};--corner:${s.r??PRESET_R[p]}px">
      ${sticker?`<span class="cc-mini-sticker" style="width:${s.stickerScale*.2}px">${sticker}</span>`:''}
      ${open?`<b>${esc(capsuleNames[mode]||'灵动岛')}</b><span>${mode==='music'?esc(LIVE.media?.title||'未在播放'):mode==='weather'?weather():esc(({workbench:'工作台',terminal:'极客终端',pixel:'像素萌宠',glow:'曜石光带',vinyl:'纯粹黑胶'})[s.style])}</span>`:label}</button>`;
 }
 function dock(){
    const t=S.tb,c=t.c1||'#282a3f',bg=!S.on.tb?'#222430':t.fill==='solid'?c:`color-mix(in srgb,${c} ${t.op??60}%,transparent)`;
    const zone=key=>S.on.tbw?S.tbw.filter(w=>w.zone===key&&(w.type!=='lyric'||S.on.tlyric)).map(w=>`<span><i class="i">${TWTYPES[w.type].ic}</i> ${w.type==='time'?time():w.type==='weather'?weather(w.city):w.type==='notify'?S.todos.filter(t=>!t.d).length+' 项':TWTYPES[w.type].n}</span>`).join(''):'';
    return `<button class="cc-dock" style="background:${esc(bg)};color:${S.on.tb&&LIGHT_PRESETS.includes(t.style)&&t.fill!=='clear'?'#17191e':'white'}" data-goto="tbw" aria-label="任务栏挂件">
      <span>${zone('left')}</span><span class="cc-apps"><i class="cc-win"></i><i class="i">&#xE721;</i><i class="i">&#xE8B7;</i><img src="../logo.png" alt=""></span>
      <span>${zone('right')}<i class="i">&#xE701;</i><i class="i">&#xE767;</i></span></button>`;
 }
 function home(){
   const clock=vis('clock'),city=vis('weather');
   return `<div class="cc-scene cc-desktop">${pill(false)}
    ${clock?goButton(`<strong data-mini-clock>${time()}</strong><span data-mini-date>${date()}</span>`,'widgets:'+clock.id,'cc-clock'):''}
    ${city?goButton(`<i class="i">&#xE706;</i> <span data-mini-weather>${weather(city.city)}</span>`,'widgets:'+city.id,'cc-weather'):''}
    ${nowPlayingCard(LIVE.media)}${dock()}</div>`;
 }
 function widget(w){
    const p=effPreset(w),s=w.s,t=WTYPES[w.type];
    const text=({clock:`<strong>${time()}</strong><span>${date()}</span>`,weather:`<span data-mini-weather>${weather(w.city)}</span>`,
      todo:`${S.todos.filter(t=>!t.d).length} 项待办`,calendar:date(),folder:esc(w.title||'文件夹')})[w.type]||
      `<i class="i" style="color:var(--ac)">${t.ic}</i><span>${t.n}</span>`;
    return `<div class="cc-scene cc-widget"><div class="cc-sample p-${p}" style="--op:${s.op/100};--ac:${esc(s.ac||PRESET_AC[p])};font-family:${esc(s.font)};font-size:${s.fs*.13}px;border-radius:${s.r??PRESET_R[p]}px">
      ${s.img?`<img class="cc-mini-img" src="${esc(s.img)}" alt="" style="object-fit:${s.fit==='stretch'?'fill':'cover'};opacity:${w.type==='photo'?1:1-(s.imgDim??25)/100}">`:''}
      ${w.type==='photo'&&s.img?'':text}</div></div>`;
 }
 function paintWidget(){
   const el=$('.cc-sample'),w=curW();
   if(!el||!w)return;
   const s=w.s;
   if(s.bg)el.style.background=`color-mix(in srgb, ${s.bg} ${s.op}%, transparent)`;
 }
 function refresh(k,v){
   const el=$('.cc-sample'),pill=$('.cc-pill'),dock=$('.cc-dock');
   if(el){
     if(k==='w.op')el.style.setProperty('--op',v/100);
     if(k==='w.ac')el.style.setProperty('--ac',v);
     if(k==='w.fs')el.style.fontSize=v*.13+'px';
     if(k==='w.r')el.style.borderRadius=v+'px';
     if(k==='w.font')el.style.fontFamily=v;
     if(k==='w.imgDim'&&el.querySelector('img'))el.querySelector('img').style.opacity=1-v/100;
     if(k==='w.bg'||k==='w.op'&&curW().s.bg)el.style.background=`color-mix(in srgb, ${k==='w.bg'?v:curW().s.bg} ${k==='w.op'?v:curW().s.op}%, transparent)`;
   }
   if(pill&&k.startsWith('island.')){
     const key=k.slice(7),prop={ac:'--pill-color',bg:'--pill-bg',op:'--pill-op',r:'--corner',scale:'--size',thickness:'--thickness'}[key];
     if(prop)pill.style.setProperty(prop,key==='scale'?v/100:key==='op'?v+'%':['r','thickness'].includes(key)?v+'px':v);
     if(key==='offset')pill.style[S.island.edge==='top'?'left':'top']=clamp(50+v,13,87)+'%';
     if(key==='gap')pill.style[S.island.edge]=v+'px';
   }
   if(dock&&S.on.tb&&(k==='tb.op'||k==='tb.c1'))dock.style.background=`color-mix(in srgb,${k==='tb.c1'?v:S.tb.c1} ${k==='tb.op'?v:S.tb.op??100}%,transparent)`;
 }
 function updateWeather(){
   const el=$('[data-mini-weather]');
   if(el)el.innerHTML=weather(page==='widgets'?curW()?.city:vis('weather')?.city);
 }
 function island(){return `<div class="cc-scene cc-banner">${pill(true)}<span class="cc-demo-label">点击预览${expanded?'收起':'展开'}</span></div>`}
 function bar(){return `<div class="cc-scene cc-banner">${dock()}</div>`}
 function expand(){expanded=!expanded;$('.cc-pill').outerHTML=pill(true);$('.cc-demo-label').textContent='点击预览'+(expanded?'收起':'展开');$('.cc-pill').focus({preventScroll:true})}
 return {island,bar,widget,paintWidget,refresh,home,tick,updateWeather,expand};
})();
