import assert from 'node:assert/strict';
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import path from 'node:path';

export async function check({desk,until,root,profile,delay,liveQuota}){
  const out=path.join(root,'target','v16-multi');
  await mkdir(out,{recursive:true});
  await until(()=>desk.evaluate('!!document.querySelector("[data-q-refresh]")&&!!ExtDesk.snapshot().ai_quota?.cards'),'AI 额度未启动');
  if(liveQuota){
    await until(()=>desk.evaluate("ExtDesk.snapshot().ai_quota.cards.some(r=>r.codex||r.error)"),'未完成 Codex 额度查询');
    const check=await desk.evaluate(`(()=>{
      const rows=ExtDesk.snapshot().ai_quota.cards.filter(r=>r.codex);
      const bars=[...document.querySelectorAll('[data-ext-card="ai_quota"] [role=progressbar]')];
      return {windows:rows.length,matches:rows.every((r,i)=>Math.abs(+bars[i]?.getAttribute('aria-valuenow')-(100-r.used))<=.051),
        resets:rows.filter(r=>r.reset).length};
    })()`);
    assert.ok(check.windows>0&&check.matches);
    return check;
  }
  const meter=await readFile(path.join(root,'src/widgets/ai_quota/meter.js'),'utf8');
  // Synthetic clicks are permitted only inside this fixture.
  const readings=await desk.evaluate(`(()=>{
    const read=${meter.replace('!event.isTrusted||','')};
    const box=document.createElement('div');
    box.innerHTML='<span>82% used</span><input value="private">';
    document.body.appendChild(box);
    const spec={mode:'used',url:location.href};
    read(spec);
    const el=box.firstChild;
    el.dispatchEvent(new MouseEvent('click',{bubbles:true,altKey:true}));
    Object.assign(spec,read(spec));
    const result=[read(spec)?.n];
    el.textContent='0% used';result.push(read(spec)?.n);
    el.textContent='80% remaining';result.push(read(spec));
    el.textContent='private message';result.push(read(spec));
    el.textContent='90% used';result.push(read({...spec,url:'https://example.invalid/login'}));
    el.replaceWith(document.createElement('strong'));box.firstChild.textContent='90% used';
    result.push(read(spec));box.remove();return result;
  })()`);
  assert.deepEqual(readings,[82,0,null,null,null,null]);
  await desk.evaluate(`(()=>{
    const w=document.querySelector('[data-id="qa-quota"]');
    const updated=new Date().setHours(11,24,0,0);
    const rows=[{agent:'Codex',source:'客户端',name:'Codex · 5 小时',label:'5 小时',used:18,updated,reset:updated+86400000},
      {agent:'Codex',source:'客户端',name:'Codex · 每周',label:'每周',used:34.5,updated,reset:updated+4*86400000+3600000},
      {agent:'Claude',source:'官网',name:'Claude',label:'当前会话',used:100,updated},
      {agent:'Claude',source:'官网',name:'Claude',label:'每周',used:0,updated},
      {name:'Antigravity',summary:'额度暂不可用',error:'未发现 Google 官方 agy，请先安装并登录 Antigravity CLI'}];
    window.quotaTest={w,rows,render:(cards)=>{ExtDesk.snapshot().ai_quota={cards};ExtDesk.sync()}};
    document.body.style.background='#d9daef';
    window.quotaTest.render(rows);return true;
  })()`);
  async function snap(file){
    await delay(270);
    const state=await desk.evaluate(`(()=>{
      const {w}=window.quotaTest,el=w.querySelector('.ext-card'),r=w.getBoundingClientRect();
      const ov=el.querySelector('.q-overview');
      return {clip:{x:r.left,y:r.top,width:r.width,height:r.height,scale:1},overflow:[el.scrollWidth-el.clientWidth,el.scrollHeight-el.clientHeight],
        keys:Array.from(el.querySelectorAll('.q-summary'),s=>s.dataset.qKey),scroll:ov?[ov.scrollWidth-ov.clientWidth,ov.scrollHeight-ov.clientHeight]:[],
        failed:Array.from(el.querySelectorAll('.q-logo img')).filter(im=>!im.complete||!im.naturalWidth).map(im=>im.src),
        values:Array.from(w.querySelectorAll('[role=progressbar]'),e=>+e.getAttribute('aria-valuenow')),text:el.innerText};
    })()`);
    const {data}=await desk.send('Page.captureScreenshot',{format:'png',clip:state.clip,captureBeyondViewport:false});
    await writeFile(path.join(out,file+'.png'),Buffer.from(data,'base64'));
    assert.ok([...state.overflow,...state.scroll].every(n=>n<=1),file+' overflow '+JSON.stringify(state));
    assert.deepEqual(state.failed,[],file+' icon');
    return state;
  }
  const a=await snap('preview');
  assert.deepEqual(a.values,[82,65.5]);
  assert.equal(a.text.match(/Codex/g)?.length,1);
  await desk.evaluate(`quotaTest.w.querySelector('.q-nav button:last-child').click(); ExtDesk.sync();true`);
  const b=await snap('zero');
  assert.deepEqual(b.values,[0,100]);assert.ok(b.text.includes('Claude'));
  await desk.evaluate(`quotaTest.w.querySelector('.q-nav button:last-child').click();true`);
  const c=await snap('missing');assert.deepEqual(c.values,[]);assert.ok(c.text.includes('未发现'));
  const mode=n=>desk.evaluate(`quotaTest.w.querySelector('[data-q-mode="${n}"]').click();true`);
  const pick=(slot,key)=>desk.evaluate(`(()=>{const sel=quotaTest.w.querySelector('[data-q-slot="${slot}"]');sel.value=${JSON.stringify(key)};sel.dispatchEvent(new Event('change',{bubbles:true}));return true})()`);
  await mode(2);
  const err=await snap('two-error');
  assert.deepEqual(err.keys,['Codex','Antigravity']);assert.deepEqual(err.values,[82,65.5]);
  await desk.evaluate(`(()=>{
    const {rows,render}=quotaTest,updated=rows[0].updated;
    const agy=['Gemini · 5 小时','Gemini · 每周','Claude · 5 小时','Claude · 每周'].map((label,i)=>({
      name:'Antigravity · '+label,agent:'Antigravity',label,used:[28,47,85,0][i],source:'官方 CLI',reset:updated+86400000,updated}));
    quotaTest.multi=[...rows.slice(0,2),...agy,...rows.slice(2,4)];
    render(quotaTest.multi);return true
  })()`);
  const two=await snap('two');assert.deepEqual(two.values,[82,65.5,72,53,15,100]);
  await mode(3);
  const three=await snap('three');assert.deepEqual(three.keys,['Codex','Antigravity','Claude']);
  assert.deepEqual(three.values,[...two.values,0,100]);
  // Recreate the widget from its saved definition without another quota event.
  await desk.evaluate("remount(findW('qa-quota'));true");
  assert.deepEqual(await desk.evaluate("Array.from(quotaTest.w.querySelectorAll('[data-q-key]'),e=>e.dataset.qKey)"),three.keys);
  await desk.evaluate(`quotaTest.w.style.height='286px';quotaTest.render(quotaTest.multi.map(c=>({...c,label:c.label.replace('Gemini','Gemini 3.1 Pro (High)')})));true`);
  const names=await snap('long-labels');assert.deepEqual(names.keys,three.keys);
  assert.ok(await desk.evaluate("Array.from(quotaTest.w.querySelectorAll('.q-model')).every(s=>s.scrollWidth<=s.clientWidth+1)"));
  await desk.evaluate(`quotaTest.w.style.height='300px';quotaTest.render(quotaTest.multi);true`);
  await pick(0,'Claude');
  const swapped=await snap('swapped');assert.deepEqual(swapped.keys,['Claude','Antigravity','Codex']);
  await until(async()=>{
    const cfg=JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
    const w=cfg.widgets.find(w=>w.id==='qa-quota');
    return w.quotaLayout===3&&w.quotaOrder?.join()===swapped.keys.join();
  },'平台选择未持久化');
  await mode(2);
  await pick(0,'Codex');
  await mode(3);
  await until(()=>desk.evaluate("quotaTest.w.querySelectorAll('[data-q-key]').length===3 && quotaTest.w.querySelector('[data-q-key]').dataset.qKey==='Codex'"),'连续切换后没有恢复三平台排列');
  assert.deepEqual(await desk.evaluate("Array.from(quotaTest.w.querySelectorAll('[data-q-key]'),e=>e.dataset.qKey)"),three.keys);
  await pick(0,'Claude');
  await desk.evaluate(`quotaTest.w.className='wg p-dark';quotaTest.w.style.width='278px';quotaTest.w.style.height='235px';quotaTest.render([...quotaTest.multi.slice(0,4),...quotaTest.multi.slice(-2)]);true`);
  const small=await snap('three-dark');assert.deepEqual(small.keys,swapped.keys);
  assert.equal(small.clip.width,278);assert.equal(small.clip.height,235);
  await desk.evaluate(`quotaTest.render(['WorkBuddy 国内版','CodeBuddy','Kiro'].map(name=>({name,summary:'35 积分',label:'可用积分'})));true`);
  const web=await snap('web');assert.deepEqual(web.values,[]);
  await desk.evaluate(`quotaTest.render(['Cursor','Grok','Devin'].map(name=>({name,used:10})));true`);
  assert.deepEqual((await snap('other')).values,[90,90,90]);
  await desk.evaluate(`quotaTest.render(['OpenAI','Anthropic','DeepSeek','OpenRouter','SiliconFlow','兼容接口'].map((name,i)=>({name,id:String(i),summary:'¥5.00'})));true`);
  const apis=await snap('api');assert.deepEqual(apis.keys,['api:0','api:1','api:2']);
  for(let i=0;i<3;i++){
    await pick(i,'api:'+(3+i));
    await until(async()=>{
      const cfg=JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
      return cfg.widgets.find(w=>w.id==='qa-quota').quotaOrder?.[i]==='api:'+(3+i);
    },'API 平台选择未保存');
  }
  assert.deepEqual((await snap('api-other')).keys,['api:3','api:4','api:5']);
  await mode(1);
  await desk.evaluate(`quotaTest.w.className='wg p-dark';quotaTest.w.style.width='278px';quotaTest.w.style.height='235px';quotaTest.render(quotaTest.rows.slice(0,2));true`);
  const dark=await snap('compact');
  assert.deepEqual(dark.values,[82,65.5]);
  await desk.evaluate(`quotaTest.render([]);true`);
  assert.ok((await snap('empty')).text.includes('添加'));
  return {meter:readings,desktop:a.clip,remaining:a.values,zeroAndFull:b.values,compact:dark.clip,empty:true,unavailable:true,
    overview:[two,three,small,web].map(s=>({keys:s.keys,scroll:s.scroll})),persisted:true};
}
