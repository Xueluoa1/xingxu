// Uses the same isolated 15-widget fixture as the layout checks. No OS-level input.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {runBoth,until} from './widget-parity-runner.mjs';

process.env.XINGXU_PARITY_ENGINE='Rust';
await runBoth({name:'控制中心键盘、焦点和主题',prepare({cfg}){
  cfg.on.tlyric=true;
  cfg.widgets.find(w=>w.type==='folder').title='测试目录';
},async check({page,configFile}){
  const cc=await page('cc');
  const read=async()=>JSON.parse(await readFile(configFile,'utf8'));
  async function key(key,code,windowsVirtualKeyCode){
    for(const type of ['keyDown','keyUp'])await cc.send('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode,...(type==='keyDown'&&key==='Enter'?{text:'\r',unmodifiedText:'\r'}:{})});
  }
  const enter=()=>key('Enter','Enter',13),space=()=>key(' ','Space',32);
  await cc.evaluate("go('home');document.querySelector('[data-go=home]').focus();true");
  await key('ArrowDown','ArrowDown',40);
  assert.equal(await cc.evaluate('document.activeElement.dataset.go'),'widgets');
  await enter();
  assert.ok(await cc.evaluate("page==='widgets'&&document.activeElement.matches('[data-go=widgets][aria-current=page]')"));
  await key('Home','Home',36);await space();
  assert.equal(await cc.evaluate('page'),'home');
  await cc.evaluate('document.querySelector(\'[data-sw="on.dlyric"]\').focus();true');
  await key('Tab','Tab',9);
  assert.ok(await cc.evaluate("document.activeElement.matches('[data-goto=music][data-target-tab=bar]')"));
  await key('Tab','Tab',9);
  assert.equal(await cc.evaluate('document.activeElement.dataset.sw'),'on.tlyric');
  const themes=await cc.evaluate(`(()=>{
    const original=S.preset,checks=[];
    try{
      for(const name of Object.keys(PRESETS)){
        S.preset=name;applyTheme();renderPage();
        const active=document.activeElement,style=getComputedStyle(active);
        const switches=[...document.querySelectorAll('[data-sw]')];
        checks.push({name,focus:active.dataset.sw==='on.tlyric',ring:style.outlineStyle==='solid'&&parseFloat(style.outlineWidth)>=2,
          labelled:switches.length>0&&switches.every(el=>el.getAttribute('role')==='switch'&&!!el.getAttribute('aria-label')&&el.getAttribute('aria-checked')===String(el.classList.contains('on')))});
      }
    }finally{S.preset=original;applyTheme();renderPage()}
    return checks;
  })()`);
  assert.equal(themes.length,13);
  assert.deepEqual(themes.filter(x=>!x.focus||!x.ring||!x.labelled),[]);
  for(const [activate,checked] of [[space,false],[enter,true]]){
    await activate();
    await until(async()=>(await read()).on.tlyric===checked,'键盘切换未保存 '+checked);
    assert.equal(await cc.evaluate("document.activeElement.getAttribute('aria-checked')"),String(checked));
  }
  await cc.evaluate("go('widgets:'+S.widgets.find(w=>w.type==='clock').id,'content');document.querySelector('[data-ck]').focus();true");
  const old=(await read()).clock.sec;
  await space();
  await until(async()=>(await read()).clock.sec===!old,'未按空格切换秒数');
  assert.ok(await cc.evaluate("document.activeElement.matches('[data-ck][role=checkbox]')"));
  await enter();
  await until(async()=>(await read()).clock.sec===old,'未按回车还原秒数');
  const composing=await cc.evaluate(`(()=>{
    go('widgets:'+S.widgets.find(w=>w.type==='folder').id,'content');
    const el=document.querySelector('[data-txt="w.title"]');el.focus();el.select();
    el.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true}));
    return document.activeElement===el;
  })()`);
  assert.ok(composing,'输入法组字期间焦点丢失');
  await cc.send('Input.insertText',{text:'中文键盘验证'});
  await enter();
  await until(async()=>(await read()).widgets.find(w=>w.type==='folder').title==='中文键盘验证','文件夹中文名称未保存');
  assert.ok(await cc.evaluate("go('settings','backup');!!document.querySelector('button[data-b=backup]')?.offsetWidth"));
  return {themes:themes.length,tab:true,space:true,enter:true,focusRestored:true,composition:true,backupButton:true};
}});
