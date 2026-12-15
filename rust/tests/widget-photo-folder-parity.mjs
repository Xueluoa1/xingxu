import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {access,readFile,writeFile,unlink} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {runBoth,until} from './widget-parity-runner.mjs';

const exec=promisify(execFile);
const withoutPicker=process.argv.includes('--without-picker');
const chooseScript=fileURLToPath(new URL('./choose-file.ps1',import.meta.url));
const imageFile=fileURLToPath(new URL('../assets/logo.png',import.meta.url));
const probeName='WidgetOpenProbe.exe',receiptName='widget-opened.txt';
const probeSource=`using System.IO;
class WidgetOpenProbe {
  static void Main() {
    File.WriteAllText(Path.Combine(System.AppDomain.CurrentDomain.BaseDirectory,"widget-opened.txt"),"ok");
  }
}`;
async function key(view,key,code){
  for(const type of ['keyDown','keyUp'])await view.send('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode:{Escape:27,Enter:13}[key]});
}
async function point(view,selector){
  return view.evaluate(`(()=>{const r=document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();return {x:r.left+r.width/2,y:r.top+r.height/2}})()`);
}
async function cropZoom(top){
  const pt=await point(top,'#crect');
  await top.send('Input.dispatchMouseEvent',{type:'mouseWheel',...pt,deltaX:0,deltaY:-100});
  await until(()=>top.evaluate("Number(document.querySelector('#cz').value)>100"),'裁剪滚轮未缩放');
}
const selector=w=>'.wg[data-id='+JSON.stringify(w.id)+']';
async function menu(desk,w,action){
  await desk.click(selector(w),{button:'right'});
  await desk.click('#ctx '+action);
}
async function choose(view,button,app,file){
  const picker=exec('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File',chooseScript,'-AppId',String(app.pid),'-File',file],{windowsHide:true,timeout:18000});
  await Promise.all([picker,view.click(button)]);
}
async function browserFile(view,trigger,input,file){
  await view.send('Page.enable');
  await view.send('Page.setInterceptFileChooserDialog',{enabled:true});
  try{
    await view.click(trigger);
    const {root}=await view.send('DOM.getDocument');
    const {nodeId}=await view.send('DOM.querySelector',{nodeId:root.nodeId,selector:input});
    await view.send('DOM.setFileInputFiles',{nodeId,files:[file]});
  }finally{await view.send('Page.setInterceptFileChooserDialog',{enabled:false});}
}
async function decode(view,sel){
  return view.evaluate(`(async()=>{const e=document.querySelector(${JSON.stringify(sel)}),img=new Image();img.src=JSON.parse(e.style.backgroundImage.slice(4,-1));await img.decode();return [img.naturalWidth,img.naturalHeight]})()`);
}
async function verifyPhoto(view,w,engine){
  const sel=selector(w)+'>.wimg', [pw,ph]=await decode(view,sel);
  const source=await view.evaluate(`(async()=>{
    const el=document.querySelector(${JSON.stringify(sel)}),img=new Image();
    img.src=findW(${JSON.stringify(w.id)}).s.img;
    await img.decode();
    return {width:img.naturalWidth,height:img.naturalHeight,preview:el.style.backgroundImage.includes('/preview/')};
  })()`);
  assert.deepEqual([source.width,source.height],[w.s.iw,w.s.ih],'原图尺寸变化');
  assert.ok(pw>0&&ph>0&&pw<=source.width&&ph<=source.height,'不可用的图片尺寸');
  assert.ok(Math.abs(pw*source.height-ph*source.width)<=Math.max(source.height,source.width),'显示图宽高比异常');
  if(engine==='Electron'||!source.preview)assert.deepEqual([pw,ph],[w.s.iw,w.s.ih]);
  return {preview:source.preview,reduced:pw<source.width||ph<source.height,pixels:[pw,ph]};
}
await runBoth({
  name:'photos-folders',
  async prepare({profile,cfg}){
    // Keep user shortcuts out of click and removal tests.
    cfg.widgets.find(w=>w.type==='folder').items=[];
    for(const widget of cfg.widgets.filter(w=>w.type==='photo'))widget.link=null;
    if(withoutPicker)return;
    const source=path.join(profile,'WidgetOpenProbe.cs');
    await writeFile(source,probeSource);
    await exec(path.join(process.env.WINDIR,'Microsoft.NET','Framework64','v4.0.30319','csc.exe'),['/nologo','/target:winexe','/out:'+path.join(profile,probeName),source],{windowsHide:true});
  },
  async check({engine,profile,cfg,desk,page,app,configFile}){
    const photos=cfg.widgets.filter(w=>w.vis&&w.type==='photo');
    const folder=cfg.widgets.find(w=>w.vis&&w.type==='folder');
    assert.equal(photos.length,5);assert.ok(folder);
    const file=path.join(profile,probeName),receipt=path.join(profile,receiptName);
    const saved=async(w,predicate,label)=>{
      let last;
      await until(async()=>{
        const state=JSON.parse(await readFile(configFile,'utf8'));
        last=state.widgets.find(it=>it.id===w.id);
        return predicate(last);
      },engine+' '+label).catch(e=>{
        const status={fit:last.s.fit,z:last.s.crop?.z,image:!!last.s.img,link:last.link?path.relative(profile,last.link.p):null,title:last.title,items:last.items?.map(it=>[path.relative(profile,it.p),it.n])};
        throw Error(e.message+' '+JSON.stringify(status));
      });
    };
    const opened=async()=>{await until(()=>access(receipt).then(()=>true,()=>false),'打开操作未启动测试文件');await unlink(receipt);};
    const report=[];
    let top;
    for(const [i,w] of photos.entries()){
      const widget=selector(w);
      const size=await verifyPhoto(desk,w,engine);
      await menu(desk,w,'[data-c=fit][data-v=stretch]');
      await saved(w,x=>x.s.fit==='stretch','相框拉伸未保存 '+(i+1));
      await menu(desk,w,'[data-c=fit][data-v=cover]');
      top=await page('deskTop');
      await until(()=>top.evaluate("!document.querySelector('#crop').classList.contains('hide')"),'裁剪未打开 '+(i+1));
      assert.deepEqual(await top.evaluate("(async()=>{const i=document.querySelector('#cimg');await i.decode();return [i.naturalWidth,i.naturalHeight]})()"),[w.s.iw,w.s.ih],'裁剪应使用原图');
      await cropZoom(top);
      await top.click('#cOk');
      await saved(w,x=>x.s.fit==='cover'&&x.s.crop.z>1,'相框裁剪未保存 '+(i+1));
      report.push({photo:i+1,decoded:true,stretch:true,cropSaved:true,...size});
    }
    const w=photos[0];
    const errors=[];
    async function verify(name,operation){
      try{
        await operation();
        console.log(engine,name,'通过');
      }catch(error){
        console.error(engine,name,error.message);
        errors.push(name+' '+error.message);
      }
    }
    if(!withoutPicker)await verify('相框绑定',async()=>{
    await desk.click(selector(w),{button:'right'});
    if(engine==='Rust')await choose(desk,'#ctx [data-c=lnkPick]',app,file);
    else await browserFile(desk,'#ctx [data-c=lnkPick]','#linkFile',file);
    await saved(w,x=>x.link?.p===file,'相框未绑定测试文件');
    await desk.click(selector(w),{count:2});
    await opened();
    await menu(desk,w,'[data-c=lnkDel]');
    await saved(w,x=>!x.link,'相框解除绑定未保存');
    report[0].boundOpenedUnbound=true;
    });
    await verify('相框更换图片',async()=>{
    await menu(desk,w,'[data-c=imgDel]');
    await saved(w,x=>!x.s.img,'移除原图未保存').catch(async error=>{
      const state=await desk.evaluate(`(()=>{const w=findW(${JSON.stringify(w.id)});return {hasImage:!!w.s.img,uploadVisible:!!document.querySelector(${JSON.stringify(selector(w)+' [data-a=photoUp]')}),menuOpen}})()`);
      throw Error(error.message+' '+JSON.stringify(state));
    });
    await browserFile(desk,selector(w)+' [data-a=photoUp]','#imgFile',imageFile);
    await saved(w,x=>!!x.s.img&&x.s.img!==w.s.img,'新图片未写入');
    top=await page('deskTop');
    await until(()=>top.evaluate("!document.querySelector('#crop').classList.contains('hide')"),'相框重新上传后裁剪页未打开');
    await top.click('#cOk');
    assert.ok((await decode(desk,selector(w)+'>.wimg'))[0]>0);
    report[0].imageRemovedReplaced=true;
    });
    await verify('文件夹',async()=>{
    const size=await verifyPhoto(desk,folder,engine);
    if(engine==='Rust')assert.ok(size.reduced||report.some(p=>p.reduced),'全部图片仍在加载原图');
    await desk.click(selector(folder));
    top=await page('deskTop');
    await until(()=>top.evaluate("document.querySelector('.folder-title')?.getClientRects().length"),'文件夹未展开');
    await until(()=>top.evaluate("!document.querySelector('.folder-panel').getAnimations().some(a=>a.playState==='running')"),'展开动画未结束');
    await top.click('.folder-title');
    await top.send('Input.insertText',{text:'文件夹验收'});
    await key(top,'Enter','Enter');
    await saved(folder,x=>x.title.endsWith('文件夹验收'),'文件夹名称未保存');
    if(withoutPicker){
      await key(top,'Escape','Escape');
      await until(()=>top.evaluate("document.querySelector('#folderStage').hidden"),'Escape 未收起');
      return;
    }
    await top.evaluate("window.folderEvents=[];window.originalAdd=addBoxPaths;addBoxPaths=async(id,paths)=>{folderEvents.push(['add',paths.length]);return window.originalAdd(id,paths)};true");
    await choose(top,'[data-f=add]',app,file);
    await saved(folder,x=>x.items.some(it=>it.p===file),'展开文件夹未添加文件').catch(async e=>{
      const detail=await top.evaluate("({open:folderOpen,closing:folderSession?.closing,trace:folderEvents,items:document.querySelectorAll('.folder-item').length,toast:document.querySelector('#toast').textContent})");
      throw Error(e.message+' '+JSON.stringify(detail));
    });
    await top.click('.folder-item',{button:'right'});
    await top.click('[data-f=alias]');
    await until(()=>top.evaluate("document.activeElement.matches('#aliasBox input')"),'别名输入框未获得焦点');
    await top.send('Input.insertText',{text:'测试项别名'});
    assert.equal(await top.evaluate("document.querySelector('#aliasBox input').value"),'测试项别名');
    await top.click('#aliasBox button');
    await saved(folder,x=>x.items.some(it=>it.p===file&&it.n==='测试项别名'),'项目别名未保存');
    await top.click('.folder-item');
    await opened();
    await until(()=>top.evaluate("document.querySelector('#folderStage').hidden"),'打开文件后未收起');
    await desk.click(selector(folder));
    await until(()=>top.evaluate("document.querySelector('.folder-item')?.getClientRects().length&&!document.querySelector('.folder-panel').getAnimations().some(a=>a.playState==='running')"),'文件夹条目未显示');
    await top.click('.folder-item',{button:'right'});
    await top.click('[data-f=removeItem]');
    await saved(folder,x=>!x.items.some(it=>it.p===file),'文件夹条目未移除');
    await top.click('#toast button');
    await saved(folder,x=>x.items.some(it=>it.p===file&&it.n==='测试项别名'),'撤销未恢复文件及别名');
    await choose(top,'[data-f=cover]',app,imageFile);
    await until(()=>top.evaluate("!document.querySelector('#crop').classList.contains('hide')"),'文件夹封面裁剪未显示');
    await cropZoom(top);
    await top.click('#cOk');
    await saved(folder,x=>x.s.crop.z>1&&x.s.img!==folder.s.img,'文件夹封面未保存');
    await key(top,'Escape','Escape');
    await until(()=>top.evaluate("document.querySelector('#folderStage').hidden"),'Escape 未收起');
    });
    if(errors.length)throw Error(engine+' '+errors.join(' | '));
    if(withoutPicker)return {photos:report,folder:{opened:true,renamed:true,esc:true},nativePickerSkipped:true};
    return {photos:report,folder:{opened:true,renamed:true,added:true,alias:true,openedFile:true,removedAndRestored:true,coverChangedAndCropped:true,esc:true}};
  }
});
