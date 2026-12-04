// Run with the project's Electron executable. All clipboard content and drag outcomes are fixtures.
const assert=require('node:assert/strict'),fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {pathToFileURL}=require('node:url');
const {app,BrowserWindow,ipcMain,clipboard}=require('electron');
const {defIsland}=require('../app/island-state');
const root=path.resolve(__dirname,'..'),profile=fs.mkdtempSync(path.join(os.tmpdir(),'xx-clips-ui-'));
app.setPath('userData',profile);
const state={island:{...defIsland(),form:'notch',preset:'liquid',trigger:'click'},preset:'classic',settings:{city:''},ly:{effects:{}},todos:[]};
const icon=path.join(root,'app/logo.png'),url=pathToFileURL(icon).href;
const live={wall:url,screen:{x:0,y:0,width:1920,height:1080},peripherals:{devices:[{name:'测试鼠标',type:'mouse',pct:73}]}};
const entries={revision:1,images:[{id:'pic',p:icon,url,width:32,height:32}],texts:Array.from({length:15},(_,i)=>({id:'t'+i,text:'line '+i,preview:'line '+i}))};
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const actions=[],drags=[];let accept=true,dragged=false;
ipcMain.on('state:get',e=>e.returnValue=state);
ipcMain.on('env:get',e=>e.returnValue={hz:144});
ipcMain.on('island:get',e=>e.returnValue=live);
ipcMain.on('hit',()=>{});
ipcMain.handle('edit:remove',(_e,kind)=>{actions.push(kind);return 'undo-fixture';});
ipcMain.handle('island:drag',(_e,gesture)=>{drags.push(gesture.paths);return {ok:true,started:dragged,hover:true};});
ipcMain.handle('island:action',(e,cmd,arg)=>{
  actions.push(cmd);
  if(cmd==='clips-list')return entries;
  if(cmd==='clips-copy')return {ok:accept,message:'复制失败'};
  if(cmd==='clips-clear'){entries.images=[];entries.texts=[];entries.revision++;e.sender.send('island:clips',entries);}
  if(cmd==='clips-remove'){entries.texts=entries.texts.filter(i=>i.id!==arg);entries.revision++;e.sender.send('island:clips',entries);}
  return true;
});

