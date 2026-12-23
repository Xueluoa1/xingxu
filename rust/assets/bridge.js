(() => {
  if (window !== window.top) return;
  const {role, state, env, live, smoke} = __BOOT__;
  if (location.origin !== (role==='cc'?'https://xingxu.localhost':'http://xingxu.localhost')) return;
  const pending = new Map(), listeners = new Map(), paths = new WeakMap();
  let next = 0, current = state, environment = env, island = live;
  const clone = structuredClone;
  const maxBytes=48*1024*1024;
const tooLarge=raw=>raw.length>maxBytes || (raw.length>maxBytes/3 && new TextEncoder().encode(raw).length>maxBytes);
function call(cmd, ...args) {
  const id = ++next;
  return new Promise(resolve => {
    const fail=msg=>{
      pending.delete(id);
      if(cmd==='setState') {
        emit('relay:feedback',msg);
        try { send('syncState'); } catch {}
      }
      resolve(false);
    };
    let raw;
    try {
      raw=JSON.stringify({cmd,args,id});
      // Keep both sides of the three-way merge, omitting identical top-level fields.
      if(cmd==='setState' && raw.length>1024*1024) {
        const [after,follow,before]=args, a=Object.create(null), b=Object.create(null);
        for(const key of new Set([...Object.keys(before),...Object.keys(after)])){
          if(JSON.stringify(before[key])===JSON.stringify(after[key]))continue;
          a[key]=after[key];b[key]=before[key];
        }
        raw=JSON.stringify({cmd,args:[a,follow,b],id});
      }
      if(tooLarge(raw)) return fail('保存内容超过通信上限，请减少内容后重试');
    } catch { return fail('无法序列化请求，已保留原配置'); }
    // Dialogs, provider login and file pickers have their own longer lifetimes.
    const timer=cmd==='setState'?setTimeout(()=>fail('保存未收到确认，正在重新同步配置'),30000):null;
    pending.set(id,data=>{if(timer)clearTimeout(timer);resolve(data)});
    try {window.ipc.postMessage(raw)}
    catch {if(timer)clearTimeout(timer);fail('请求发送失败，请重试')}
  });
}
const send = (cmd, ...args) => window.ipc.postMessage(JSON.stringify({cmd,args}));
  const on = (name, cb) => {
    if (!listeners.has(name)) listeners.set(name, new Set());
    listeners.get(name).add(cb);
    return () => listeners.get(name)?.delete(cb);
  };
  function emit(name, data) {
    if (name === 'state') current = clone(data);
    if (name === 'env') environment = clone(data);
  if (name === 'weather:drop') for(const city of data) if(environment.weathers)delete environment.weathers[city];
    if (name === 'media') environment.media = data;
    if (name === 'island:live') island = clone(data);
    for (const cb of listeners.get(name) || []) cb(data);
  }
  const xx = {role,debug:false,getState:()=>clone(current),env:()=>clone(environment),
    islandGet:()=>clone(island),pathOf:f=>paths.get(f)||'',on:(ch,cb)=>on('relay:'+ch,cb),
    setState:(s,follow=false)=>{
    const before=current, revision=clone(s);
    current=revision;
    return call('setState',revision,follow,before).then(ok=>{
      if(!ok && current===revision)emit('state',before);
      return ok;
    });
  }};
  for (const [name, event] of Object.entries({onState:'state',onEnv:'env',onIsland:'island:live',
    onClips:'island:clips',onIslandStatus:'island:status',onMedia:'media',onLyrics:'lyrics',
    onSys:'sys',onFps:'fps',onWeather:'weather',onWeatherDrop:'weather:drop',onPause:'pause'})) xx[name]=cb=>on(event,cb);
  for (const cmd of ['toggleLyrics','islandConfig','island','islandDrag','pickFolderContent','fpsAction','lyricBind',
    'lyricNext','open','reveal','remove','undo','weatherRefresh','iconFor','saveImage','exportCfg',
    'importCfg','resetCfg']) xx[cmd]=(...args)=>call(cmd,...args);
  for (const cmd of ['islandRelease','islandOffset','shelfReceipt','setWidgetGeometry',
    'ccPage','send','hit','media','focusTodos','seek','win','openUrl','quit','tbHeal'])
    xx[cmd]=(...args)=>send(cmd,...args);
  xx.coverSeed = url => url && url === environment.media?.thumbUrl ? call('coverSeed',url) : Promise.resolve(null);
  xx.extension=(kind,action,data=null)=>call('extension',kind,action,data);
  window.xx=Object.freeze(xx);
  let previous, transfer;
  function files(items) {
    const data=new DataTransfer();
    for (const p of items) {
      const file=new File([],p.split(/[\\/]/).pop());
      data.items.add(file);
      paths.set(file,p);
      paths.set(data.files[data.files.length-1],p);
    }
    return data;
  }
  function drag(type, items, position) {
    const [x,y]=position.map(p=>p/devicePixelRatio);
    if(type==='dragenter'||type==='drop')transfer=files(items);
    const target=document.elementFromPoint(x,y)||document.body;
    const dispatch=(el,t,related)=>el?.dispatchEvent(new DragEvent(t,{bubbles:true,cancelable:true,
      clientX:x,clientY:y,relatedTarget:related||null,dataTransfer:transfer||new DataTransfer()}));
    if(type==='dragleave'){dispatch(previous,type,null);previous=transfer=null;return;}
    if(type==='dragover'&&previous!==target){dispatch(previous,'dragleave',target);dispatch(target,'dragenter',previous);}
    dispatch(target,type,null);previous=target;
    if(type==='drop')previous=transfer=null;
  }
  const providers=(()=>{
    const module={exports:{}};

    __SOLAR__
    __WEATHER__
    return module.exports;
  })();
  async function weather(source,city,request) {
    let result;
    try {result=await providers.fetchCity(source,city,async url=>{
      const data=await call('weatherJson',url);
      if(!data)throw Error('天气服务暂不可用');
      return data;
    });}catch{result={err:'天气获取失败，稍后重试'};}
    if(result?.notFound)result={err:'未找到城市「'+city+'」'};
    send('weatherResult',source,city,request,{city,...result,q:city,at:Date.now()});
  }
  const hostMessages={emit,drag,weather,async sampleCover(url){
    let color=null;
    try {if(url===environment.media?.thumbUrl) color=await CoverColor.sample(url);}
    finally {send('coverSampled',url,color);}
  },reply(id,data){pending.get(id)?.(data);pending.delete(id);}};
  window.chrome.webview.addEventListener('message',({data:[method,args]})=>{
    if(Object.hasOwn(hostMessages,method))hostMessages[method](...args);
  });
  document.addEventListener('pointerdown',e=>{
    if(role==='cc'&&e.button===0&&e.target.closest('.cc-title')&&!e.target.closest('button,.wbtn'))send('move');
  },true);
  document.addEventListener('click',async e=>{
    if(e.target.id!=='linkFile')return;
    e.preventDefault();
    const picked=await call('pickLink');
    if(!picked?.length)return;
    const data=files(picked);
    e.target.files=data.files;e.target.dispatchEvent(new Event('change',{bubbles:true}));
  },true);
  if(smoke)window.addEventListener('error',e=>send('pageError',String(e.message||'页面错误')));
  document.addEventListener('DOMContentLoaded',async()=>{
    const checks={};
    if(smoke)try {
      checks.presets=Object.keys(PRESETS).length;
      if(checks.presets!==13)throw Error('预设数量异常');
      if(role==='cc'){
        checks.pages=[];
        for(const [key] of NAV){go(key);if(!document.querySelector('#page')?.textContent.trim())throw Error(key+' 页面为空');checks.pages.push(key);}
        go('home');
      }
      if(role==='island'){
        checks.fileShelf=Array.isArray(xx.getState().island.shelf);
        checks.privateView=!Object.hasOwn(xx.getState().island,'mailboxes');
        if(!checks.fileShelf || !checks.privateView)throw Error('中转站或岛窗口配置隔离异常');
        const original=S.island, originalOpen=opened, el=document.getElementById('island');
        checks.layouts=0;
        try {
          S.island={...original, fullscreen:'show',timer:null};
          for(const form of ['capsule','strip','notch','split']){
            for(const style of ['workbench','glow','pixel','terminal','vinyl']){
              for(const preset of Object.keys(PRESETS)){
                Object.assign(S.island,{form,style,preset});
                for(const expanded of [false,true]){
                  opened=expanded;
                  render();
                  const rotating=S.island.autoCycle&&availableModes().length>1;
                  const expected=expanded?'expanded':form==='strip'&&!rotating?'breath':'collapsed';
                  const box=el.getBoundingClientRect();
                  if(el.dataset.state!==expected || el.dataset.form!==form || el.dataset.style!==style ||
                     el.dataset.preset!==preset || !(box.width>0 && box.height>0))throw Error([form,style,preset,expected].join(' / '));
                  checks.layouts++;
                }
              }
            }
          }
        } finally {S.island=original; opened=originalOpen; render();}
      }
    }catch(e){send('pageError',String(e.message));}
    send('ready',{title:document.title,role,rendered:document.body.childElementCount,
      widgets:document.querySelectorAll('.wg').length,preset:current.preset,checks});
  },{once:true});
})();
