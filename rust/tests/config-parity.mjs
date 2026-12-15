import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {setTimeout as delay} from 'node:timers/promises';

const exec = promisify(execFile);
const chooser = fileURLToPath(new URL('./choose-file.ps1', import.meta.url));
// Two frames, one red and one blue, with a half-second delay.
const apng = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACGFjVEwAAAACAAAAAPONk3AAAAAaZmNUTAAAAAAAAAABAAAAAQAAAAAAAAAAAAEAAgAAVGxhaAAAAA1JREFUeJxj+M/A8B8ABQAB/4mZPR0AAAAaZmNUTAAAAAEAAAABAAAAAQAAAAAAAAAAAAEAAgAAzx+LvAAAABFmZEFUAAAAAnicY2Bg+P8fAAMCAf/1e6XXAAAAAElFTkSuQmCC','base64');

export async function check({cc,profile,cfg,appId,until}) {
  const file = name => path.join(profile,name);
  const disk = async name => JSON.parse(await readFile(file(name),'utf8'));
  async function pick(command,name,save=false) {
    const args=['-NoProfile','-ExecutionPolicy','Bypass','-File',chooser,'-AppId',String(appId),'-File',file(name)];
    if (save) args.push('-SaveAs');
    const [result] = await Promise.all([cc.evaluate(command),exec('powershell.exe',args,{windowsHide:true,timeout:60000})]);
    return result;
  }
  const corrupt = await readFile(file('config.json'),'utf8');
  assert.equal(corrupt,'{"v":1,');
  await mkdir(file('img'),{recursive:true});
  const originalImage=file('img/1234567890abcdef.png');
  await writeFile(originalImage,apng);
  await cc.evaluate("(()=>{const s=xx.getState();s.preset='jade';s.settings.fullpause=!s.settings.fullpause;xx.setState(s)})()");
  await until(async()=>{try{return (await disk('config.recovery.json')).preset==='jade'}catch{return false}},'恢复布局未保存');
  await delay(3500);
  assert.deepEqual(await readFile(originalImage),apng);
  assert.equal(await readFile(file('config.json'),'utf8'),corrupt);

  const accounts = ['first','second'].map(id=>({id:'qa_'+id,email:id+'@example.invalid',host:'imap.example.invalid',port:993,enabled:false}));
  const source = structuredClone(cfg);
  source.widgets = Array.from({length:15},(_,i)=>({...cfg.widgets[0],id:'widget-'+i,x:i*20}));
  Object.assign(source.island,{mailboxes:accounts,avoid:false,offset:80});
  delete source.island.fullscreen;
  await writeFile(file('legacy.json'),JSON.stringify(source));
  assert.equal(await pick('xx.importCfg()','legacy.json'),true);
  const restored = await disk('config.json');
  assert.equal(restored.island.offset,36);
  assert.equal(restored.island.fullscreen,'show');
  assert.deepEqual(restored.widgets.map(w=>w.id),source.widgets.map(w=>w.id));
  assert.deepEqual(restored.island.mailboxes,accounts);
  const backup = (await readdir(profile)).find(p=>p.startsWith('config.damaged-'));
  assert.equal(await readFile(file(backup),'utf8'),corrupt);

  assert.equal(await pick('xx.exportCfg()','backup.json',true),true);
  const exported = await disk('backup.json');
  assert.deepEqual(exported.island.mailboxes,accounts);
  source.island.mailboxes=[];
  await writeFile(file('old-rust.json'),JSON.stringify(source));
  assert.equal(await pick('xx.importCfg()','old-rust.json'),true);
  assert.deepEqual((await disk('config.json')).island.mailboxes,accounts);
  assert.equal(await pick('xx.importCfg()','backup.json'),true);
  assert.deepEqual((await disk('config.json')).island.mailboxes,accounts);

  await writeFile(file('测试.svg'),'<svg xmlns="http://www.w3.org/2000/svg" width="4" height="3"><rect width="4" height="3" fill="#507090"/></svg>');
  await writeFile(file('两帧.apng'),apng);
  for(const name of ['测试.svg','两帧.apng']) {
    assert.ok(await pick("xx.island('sticker-import')",name));
    const decoded=await cc.evaluate("(async()=>{const src=xx.getState().island.customStickers.at(-1).src;const im=new Image();im.src=src;await im.decode();return [im.naturalWidth,im.naturalHeight]})()");
    assert.deepEqual(decoded,name.endsWith('.svg')?[4,3]:[1,1]);
  }
  const saved=(await disk('config.json')).island.customStickers;
  assert.equal(saved.length,2);
  assert.deepEqual(await readFile(fileURLToPath(saved[1].src)),apng);
  return {recovered:true,damagedFilePreserved:true,plugins:15,bindings:2,legacyOffset:36,legacyFullscreen:'show',decodedStickers:2,animatedPngPreserved:true};
}