// Runs in the real renderer with reduced motion so each sample is the settled appearance.
async function checkAppearance(){
  const s=S.island,original={...s},surface=$('#surface'),ear=$('.ear-a');
  const forms=['notch','capsule','split','strip'],styles=['workbench','glow','pixel','terminal','vinyl'];
  const inks={classic:'#1f1f2e',neu:'#3b4150',glass:'#fff',glass2:'#16181b',amber:'#fbf6f0',dark:'#f2f2f7',gold:'#f4efe6',aurora:'#e6f4ff',jade:'#e8f3ee',sand:'#2d241e',minimal:'#16181b',mono:'#111',liquid:'#edfaff'};
  const check=(ok,what)=>{if(!ok)throw Error([s.form,s.style,s.preset,s.op,root.dataset.state,what].join(' / '));};
  const nextFrame=()=>new Promise(resolve=>requestAnimationFrame(resolve));
  const color=(hex,alpha=1)=>{const [r,g,b]=CoverColor.rgb(hex);return alpha===1?'rgb('+[r,g,b].join(', ')+')':'rgba('+[r,g,b,alpha].join(', ')+')';};
  const pigment=(hex,alpha)=>{
    const [r,g,b,a=1]=getComputedStyle(ear).fill.match(/[\d.]+/g).map(Number);
    return [r,g,b].every((n,i)=>n===CoverColor.rgb(hex)[i])&&Math.abs(a-alpha)<=1/255;
  };
  try{
    for(const preset of Object.keys(inks)){
      s.preset=preset;layout();
      const frosted=['amber','glass','glass2'].includes(preset);
      if(frosted)for(let i=0;i<60&&!wallSize;i++)await nextFrame();
      const material=new Map();
      for(const form of forms)for(const style of styles)for(const expand of [false,true]){
        Object.assign(s,{form,style});setOpen(expand,'music');
        let opaque;
        for(const op of [100,30]){
          s.op=op;layout();
          const rc=getComputedStyle(root),face=getComputedStyle(surface,'::after'),layer=getComputedStyle(surface);
          const breath=!expand&&form==='strip',sample=[face.backgroundColor,face.backgroundImage,layer.opacity].join('/');
          check(rc.getPropertyValue('--ink').trim()===inks[preset],'preset ink');
          const factor=({glass:.30,glass2:.73,amber:.81,liquid:.72})[preset]??1;
          check(pigment(PRESET_BASE[preset],factor*op/100),'ear pigment '+getComputedStyle(ear).fill);
          check((getComputedStyle($('#frost')).backgroundImage!=='none')===frosted,'wallpaper frost');
          check(!!surface.querySelector('.liquid-surface')===(preset==='liquid'),'liquid canvas');
          if(expand)check(parseFloat(rc.getPropertyValue('--radius'))===PRESET_R[preset],'preset panel radius');
          if(breath)check(face.backgroundColor===color(PRESET_AC[preset])&&+layer.opacity===op/100,'breathing strip');
          else if(preset==='liquid')check(layer.backgroundImage!=='none'&&+layer.opacity===op/100,'liquid fallback and opacity');
          else if(op===30&&!frosted)check(sample.includes(', 0.3)'),'surface alpha');
          if(!breath){
            if(material.has(op))check(sample===material.get(op),'same preset surface across forms and styles');
            else material.set(op,sample);
          }
          if(op===100)opaque=sample;else check(sample!==opaque,'opacity change');
        }
      }
    }
    s.op=20;s.preset='mono';s.ac='#b53f73';s.font='KaiTi';s.r=31;
    for(const bg of ['#f9f7ed','#1b1721']){
      s.bg=bg;
      for(const style of styles){
        s.style=style;s.form='notch';setOpen(true,'music');
        const light=bg==='#f9f7ed',ink=CoverColor.ink(bg),rc=getComputedStyle(root);
        check(rc.color===color(ink)&&rc.getPropertyValue('--sub').includes('0.76'),'custom text');
        check(getComputedStyle(surface,'::after').backgroundColor===color(bg)&&+getComputedStyle(surface).opacity===.2,'custom surface');
        check(getComputedStyle(ear).fill===color(bg,.2),'custom ears');
        check(parseFloat(rc.getPropertyValue('--radius'))===31,'explicit panel radius');
        check(!surface.querySelector('canvas')&&getComputedStyle($('#frost')).backgroundImage==='none','custom material');
        check(getComputedStyle($('#deckSong')).fontFamily.includes('KaiTi'),'custom font');
        if(style==='terminal')check(getComputedStyle($('#deck')).color===color(light?'#0d6840':'#96ffbd'),'terminal contrast');
        check(getComputedStyle($('.dial circle+circle')).stroke===color(s.ac),'accent dial');
        s.form='strip';setOpen(false);check(getComputedStyle(surface,'::after').backgroundColor===color(bg)&&+getComputedStyle(surface).opacity===.2,'custom strip');
      }
    }
    Object.assign(s,{bg:null,form:'notch',preset:'liquid',style:'terminal'});setOpen(true,'music');
    check(!root.style.getPropertyValue('--ink')&&!root.style.getPropertyValue('--sub')&&!root.style.getPropertyValue('--feedback-text'),'clear text overrides');
    const lens=surface.querySelector('canvas'),gl=lens.getContext('webgl2');
    if(gl){
      const expectedWidth=Math.round(root.getBoundingClientRect().width*devicePixelRatio);
      for(let frame=0;lens.width!==expectedWidth&&frame<60;frame++)await nextFrame();
      const program=gl.getParameter(gl.CURRENT_PROGRAM);
      check(program&&gl.getProgramParameter(program,gl.LINK_STATUS)&&lens.width===expectedWidth,'draw wallpaper with linked WebGL shader');
    }
    for(const edge of ['top','left','right']){
      s.edge=edge;layout();const face=getComputedStyle(surface,'::after'),r=root.getBoundingClientRect();
      check(face.getPropertyValue('border-'+edge+'-width')==='0px','docked border '+edge);
      check(parseFloat(face.borderBottomWidth)>0&&!getComputedStyle(root).boxShadow.includes('inset'),'exposed border and shadow');
      const a=ear.getBoundingClientRect(),b=$('.ear-b').getBoundingClientRect();
      check(edge==='top'?a.right===r.left&&b.left===r.right:a.bottom===r.top&&b.top===r.bottom,'zero-overlap ears '+edge);
      if(gl){
        const program=gl.getParameter(gl.CURRENT_PROGRAM),dock=gl.getUniform(program,gl.getUniformLocation(program,'dock'));
        check(dock[0]===(edge==='left'?-1:edge==='right'?1:0)&&dock[1]===(edge==='top'?-1:0),'refraction edge '+edge);
      }
    }
    return gl?'WebGL2 wallpaper draw and dock uniforms verified':'WebGL2 unavailable; CSS material fallback verified';
  }finally{Object.assign(s,original);setOpen(false);render();}
}

