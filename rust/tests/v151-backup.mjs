import {runBoth,until} from './widget-parity-runner.mjs';
import {readFile,writeFile,mkdir,rename} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {execFile} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import path from 'node:path';
import assert from 'node:assert/strict';
process.env.XINGXU_PARITY_ENGINE='Rust';
const sum=async file=>createHash('sha256').update(await readFile(file)).digest('hex');
const accounts=['first','second'].map(k=>({id:'test_'+k,email:k+'@example.invalid',host:'imap.example.invalid',port:993,enabled:false}));
await runBoth({name:'v151-完整备份',async prepare({cfg,profile}){
  Object.assign(cfg.island,{tutorialDone:true,clipboardEnabled:false,otpAlerts:false,mailboxes:accounts});
  await mkdir(path.join(profile,'lyrics'),{recursive:true});
  await writeFile(path.join(profile,'lyrics','sample.lrc'),'[00:01]test');
},async check({profile,cfg,desk,page,app,configFile}){
 const cc=await page('cc');
 async function pick(command,name,save=false) {
    const args=['-NoProfile','-File',path.resolve('tests/choose-file.ps1'),'-AppId',String(app.pid),'-File',path.join(profile,name)];
    if(save)args.push('-SaveAs');
    const [result]=await Promise.all([cc.evaluate(command),promisify(execFile)('pwsh.exe',args,{windowsHide:true,timeout:35000})]);
    return result;
 }
 const images=rows=>rows.filter(w=>w.s.img).map(w=>fileURLToPath(w.s.img));
 const hashes=await Promise.all(images(cfg.widgets).map(sum));assert.equal(hashes.length,6);
 assert.equal(await pick('xx.exportCfg(true)','full.json',true),true);
 const raw=await readFile(path.join(profile,'full.json'),'utf8');
 assert.ok(!raw.includes('.dpapi')&&!raw.includes('mail-otp-'));
 const full=JSON.parse(raw);assert.equal(full.xingxuBackup,1);
 assert.equal(Object.keys(full.images).length,6);
 assert.deepEqual(full.state.island.mailboxes,accounts);
 await rename(path.join(profile,'img'),path.join(profile,'old-img'));
 await rename(path.join(profile,'lyrics'),path.join(profile,'old-lrc'));
 assert.equal(await pick('xx.importCfg()','full.json'),true);
 const state=JSON.parse(await readFile(configFile,'utf8'));
 assert.deepEqual(state.island.mailboxes,accounts);
 assert.deepEqual(await Promise.all(images(state.widgets).map(sum)),hashes);
 assert.equal(await readFile(path.join(profile,'lyrics','sample.lrc'),'utf8'),'[00:01]test');
 assert.equal(state.widgets.filter(w=>w.vis).length,15);
 await until(()=>desk.evaluate('document.querySelectorAll("#layer>.wg>.wimg").length===6'),'图片引用未恢复');
 const decoded=await desk.evaluate('(async()=>{const all=[...document.querySelectorAll("#layer>.wg>.wimg")];return (await Promise.all(all.map(async el=>{const img=new Image();img.src=JSON.parse(el.style.backgroundImage.slice(4,-1));await img.decode();return img.naturalWidth>0}))).filter(Boolean).length})()');
 assert.equal(decoded,6);
 return {widgets:15,sixOriginalHashes:true,decoded,bindings:2,localLyrics:true,noAuthorizationFiles:true};
}});
