const fs=require('fs'),path=require('path');
const {localPath}=require('./island-state');

const program=/^(?:无线外设电量监视器|DeviceBatteryViewer|ai-periph-monitor|DeviceBatteryTray)[^\\/]*\.exe$/i;
const isProgram=name=>program.test(name)&&!/uninstall|unins\d*|卸载/i.test(name);

// lstat 能识别符号链接和 junction；其他带重解析标记的 NTFS 对象由 Win32 补查。
function safePath(file,native,directory=false){
  if(typeof file!=='string'||!localPath(file)||file.split(/[\\/]/).includes('..'))return false;
  let current=path.normalize(file);
  try{
    let wantDirectory=directory;
    for(;;){
      const stat=fs.lstatSync(current,{throwIfNoEntry:false});
      if(!stat||stat.isSymbolicLink()||!(wantDirectory?stat.isDirectory():stat.isFile()))return false;
      const attrs=native.fileAttributes(current);
      if(attrs===0xffffffff||(attrs&0x400)!==0)return false;
      const parent=path.dirname(current);
      if(parent===current)return true;
      current=parent;wantDirectory=true;
    }
  }catch{return false;}
}
function children(dir,directories=false){
  try{return fs.readdirSync(dir,{withFileTypes:true}).filter(f=>directories?f.isDirectory():f.isFile()).map(f=>f.name);}
  catch{return [];}
}
function interpreter(dir,native){
  const roots=[dir,path.dirname(dir)];
  const candidates=roots.flatMap(root=>['.venv','venv','.build-venv'].map(env=>path.join(root,env,'Scripts','pythonw.exe')));
  if(process.env.VIRTUAL_ENV)candidates.push(path.join(process.env.VIRTUAL_ENV,'Scripts','pythonw.exe'));
  candidates.push(path.join(dir,'pythonw.exe'));
  // 源码安装器可能登记实际使用的解释器，而此解释器未加入 PATH。
  const uninstall=native.batteryInstallInfo?.().uninstall||'';
  const python=/^\s*"([^"]*\\pythonw\.exe)"(?=\s|$)/i.exec(uninstall);
  if(python)candidates.push(python[1]);
  for(const part of (process.env.PATH||'').split(';')){
    const folder=part.replace(/^"|"$/g,'');
    if(localPath(folder))candidates.push(path.join(folder,'pythonw.exe'));
  }
  const local=process.env.LOCALAPPDATA;
  for(const base of [local&&path.join(local,'Programs','Python'),local&&path.join(local,'Python'),process.env.ProgramFiles]){
    if(!base)continue;
    for(const name of children(base,true).filter(n=>/^Python(?:[\d.]+|core-[\d.]+(?:-\w+)?)$/i.test(n)).sort((a,b)=>b.localeCompare(a,undefined,{numeric:true}))){
      candidates.push(path.join(base,name,'pythonw.exe'));
    }
  }
  return candidates.find(p=>safePath(p,native));
}
function asEntry(file,native,recorded=false){
  if(!file||!safePath(file,native))return null;
  const name=path.basename(file),dir=path.dirname(file);
  if(isProgram(name)||(recorded&&/\.exe$/i.test(name)&&!/uninstall|unins\d*|卸载/i.test(name)))return {exe:file,args:[],dir};
  if(name.toLowerCase()!=='launcher_main.py')return null;
  const exe=interpreter(dir,native);
  return exe?{exe,args:[file],dir}:null;
}
function inDirectory(dir,native){
  if(!safePath(dir,native,true))return null;
  const names=children(dir).filter(isProgram).sort((a,b)=>b.localeCompare(a,undefined,{numeric:true}));
  for(const name of [...names,'launcher_main.py']){
    const entry=asEntry(path.join(dir,name),native);
    if(entry)return entry;
  }
  return null;
}
function discover(native,dir,recorded){
  const primary=asEntry(recorded,native,true)||inDirectory(dir,native);
  if(primary)return primary;
  const reg=native.batteryInstallInfo?.()||{};
  const installed=inDirectory(reg.location,native);
  if(installed)return installed;
  const match=/^\s*(?:"([^"]+\.exe)"|([a-z]:\\.*?\.exe)(?=\s|$))/i.exec(reg.uninstall||'');
  const exe=match&&(match[1]||match[2]);
  // 同一发行文件可用 --uninstall 注册卸载；独立卸载器只用于定位同目录的主程序。
  const selfUninstall=match&&/^--uninstall\s*$/i.test(reg.uninstall.slice(match[0].length).trim());
  return exe?(asEntry(exe,native,selfUninstall)||inDirectory(path.dirname(exe),native)):null;
}
module.exports={discover,safePath};