(async()=>{
  await app.whenReady();
  const b=new BrowserWindow({width:560,height:400,show:false,frame:false,transparent:true,webPreferences:{preload:path.join(root,'app/preload.js'),offscreen:true,backgroundThrottling:false}});
  const native=require('../app/native').clipboardEvents;
  assert(native.listen(b));native.unlisten(b);
  for(const name of ['readImage','readText','writeImage','writeText','readBuffer'])assert.equal(typeof clipboard[name],'function',name);
  const wc=b.webContents,js=script=>wc.executeJavaScript(script);
  wc.setFrameRate(60);wc.on('paint',()=>{});
  await b.loadFile(path.join(root,'app/ui/island.html'),{query:{role:'island'}});
  wc.debugger.attach('1.3');
  await js("window.addEventListener('error',e=>(window.testErrors??=[]).push(e.message))");
  const mouse=(type,pt,opt={})=>wc.debugger.sendCommand('Input.dispatchMouseEvent',{type,x:pt[0],y:pt[1],...opt});
  const point=sel=>js("(()=>{const r=document.querySelector("+JSON.stringify(sel)+").getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()");
  async function click(sel){const p=await point(sel);await mouse('mouseMoved',p);for(const type of ['mousePressed','mouseReleased'])await mouse(type,p,{button:'left',clickCount:1});await wait(120);}
  async function select(style,page){state.island.style=style;wc.send('state',state);await wait(130);await js("setOpen(true,"+JSON.stringify(page)+")");await wait(500);}
  state.island.sticker='custom_test';state.island.customStickers=[{id:'custom_test',name:'贴纸',src:url}];wc.send('state',state);await wait(420);
  assert.deepEqual(await js("(()=>{const css=getComputedStyle(document.querySelector('#badge img'));return [css.borderRadius,css.objectFit,css.width]})()"),['0px','contain','23px']);
  await wc.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  console.log(await js('('+checkAppearance.toString()+')()'));
  await wc.debugger.sendCommand('Emulation.setEmulatedMedia',{features:[]});
  for(const edge of ['top','left','right']){
    state.island.edge=edge;wc.send('state',state);await wait(500);
    const geometry=await js(`(()=>{
      const parent=root.getBoundingClientRect(),button=capCycle.getBoundingClientRect(),side=root.classList.contains('side');
      const start=side?button.top-parent.top:button.left-parent.left;
      const hitAt=f=>!!document.elementFromPoint(parent.left+parent.width*(side ? .5 : f),parent.top+parent.height*(side ? f : .5))?.closest('#capCycle');
      return {edge:root.dataset.edge,start,length:side?parent.height:parent.width,span:side?button.height:button.width,
        cross:side?button.width-parent.width:button.height-parent.height,before:hitAt(.79),after:hitAt(.81)};
    })()`);
    assert.equal(geometry.edge,edge);assert(geometry.length>0);
    assert(Math.abs(geometry.start-.8*geometry.length)<=1,edge+' start '+JSON.stringify(geometry));
    assert(Math.abs(geometry.span-.2*geometry.length)<=1,edge+' span');assert(Math.abs(geometry.cross)<=2,edge+' cross axis');
    assert.equal(geometry.before,false,edge+' expansion area');assert.equal(geometry.after,true,edge+' cycle area');
  }
  state.island.edge='top';await select('workbench','clipboard');
  assert.equal(await js("document.querySelectorAll('.clip-row').length"),15);
  const listing=()=>js("document.querySelectorAll('.clip-row').length");
  await js("window.oldClip=document.querySelector('.clip-image');render();render()");assert(await js("oldClip===document.querySelector('.clip-image')"));
  await click('.clip-row .clip-copy');assert.equal(await js("document.querySelector('#feedback').textContent"),'复制成功 ✓');
  accept=false;await click('.clip-row .clip-copy');assert.equal(await js("document.querySelector('#feedback').textContent"),'复制失败');accept=true;
  await click('.clip-image .clip-copy');assert.deepEqual(drags.at(-1),[icon]);assert.equal(actions.at(-1),'clips-copy');
  const count=actions.filter(cmd=>cmd==='clips-copy').length;dragged=true;await click('.clip-image .clip-copy');assert.equal(actions.filter(cmd=>cmd==='clips-copy').length,count);
  await js("document.querySelector('.clip-row .clip-remove').click()");await wait(90);assert.equal(await listing(),14);
  await select('terminal','clipboard');assert.equal(await js("document.querySelector('#deckLabel').textContent"),'~/xingxu/clipboard');
  await js("LIVE.fps.game={fps:90,recent:[90],ms:11};LIVE.sys.cpu=28;LIVE.sys.mem=44");await select('vinyl','devices');
  assert.match(await js("document.querySelector('#gaugeCpu').textContent"),/73%/);assert.equal(await js("document.querySelector('#gaugeMem').textContent"),'90 FPS');
  await select('terminal','devices');const curve=await js("document.querySelector('.spark polyline').getAttribute('points')");assert.match(curve,/^0,([\d.]+) 100,\1$/);
  await select('glow','music');assert.deepEqual(await js("(()=>{const c=getComputedStyle(document.querySelector('.record'));return [c.width,c.borderRadius,c.animationName]})()"),['42px','10px','none']);
  const center=await point('#deckSong');await mouse('mouseMoved',center);await mouse('mouseMoved',[center[0]+24,center[1]+4]);await wait(45);
  assert.match(await js("document.querySelector('#content').style.transform"),/perspective/);await wait(1200);
  assert.equal(await js("document.querySelector('#content').style.transform"),'');
  await select('vinyl','music');assert.equal(await js("getComputedStyle(document.querySelector('.record')).width"),'66px');
  state.island.shelf=[{n:'示例.txt',p:'C:\\Fixture\\example.txt'}];state.island.timer={minutes:5,left:120};await select('glow','shelf');
  assert.equal(await js("document.querySelector('#latestShelf').textContent"),'示例.txt');await click('#deckEmptyShelf');assert(actions.includes('shelf'));
  await select('glow','focus');assert(!await js("document.querySelector('#deckResetTimer').hidden"));await click('#deckResetTimer');assert(actions.includes('timer'));
  await select('glow','clipboard');await click('#dockLink');assert.equal(await listing(),0);assert(await js("document.querySelector('#dockLink').disabled"));
  await js("root.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}))");await wait(360);assert.equal(await js("deckPage"),'music');
  await js("root.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',bubbles:true}))");await wait(360);assert.equal(await js("deckPage"),'clipboard');
  assert.equal(await js("document.querySelectorAll('#deckDots i').length"),6);
  assert.deepEqual(await js("window.testErrors||[]"),[]);
  console.log('PASS: 4 forms × 5 styles × 13 presets at 100%/30%, collapsed and expanded; custom appearances at 20%, all three notch edges, hit zones and clipboard interactions.');
  app.exit(0);
})().catch(error=>{console.error(error);app.exit(1)});
