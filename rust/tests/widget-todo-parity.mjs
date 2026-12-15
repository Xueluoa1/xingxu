import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {runBoth,until} from './widget-parity-runner.mjs';

await runBoth({name:'待办',async check({engine,app,desk,configFile}){
  const widget='.wg[data-t=todo] ',row=widget+'[data-a=todoText]',edit=row+' input';
  const items=async()=>JSON.parse(await readFile(configFile,'utf8')).todos;
  const expect=async(label,fn)=>until(async()=>fn(await items()),label);
  const key=async(key,vk)=>{
    const p={key,code:key,windowsVirtualKeyCode:vk,nativeVirtualKeyCode:vk};
    await desk.send('Input.dispatchKeyEvent',{...p,type:'rawKeyDown'});
    await desk.send('Input.dispatchKeyEvent',{...p,type:'keyUp'});
  };
  const type=async text=>desk.send('Input.insertText',{text});
  const native=engine==='Rust'&&process.argv.includes('--native');
  if(native){
    const script=fileURLToPath(new URL('./todo-input.ps1',import.meta.url));
    const point=await desk.evaluate("(()=>{const r=document.querySelector('.wg[data-t=todo] [data-k=tin]').getBoundingClientRect();return [r.x+14,r.y+r.height/2].map(x=>String(Math.round(x*devicePixelRatio)))})()");
    await promisify(execFile)('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File',script,'-AppId',String(app.pid),'-Role','desk','-X',point[0],'-Y',point[1],'-Text','中文待办验收'],{windowsHide:true,timeout:20000});
  }else{
    await desk.click(widget+'[data-k=tin]');await type('中文待办验收');await key('Enter',13);
  }
  await expect('新增未保存',rows=>rows.length===1&&rows[0].t==='中文待办验收');
  await desk.click(row,{count:2});await type('取消的草稿');await key('Escape',27);
  assert.equal(await desk.evaluate('document.querySelector('+JSON.stringify(row)+').textContent'),'中文待办验收');
  await desk.click(row,{count:2});
  assert.ok(await desk.evaluate('document.activeElement.matches('+JSON.stringify(edit)+')'));
  await type('编辑后的待办');await key('Enter',13);
  await expect('修改未保存',rows=>rows[0]?.t==='编辑后的待办');
  await desk.click(widget+'[data-a=ck]');await expect('勾选未保存',rows=>rows[0]?.d);
  await desk.click(widget+'[data-a=clearDone]');await expect('清理未保存',rows=>rows.length===0);
  await desk.click('#toast button');await expect('撤销清理未恢复勾选',rows=>rows[0]?.d&&rows[0]?.t==='编辑后的待办');
  await desk.click(widget+'[data-a=ck]');await expect('取消完成未保存',rows=>rows[0]?.d===false);
  const clipped=await desk.evaluate("document.querySelector('.wg[data-t=todo] [data-a=del]').getBoundingClientRect().right>innerWidth");
  if(clipped){
    assert.equal(engine,'Electron','Rust 的删除按钮超出可用屏幕');
    // 旧版回退至小屏时先将待办拖回屏内，继续验收删除与撤销。
    const {x,y}=await desk.evaluate("(()=>{const r=document.querySelector('.wg[data-t=todo]').getBoundingClientRect();return {x:r.left+42,y:r.top+17}})()");
    await desk.send('Input.dispatchMouseEvent',{type:'mousePressed',x,y,button:'left',buttons:1,clickCount:1});
    for(const offset of [30,130,400,650])await desk.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:x-offset,y,button:'left',buttons:1});
    await desk.send('Input.dispatchMouseEvent',{type:'mouseReleased',x:x-650,y,button:'left',buttons:0,clickCount:1});
  }
  await desk.click(widget+'[data-a=del]');await expect('删除未保存',rows=>rows.length===0);
  await desk.click('#toast button');await expect('撤销删除未恢复文字',rows=>rows[0]?.t==='编辑后的待办'&&!rows[0].d);
  return {nativeAdd:native,add:true,edit:true,escape:true,complete:true,uncheck:true,clearCompleted:true,delete:true,undoBoth:true,requiredReposition:clipped};
}});
