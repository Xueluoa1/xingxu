import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {runBoth,until,uncoverMeters} from './widget-parity-runner.mjs';

const run=promisify(execFile);
const widget=type=>'.wg[data-t='+type+']';
async function edit(desk,type){
  await desk.click(widget(type),{button:'right'});
  await desk.click('#ctx [data-c=edit]');
}
async function clickInPanel(page,selector){
  await until(()=>page.evaluate(`(async()=>{
    const e=document.querySelector(${JSON.stringify(selector)});
    if(!e)return false;
    e.scrollIntoView({block:'center',behavior:'instant'});
    const before=e.getBoundingClientRect();
    await new Promise(resolve=>setTimeout(resolve,220));
    const after=e.getBoundingClientRect();
    return e.isConnected&&before.y===after.y&&before.x===after.x;
  })()`),selector);
  await page.click(selector);
}
async function key(page,key,code,windowsVirtualKeyCode,modifiers=0){
  for(const type of ['rawKeyDown','keyUp'])await page.send('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode,modifiers});
}
async function clock(desk,cc,read){
  await edit(desk,'clock');
  const format=value=>'[data-seg="clock.h24"] [data-v="'+value+'"]';
  const seconds='[data-ck="clock.sec"]';
  const display=()=>desk.evaluate("document.querySelector('[data-k=time]').textContent");
  await clickInPanel(cc,format(false));
  await until(async()=>/(AM|PM)$/.test(await display()),'12 小时格式没有显示');
  if(await cc.evaluate('document.querySelector('+JSON.stringify(seconds)+').classList.contains("on")'))await clickInPanel(cc,seconds);
  await until(async()=>/^\d\d:\d\d (AM|PM)$/.test(await display()),'关闭秒未反映到桌面').catch(async e=>{
    const now=await display(),config=(await read()).clock;
    const center=await cc.evaluate("S.clock"),desktop=await desk.evaluate("S.clock");
    throw Error(e.message+' '+JSON.stringify({now,config,center,desktop}));
  });
  await clickInPanel(cc,format(true));
  await clickInPanel(cc,seconds);
  const first=await until(async()=>{const s=await display();return /^\d\d:\d\d:\d\d$/.test(s)&&s},'24 小时格式未显示秒');
  await until(async()=>first!==await display(),'秒数没有走动');
  await until(async()=>{const c=await read();return c.clock.h24&&c.clock.sec},'时钟设置未保存');
  return {twelveHour:true,twentyFourHour:true,secondsToggleAndTick:true,saved:true};
}
async function calendar(desk){
  const current=await desk.evaluate('({year:new Date().getFullYear(),month:new Date().getMonth(),day:new Date().getDate()})');
  async function month(offset){
    const d=new Date(current.year,current.month+offset,1),expected=d.getFullYear()+'年'+(d.getMonth()+1)+'月';
    const state=await desk.evaluate(`(()=>{const e=document.querySelector('.wg[data-t=calendar]');return {title:e.querySelector('.ttl').textContent,today:e.querySelector('.cal .t')?.textContent||'',days:e.querySelectorAll('.cal span:not(.h):not(.o)').length}})()`);
    assert.ok(state.title.includes(expected),expected);
    assert.equal(state.days,new Date(d.getFullYear(),d.getMonth()+1,0).getDate());
    assert.equal(state.today,offset?'':String(current.day));
  }
  await month(0);
  await desk.click(widget('calendar')+' [data-a=calPrev]');await month(-1);
  await desk.click(widget('calendar')+' [data-a=calNow]');await month(0);
  for(let i=1;i<=12-current.month;i++){await desk.click(widget('calendar')+' [data-a=calNext]');await month(i);}
  await desk.click(widget('calendar')+' [data-a=calNow]');await month(0);
  return {previous:true,next:true,yearRollover:true,todayAndDayCount:true};
}
const observer=fileURLToPath(new URL('./widget-system-windows.ps1',import.meta.url));
async function windows(target,handle){
  const args=['-NoProfile','-File',observer,'-Target',target];
  if(handle)args.push('-CloseVerifiedHandle',String(handle));
  return JSON.parse((await run('pwsh.exe',args,{windowsHide:true,timeout:10000})).stdout);
}
async function entries(desk,read){
  const live=process.argv.includes('--shell-windows'),opened=[];
  await desk.evaluate('window.qaActions=[];window.qaHold="";window.qaFile=fileAction; fileAction=async(p,reveal)=>{const verified=p!==window.qaHold;const ok=verified?await window.qaFile(p,reveal):true;window.qaActions.push({p,ok,verified});return ok};true');
  const ordered=[['bin','shell:RecycleBinFolder'],['pc','shell:MyComputerFolder'],['settings','ms-settings:'],['dl','shell:Downloads'],['cpanel','control']];
  for(const [i,[target,uri]] of ordered.entries()){
    const before=live?await windows(target):{all:[],matched:[]};
    // The user's existing Settings window may be on a different page.
    const observe=live&&!(target==='settings'&&before.all.length);
    await desk.evaluate('window.qaHold='+JSON.stringify(observe?'':uri));
    await desk.click(widget('sysentry')+' [data-a=tile][data-i="'+i+'"]');
    const action=await until(()=>desk.evaluate('window.qaActions['+i+']'),'系统入口无响应 '+target);
    assert.equal(action.p,uri);assert.equal(action.ok,true,target+' 命令失败');
    if(observe){
      const handles=await until(async()=>{const v=await windows(target);return v.matched.length&&v.matched},'未看到系统目标 '+target,12000);
      // Close only a newly created window that still points at the same destination.
      for(const handle of handles.filter(h=>!before.all.includes(h)))await windows(target,handle);
    }
    opened.push({target,verified:observe?'Windows':'destination'});
    console.log(JSON.stringify({systemTarget:target,verified:opened.at(-1).verified}));
  }
  for(const dir of ['v','h']){
    await desk.click(widget('sysentry')+' [data-a=tile][data-i="0"]',{button:'right'});await desk.click('#ctx [data-c=dir][data-v='+dir+']');
    await until(async()=>{const entry=(await read()).widgets.find(w=>w.type==='sysentry');return entry.s.dir===dir&&(dir==='v'?entry.h>entry.w:entry.w>entry.h)},'入口排列未保存');
    assert.equal(await desk.evaluate("document.querySelector('.wg[data-t=sysentry] .dock').classList.contains('v')"),dir==='v');
  }
  return {opened,reorientAndSave:true};
}
async function weather(desk,cc,read){
  const field='[data-txt="w.city"]';
  await edit(desk,'weather');
  await desk.evaluate('window.qaWeather=new Map();xx.onWeather(w=>{if(w)window.qaWeather.set(w.q,(window.qaWeather.get(w.q)||0)+1)});true');
  async function city(value,pick=false){
    await clickInPanel(cc,field);await key(cc,'a','KeyA',65,2);
    await cc.send('Input.insertText',{text:value});
    if(pick)await cc.click('.csug b');else await key(cc,'Enter','Enter',13);
  }
  const missing='XingXuWidgetQaNoSuchCity';
  await city(missing);
  await until(async()=>(await read()).widgets.find(w=>w.type==='weather').city===missing,'输入城市没有落盘');
  await clickInPanel(cc,'[data-city-refresh]');
  const count=city=>desk.evaluate('window.qaWeather.get('+JSON.stringify(city)+')||0');
  await until(()=>count(missing),'天气错误未返回',85000);
  await until(()=>desk.evaluate("!!document.querySelector('.wg[data-t=weather] [data-a=retryWeather]')"),'天气错误没有重试入口');
  const prev=await count(missing);
  await desk.click(widget('weather')+' [data-a=retryWeather]');
  await until(async()=>(await count(missing))>prev,'点击天气错误未收到新的结果',85000);
  await city('北',true);
  await until(async()=>(await read()).widgets.find(w=>w.type==='weather').city==='北京','北京未保存');
  await clickInPanel(cc,'[data-city-refresh]');
  await until(()=>count('北京'),'天气刷新未返回',85000);
  const response=await desk.evaluate("(()=>{const w=LIVE.wx['北京'],el=document.querySelector('.wg[data-t=weather]');return {forecast:Number.isFinite(w?.temp),temperature:el.querySelector('[data-k=wxt]').textContent,days:el.querySelector('[data-k=wxdays]').childElementCount,visibleError:!!w?.err&&el.querySelector('[data-k=wxd]').textContent===w.err}})()");
  if(response.forecast){assert.match(response.temperature,/[\d-]+°/);assert.ok(response.days>0);}
  else assert.ok(response.visibleError);
  return {citySaved:true,retryDelivered:true,refreshDelivered:true,forecast:response.forecast,forecastDays:response.days};
}
await runBoth({name:'time-weather-calendar-entry',async check({engine,desk,page,configFile}){
  const cc=await page('cc'),read=async()=>JSON.parse(await readFile(configFile,'utf8'));
  const result={draggedLyrics:await uncoverMeters(desk,configFile)};
  const steps={calendar:()=>calendar(desk),clock:()=>clock(desk,cc,read),systemEntry:()=>entries(desk,read),weather:()=>weather(desk,cc,read)};
  for(const [name,test] of Object.entries(steps)){
    if(process.env.XINGXU_WIDGET_CHECK&&process.env.XINGXU_WIDGET_CHECK!==name)continue;
    result[name]=await test();console.log(JSON.stringify({engine,name,checked:result[name]}));
  }
  return result;
}});
