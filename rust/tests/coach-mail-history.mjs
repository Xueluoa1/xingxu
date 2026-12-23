import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import path from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

export async function check({cc,island,until,profile}){
  const config=async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
  const click=(page,selector)=>page.evaluate(`document.querySelector(${JSON.stringify(selector)}).click();true`);
  const waitFor=(page,test)=>until(()=>page.evaluate(test),test);
  const history=path.join(profile,'fps');
  const names=(await readdir(history)).sort();
  const saved=await Promise.all(names.map(n=>readFile(path.join(history,n),'utf8')));
  await click(cc,'[data-go=fps]');
  await waitFor(cc,"document.querySelectorAll('[data-record]').length===2");
  await click(cc,'[data-record]');
  await waitFor(cc,"document.querySelector('#fps-chart-title').textContent.includes('测试对局')");
  await click(cc,'[data-delete]');
  await waitFor(cc,"document.querySelectorAll('[data-record]').length===1 && !!document.querySelector('#toast button')");
  assert.equal((await readdir(history)).length,1);
  await click(cc,'#toast button');
  await waitFor(cc,"document.querySelectorAll('[data-record]').length===2");
  await click(cc,'[data-fps=clear]');
  await waitFor(cc,"!document.querySelector('[data-record]') && !!document.querySelector('#toast button')");
  assert.deepEqual(await readdir(history),[]);
  await click(cc,'#toast button');
  await waitFor(cc,"document.querySelectorAll('[data-record]').length===2");
  assert.deepEqual(await Promise.all(names.map(n=>readFile(path.join(history,n),'utf8'))),saved);

  await click(cc,'[data-go=island]');
  await click(cc,'[data-section=alerts]');
  const toggle='[data-sw="island.otpAlerts"]';
  await click(cc,toggle);await click(cc,'#otpSafeCancel');
  assert.equal((await config()).island.otpAlerts,false);
  await click(cc,toggle);await click(cc,'#otpSafeConfirm');
  await waitFor(cc,"!!document.querySelector('[data-island=mailAdd]')");
  await click(cc,'[data-island=mailAdd]');
  await waitFor(cc,"document.querySelector('#mbForm')?.checkValidity()===false");
  await cc.evaluate("const email=document.querySelector('#mbEmail');email.value='fixture@qq.com';email.dispatchEvent(new Event('input',{bubbles:true}));");
  await waitFor(cc,"document.querySelector('#mbServerHint').textContent.includes('imap.qq.com')");
  await click(cc,'#mbCancel');
  await click(cc,'[data-mb-test]');
  // The isolated mailbox has no DPAPI file. Match the shared vault's missing-credential error.
  await waitFor(cc,"document.querySelector('#toast').textContent.includes('请重新绑定凭据')");
  await click(cc,'[data-mb-toggle]');
  await until(async()=>(await config()).island.mailboxes[0].enabled,'启用测试邮箱未保存');
  await click(cc,'[data-mb-toggle]');
  await until(async()=>!(await config()).island.mailboxes[0].enabled,'暂停测试邮箱未保存');
  await click(cc,'[data-mb-del]');await click(cc,'[data-mb-del]');
  await until(async()=>(await config()).island.mailboxes.length===0,'移除测试邮箱未保存');
  await click(cc,toggle);
  await until(async()=>!(await config()).island.otpAlerts,'邮箱开关未持久化');

  const coord=()=>island.evaluate("(()=>{const r=root.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()");
  async function drag(dx,dy,mid){
    const start=await coord(),screen=await island.evaluate('[screenX,screenY]');
    const event=(type,x,y,buttons)=>island.send('Input.dispatchMouseEvent',{type,x,y,modifiers:1,button:'left',buttons,clickCount:1});
    await event('mousePressed',start.x,start.y,1);
    await waitFor(island,'dragging');
    try{
      await event('mouseMoved',start.x+dx,start.y+dy,1);await delay(180);
      if(mid)await mid();
    }finally{
      const at=await island.evaluate('[screenX,screenY]');
      await event('mouseReleased',start.x+dx+screen[0]-at[0],start.y+dy+screen[1]-at[1],0);
    }
    await waitFor(island,'!dragging');
  }
  const base=await island.evaluate('live.screen.x');
  await drag(105,0,async()=>{assert.equal((await config()).island.offset,0);assert.ok(await island.evaluate('live.offset>2 && live.screen.x>'+base));});
  await until(async()=>(await config()).island.offset>2,'顶部拖动没有保存');
  await cc.evaluate("xx.islandConfig('edge','left');xx.islandConfig('offset',0)");
  await waitFor(island,"S.island.edge==='left'&&live.offset===0");await delay(250);
  await drag(0,86);
  await until(async()=>(await config()).island.offset>2,'侧边拖动没有保存');
  const userOffset=(await config()).island.offset;
  const coach=step=>waitFor(island,`live.coach===${step}`);
  await click(cc,'[data-section=place]');
  await click(cc,'[data-island=coach]');await coach(1);
  await click(cc,'[data-island=skipCoach]');await coach(0);
  assert.equal((await config()).island.tutorialDone,false);
  await click(cc,'[data-island=coach]');await coach(1);
  await click(island,'#capInner');await coach(2);
  await click(island,'[data-tab=focus]');await coach(3);
  await drag(0,0);await coach(3);
  await drag(0,72);await coach(4);
  assert.equal((await config()).island.offset,userOffset);
  await click(island,'#fold');await coach(0);
  await until(async()=>(await config()).island.tutorialDone,'引导完成标记未保存');
  assert.equal(await island.evaluate('live.offset'),userOffset);
  return {historyRowsRestored:names.length,identicalHistoryFiles:true,mailSwitchAndForm:true,topAndSideDrag:true,
    coachSkipRetry:true,fourCoachSteps:true,practicePositionRestored:true};
}
