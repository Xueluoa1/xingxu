import assert from 'node:assert/strict';
import {readFile,writeFile,mkdir} from 'node:fs/promises';

export async function check({cc,delay}){
  const dir=new URL('../target/quota-settings/',import.meta.url);
  await mkdir(dir,{recursive:true});
  const script=await readFile(new URL('../assets/ui/ext-ai_quota.js',import.meta.url),'utf8');
  // Use the shipped dialog shell in an isolated WebView. No live account requests.
  await cc.evaluate(`(()=>{
    go('widgets');
    window.fixtureOps=[];
    window.showQuota=(agy=false,enabled=true)=>{
      document.querySelector('#extSettings')?.close();
      const mock={...ExtUI,definitions:{},snapshot:()=>({ai_quota:{cards:[
        {name:'Codex · 5 小时',label:'5 小时',summary:'剩余 72%',codex:true,reset:'2026-12-21T16:00:00+08:00'},
        {name:'Codex · 每周',label:'每周',summary:'剩余 58%',codex:true,reset:'2026-12-26T18:00:00+08:00'}
      ]}})};
      const ipc={extension:async(k,op)=>{
        fixtureOps.push(op);
        if(op==='localStatus')return {ok:true,installed:true,claude:true,agy,tools:['Antigravity','CodeBuddy 扩展','WorkBuddy'],cards:[{name:'Claude Code 累计',summary:'12 次会话'}]};
        if(op==='agyPlan')return {ok:true,bytes:325098784,previous:0,available:1024**3*21,version:'1.6.1'};
        return {ok:false,error:'fixture'};
      }};
      ((ExtUI,X,ExtDesk)=>{${script}
      })(mock,ipc);
      const pref={agyIslandGroup:agy?"Claude and GPT models":"",enabled,localProbe:enabled,codexAccount:enabled,refreshMinutes:15,pages:[],cards:[]};
      const def=mock.definitions.ai_quota;
      const modal=ExtUI.modal('extSettings','AI 额度设置',def.fields(pref),'保存');
      modal.dataset.kind='ai_quota';
      def.mount(modal,pref);
      ExtUI.wait(modal);
      return true;
    };
    document.querySelector('#cc').className='th-light';
    return showQuota();
  })()`);
  const run=expr=>cc.evaluate(`(()=>{const q=s=>document.querySelector(s);${expr};return true})()`);
  const click=sel=>run(`q(${JSON.stringify(sel)}).click()`);
  const metrics={};
  async function snap(name,sel='#extSettings'){
    await delay(170);
    const m=await cc.evaluate(`(()=>{
      const d=document.querySelector('${sel}'),r=d.getBoundingClientRect(),b=d.querySelector('.aq-body')||d;
      const footer=d.querySelector('.ext-actions').getBoundingClientRect();
      return {clip:{x:r.left,y:r.top,width:r.width,height:r.height,scale:1},overflow:b.scrollWidth-b.clientWidth,scroll:b.scrollHeight-b.clientHeight,
        inside:r.left>=0&&r.top>=0&&r.bottom<=innerHeight+1&&r.right<=innerWidth+1&&footer.bottom<=r.bottom+1};
    })()`);
    const {data}=await cc.send('Page.captureScreenshot',{format:'png',clip:m.clip,captureBeyondViewport:false});
    await writeFile(new URL(name+'.png',dir),Buffer.from(data,'base64'));
    metrics[name]=[m.clip.width,m.clip.height,m.scroll];
    assert.ok(m.inside&&m.overflow<=1,name+' '+JSON.stringify(m));
  }
  await snap('agents');
  assert.deepEqual(await cc.evaluate("Array.from(document.querySelector('[data-pref=agyIslandGroup]').options,o=>o.value)"),['','Gemini Models','Claude and GPT models']);
  assert.equal(await cc.evaluate("Array.from(document.querySelectorAll('.aq-tool .q-logo img')).filter(im=>im.complete&&im.naturalWidth>0).length"),4);
  assert.ok(await cc.evaluate("document.querySelector('[data-tool=workbuddy] [data-install]').textContent==='已安装'&&!document.querySelector('[data-pref=workbuddyAccount]').checked"));
  assert.deepEqual(await cc.evaluate('fixtureOps'),['localStatus']);
  assert.ok(await cc.evaluate("document.querySelector('[data-pref=agyAccount]').disabled"));
  await click('[data-google=agyPrepare]');
  await snap('download','#quotaGoogleConfirm');
  await click('#quotaGoogleConfirm [data-ext-cancel]');
  await click('[data-show-command]');
  assert.ok(await cc.evaluate("!document.querySelector('#aq-command').hidden"));
  await click('[data-show-command]');
  await run("q('#aq-tab-local').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}))");
  assert.ok(await cc.evaluate("!document.querySelector('#aq-site').hidden"));
  await snap('sites');
  await click('#aq-tab-api');
  await snap('no-api');
  await click('[data-new-quota]');
  await run("q('[data-limit]').value='125';q('#aq-rate').value='custom';q('#aq-rate').dispatchEvent(new Event('change'));q('[data-pref=refreshMinutes]').value='10';q('#extSettings [data-ext-confirm]').click()");
  assert.ok(await cc.evaluate("document.querySelector('[data-invalid]').textContent.includes('15')"));
  await run("q('[data-pref=refreshMinutes]').value='27';q('[data-pref=refreshMinutes]').dispatchEvent(new Event('input',{bubbles:true}))");
  await snap('balance');
  await click('#aq-tab-local');
  await click('#aq-tab-api');
  assert.ok(await cc.evaluate("document.querySelector('[data-limit]').value==='125'&&document.querySelector('[data-pref=refreshMinutes]').value==='27'"));
  await run("q('[data-provider]').value='兼容接口';q('[data-provider]').dispatchEvent(new Event('change'));q('#aq-tab-local').click();q('#extSettings [data-ext-confirm]').click()");
  assert.ok(await cc.evaluate("!document.querySelector('#aq-api').hidden&&!!document.querySelector('[data-invalid]').textContent"));
  await click('.aq-close');
  await delay(100);
  await run("q('#cc').className='';showQuota(true)");
  assert.equal(await cc.evaluate("document.querySelector('[data-pref=agyIslandGroup]').value"),'Claude and GPT models');
  await run("q('[data-pref=agyIslandGroup]').scrollIntoView({block:'center'})");
  await snap('dark');
  await cc.send('Emulation.setDeviceMetricsOverride',{width:460,height:480,deviceScaleFactor:1,mobile:false});
  try{
    await snap('narrow');
    await click('#aq-tab-site');await snap('narrow-sites');
    await click('#aq-tab-api');await click('[data-new-quota]');await snap('narrow-api');
  }finally{await cc.send('Emulation.clearDeviceMetricsOverride',{})}
  await click('.aq-close');
  await delay(100);
  await run("q('#cc').className='th-light';showQuota(false,false)");
  await snap('disabled');
  assert.ok(await cc.evaluate("!document.querySelector('[data-google]')&&document.querySelector('[data-pref=agyAccount]').disabled"));
  await click('#extSettings [data-ext-cancel]');
  const ops=await cc.evaluate('fixtureOps');
  assert.equal(ops.filter(x=>x==='agyPlan').length,1);
  assert.ok(ops.every(x=>['localStatus','endPreview','agyPlan'].includes(x)));
  return {metrics,ops};
}
