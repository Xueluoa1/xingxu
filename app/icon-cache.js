const fs=require('fs'),path=require('path'),{createHash}=require('crypto');
const {pathToFileURL,fileURLToPath}=require('url');
const dir=()=>path.join(require('electron').app.getPath('userData'),'icons');
const pngName=/^[0-9a-f]{64}\.png$/;
const pending=new Map();
const grace=120000;
let sweep=null,timer=null;
function onIdleSweep(callback){sweep=callback;}
function safeDirectory(){
  const d=dir();fs.mkdirSync(d,{recursive:true});
  if(fs.lstatSync(d).isSymbolicLink())throw Error('图标缓存目录不能是链接');
  return d;
}
function managed(src){
  if(typeof src!=='string'||!src.startsWith('file:///'))return '';
  try{const p=fileURLToPath(src);return path.dirname(p).toLowerCase()===dir().toLowerCase()&&pngName.test(path.basename(p))?p:'';}catch{return '';}
}
function storePng(bytes){
  const name=createHash('sha256').update(bytes).digest('hex')+'.png',file=path.join(safeDirectory(),name);
  try{fs.writeFileSync(file,bytes,{flag:'wx'});}catch(e){if(e.code!=='EEXIST'||!fs.lstatSync(file).isFile())throw e;}
  // 图标 IPC 先于配置提交。保护拖放、导入和异步游戏图标提取中的文件。
  pending.set(name,Date.now());
  if(sweep){clearTimeout(timer);timer=setTimeout(sweep,grace+100);timer.unref();}
  return pathToFileURL(file).href;
}
function migrateIcon(src){
  if(typeof src!=='string'||!src.startsWith('data:image/png;base64,'))return src;
  const bytes=Buffer.from(src.slice(22),'base64');
  return bytes.length>=8&&bytes.readBigUInt64BE()===0x89504e470d0a1a0an?storePng(bytes):'';
}
function* iconItems(state){
  yield* state.island?.shelf||[];
  for(const w of state.widgets||[]){
    if(w.type==='photo'&&w.link)yield w.link;
    if(['folder','organizer','launch'].includes(w.type))yield* w.items||[];
  }
}
function migrateEntries(state){
  let changed=false;
  for(const item of iconItems(state))if(item)for(const k of ['icon','icon48']){
    try{
      const url=migrateIcon(item[k]);if(url!==item[k]){item[k]=url;changed=true;}
    }catch(e){console.warn('无法迁移缓存图标',e.message);}
  }
  return changed;
}
function cached(src){
  const file=managed(src);return file && fs.lstatSync(file,{throwIfNoEntry:false})?.isFile();
}
function collectIcons(state,history,round){
  if(!fs.existsSync(dir()))return;
  const d=safeDirectory(),refs=new Set();
  const keep=src=>{const file=managed(src);if(file)refs.add(path.basename(file));};
  for(const item of iconItems(state)){keep(item?.icon);keep(item?.icon48);}
  for(const row of history)keep(row.icon);keep(round?.icon);
  for(const [name,t] of pending)if(refs.has(name)||Date.now()-t>=grace)pending.delete(name);
  for(const f of fs.readdirSync(d,{withFileTypes:true})){
    if(f.isFile()&&pngName.test(f.name)&&!refs.has(f.name)&&!pending.has(f.name))fs.unlinkSync(path.join(d,f.name));
  }
}
function exportState(state){
  const copy=structuredClone(state);
  for(const item of iconItems(copy))if(item)for(const k of ['icon','icon48']){
    if(!managed(item[k]))continue;
    safeDirectory();
    if(cached(item[k])){
      const file=managed(item[k]),bytes=fs.readFileSync(file);
      if(createHash('sha256').update(bytes).digest('hex')+'.png'===path.basename(file))item[k]='data:image/png;base64,'+bytes.toString('base64');
    }
  }
  return copy;
}
module.exports={onIdleSweep,storePng,migrateIcon,iconItems,migrateEntries,cached,collectIcons,exportState};
