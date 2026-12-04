const fs=require('node:fs');
const path=require('node:path');
const {pathToFileURL}=require('node:url');
const {createHash,randomUUID}=require('node:crypto');

const UPDATE=0x031d, MAX_PNG=15*1024*1024;
const managedName=/^clip-[a-f0-9]{64}\.png$/;
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');

class ClipboardStore{
  constructor({dir,clipboard,native,nativeImage,changed=()=>{},alert=()=>{}}){
    this.dir=dir;this.clipboard=clipboard;this.native=native;this.nativeImage=nativeImage;
    this.changed=changed;this.alert=alert;this.images=[];this.texts=[];this.revision=0;
    this.suppressed=null;this.seen=null;this.window=null;this.dragPaths=new Set();
    this.clearFiles();
  }
  safeDir(create=false){
    const tmp=path.dirname(this.dir);
    if(!fs.lstatSync(tmp).isDirectory()||fs.lstatSync(tmp).isSymbolicLink())throw Error('临时目录不可用');
    if(create&&!fs.existsSync(this.dir))fs.mkdirSync(this.dir);
    const stat=fs.lstatSync(this.dir);
    if(!stat.isDirectory()||stat.isSymbolicLink())throw Error('剪贴板缓存目录不可用');
  }
  clearFiles(){
    let names;
    try{this.safeDir();names=fs.readdirSync(this.dir);}catch{return;}
    for(const name of names)if(managedName.test(name))this.unlink(path.join(this.dir,name));
  }
  unlink(p){
    if(this.dragPaths.has(p))return;
    try{this.safeDir();fs.unlinkSync(p);}catch{/* 已清理或文件暂时被拖放目标占用，下次启动再次清理。 */}
  }
  finishDrag(paths){
    for(const p of paths){
      this.dragPaths.delete(p);
      if(!this.images.some(item=>item.p===p))this.unlink(p);
    }
  }
  touch(){this.revision++;this.changed();}
  snapshot(){return {revision:this.revision,images:this.images,texts:this.texts};}
  clear(system=false){
    clearTimeout(this.timer);
    this.images=[];this.texts=[];this.clearFiles();this.touch();
    if(system){
      try{return this.write(()=>this.clipboard.clear())||this.clipboard.availableFormats().length===0;}catch{return false;}
    }
    return true;
  }
  remove(id){
    for(const list of [this.images,this.texts]){
      const index=list.findIndex(i=>i.id===id);
      if(index<0)continue;
      const [item]=list.splice(index,1);if(item.p)this.unlink(item.p);
      this.touch();return true;
    }
    return false;
  }
  listen(win){
    if(this.window===win)return;
    this.stop();
    if(!win||!this.native)return;
    if(!this.native.listen(win))return;
    this.window=win;this.seen=this.native.sequence();
    win.hookWindowMessage(UPDATE,()=>{
      clearTimeout(this.timer);
      this.timer=setTimeout(()=>this.capture(),80);
    });
  }
  stop(){
    clearTimeout(this.timer);
    if(this.window&&!this.window.isDestroyed()){
      this.window.unhookWindowMessage(UPDATE);this.native.unlisten(this.window);
    }
    this.window=null;
  }
  capture(retry=false){
    if(!this.window)return;
    const n=this.native,c=this.clipboard,seq=n.sequence();
    if(!seq||seq===this.suppressed||seq===this.seen)return;
    try{
      if(n.has('ExcludeClipboardContentFromMonitorProcessing')||n.has('ClipboardViewerIgnore')||n.has(15))return;
      if(n.has('CanIncludeInClipboardHistory')){
        const flag=c.readBuffer('CanIncludeInClipboardHistory');
        if(!flag?.[0])return;
      }
      const imageFormat=n.has(8)||n.has(17)||n.has(2)||n.has('PNG');
      const textFormat=n.has(13)||n.has(1);
      if(!imageFormat&&!textFormat)return;
      let image=null,text='';
      try{if(imageFormat)image=c.readImage();}catch(err){if(!retry)throw err;}
      try{if(textFormat)text=c.readText();}catch(err){if(!retry)throw err;}
      if(seq!==n.sequence())return;
      let detail='',failure='';
      if(image&&!image.isEmpty()){
        try{
          const png=image.toPNG(),size=image.getSize();
          if(png.length>MAX_PNG)failure='图片超过 15 MB 上限';
          else if(png.length){
            this.addImage(png,size);
            detail='图片 · '+size.width+'×'+size.height;
          }
        }catch{failure='图片缓存写入失败';}
      }
      if(text.trim()){
        if(text.length>20000)failure='文字超过 20000 字上限';
        else{this.addText(text);detail=this.texts[0].preview;}
      }
      if(!detail&&!failure){
        if(text)return;
        throw Error();
      }
      this.seen=seq;
      if(detail)this.touch();
      this.alert({ok:!!detail,detail:detail||failure});
    }catch{
      if(seq!==n.sequence())return;
      if(!retry){this.timer=setTimeout(()=>this.capture(true),60);return;}
      this.seen=seq;this.alert({ok:false,detail:'剪贴板正忙或内容受限'});
    }
  }
  addText(text){
    const old=this.texts.find(i=>i.text===text);
    this.texts=this.texts.filter(i=>i!==old);
    this.texts.unshift({id:old?.id||randomUUID(),text,preview:text.trim().replace(/\s+/g,' ').slice(0,72),at:Date.now()});
    this.texts.splice(30);
  }
  addImage(bytes,{width,height}){
    const id=digest(bytes),p=path.join(this.dir,'clip-'+id+'.png');
    this.safeDir(true);
    try{fs.writeFileSync(p,bytes,{flag:'wx'});}
    catch(e){
      if(e.code!=='EEXIST'){this.unlink(p);throw e;}
      const stat=fs.lstatSync(p);
      if(!stat.isFile()||stat.isSymbolicLink()||stat.size!==bytes.length||digest(fs.readFileSync(p))!==id)throw Error('缓存无效');
    }
    this.images=this.images.filter(i=>i.id!==id);
    this.images.unshift({id,p,url:pathToFileURL(p).href,width,height,at:Date.now()});
    for(const old of this.images.splice(12))this.unlink(old.p);
  }
  validImage(item){
    if(!item)return false;
    try{
      this.safeDir();const st=fs.lstatSync(item.p);
      return st.isFile()&&!st.isSymbolicLink()&&st.size<=MAX_PNG&&digest(fs.readFileSync(item.p))===item.id;
    }catch{return false;}
  }
  write(fn){
    const before=this.native?.sequence();
    if(before==null){fn();return false;}
    try{fn();}finally{
      const after=this.native.sequence();
      if(before!==after)this.suppressed=after;
    }
    return before!==this.suppressed&&this.suppressed===this.native.sequence();
  }
  copy(id){
    try{
      const text=this.texts.find(i=>i.id===id);
      if(text){
        if(this.write(()=>this.clipboard.writeText(text.text))&&this.clipboard.readText()===text.text)return {ok:true};
      }else{
        const item=this.images.find(i=>i.id===id);
        if(this.validImage(item)){
          const img=this.nativeImage.createFromPath(item.p);
          if(!img.isEmpty()){
            if(!this.write(()=>this.clipboard.writeImage(img)))return {ok:false,message:'复制失败'};
            const check=this.clipboard.readImage();
            if(!check.isEmpty()){
              const size=check.getSize();
              if(size.width===item.width&&size.height===item.height)return {ok:true};
            }
          }
        }
      }
    }catch{}
    return {ok:false,message:'复制失败'};
  }
}
module.exports={ClipboardStore};
