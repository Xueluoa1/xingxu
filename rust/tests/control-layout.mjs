import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import path from 'node:path';

export async function check({cc,profile,until,delay}){
  const run=q=>cc.evaluate(`(()=>{${q}})()`);
  const click=async selector=>run(`const el=document.querySelector(${JSON.stringify(selector)});if(!el||!el.getClientRects().length)throw Error('missing or hidden '+${JSON.stringify(selector)});el.click();return true`);
  const file=async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
  const snap=async name=>{
    if(!process.env.XINGXU_CC_SHOTS)return;
    await delay(240);
    const {data}=await cc.send('Page.captureScreenshot',{format:'png'});
    await writeFile(path.join(process.env.XINGXU_CC_SHOTS,name+'.png'),Buffer.from(data,'base64'));
  };
  await until(()=>cc.evaluate("!!document.querySelector('.cc-desktop')"),'控制中心首屏为空');
  assert.equal(await run("return ccTheme()"),'mono');
  await snap('home');
  const initial=await file();
  await click('[data-theme=dark]');
  await until(async()=>(await file()).settings.ccTheme==='dark','主题未独立保存');
  const dark=await file();
  assert.equal(dark.preset,initial.preset);
  for(const k of ['widgets','island','tb','tbw','on'])assert.deepEqual(dark[k],initial[k]);
  await snap('dark');
  await click('[data-go=widgets]');
  assert.equal(await run(`return document.querySelectorAll('[data-pre=w]').length`),13);
  await click('[data-pre=w][data-v=aurora]');
  await until(async()=>(await file()).widgets[0].s.preset==='aurora','独立插件样式未保存');
  await click('[data-theme=mono]');
  assert.equal(await run(`return curW().s.preset`),'aurora');
  await snap('widgets');
  await click('[data-library]');
  assert.equal(await run(`return document.querySelectorAll('[data-add]').length`),18);
  await click('[data-add=todo]');
  await until(async()=>(await file()).widgets.length===initial.widgets.length+1,'插件添加失败');
  assert.ok(await run("return !!document.querySelector('.cc-sample')&&curW().type==='todo'"));
  await click('[data-go=components]');
  await snap('services');
  assert.equal(await run("return document.querySelectorAll('[data-ext-card]').length"),5);
  await click('[data-ext-alert=privacy]');
  await until(()=>cc.evaluate("!!document.querySelector('#extConsent[open]')"),'缺少联动授权');
  await click('#extConsent [data-ext-cancel]');
  assert.equal((await file()).extensions.privacy.enabled,false);
  await click('[data-find]');
  await run(`const e=$('.cc-lookup input');e.value='鼠标';e.dispatchEvent(new Event('input'));e.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter'}));return true`);
  assert.ok(await run(`return page==='island'&&section==='tools'&&!!$('[data-island=refresh]').offsetWidth`));
  await snap('tools');
  await click('[data-section=look]');await snap('island');
  await click('[data-expand]');assert.ok(await run("return !!$('.cc-pill.expanded')"));
  await click('[data-go=taskbar]');
  await click('[data-goto=tbw]');assert.ok(await run(`return page==='tbw'&&!!$('[data-go=taskbar][aria-current=page]')`));
  const layout=await run(`
    const sizes=[];
    for(const theme of ['dark','mono']){
      S.settings.ccTheme=theme;applyTheme();
      for(const id of ['home','widgets','components','island','taskbar','tbw','music','fps','settings']){
        go(id);
        for(const tab of ['',...Array.from(P.querySelectorAll('.cc-tabs [data-section]'),a=>a.dataset.section)]){
          if(tab)go(id,tab);
          sizes.push([theme,id,tab,P.clientHeight,P.scrollHeight,P.scrollWidth-P.clientWidth]);
        }
      }
    }
    go('home');return sizes`);
  assert.deepEqual(layout.filter(s=>s[5]>1),[]);
  assert.equal(await run('return document.querySelectorAll("[data-theme]").length'),2);
  return {layouts:layout.length,themes:2,styles:13,plugins:18,services:5,overview:layout.filter(s=>s[1]==='home')};
}
