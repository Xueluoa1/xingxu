const {test}=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {ClipboardStore}=require('../app/clipboard-store');
const {settings}=require('../app/island-state');

function image(bytes){
  return {getSize:()=>({width:16,height:12}),toPNG:()=>bytes,toBitmap:()=>bytes,isEmpty:()=>!bytes.length};
}
function fixture(t){
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'xx-clip-')),dir=path.join(root,'clipboard');
  const board={seq:1,text:'',bytes:Buffer.alloc(0),flag:Buffer.from([1]),formats:[],reads:0},events=[];
  let handler,removed=0;
  const win={isDestroyed:()=>false,hookWindowMessage:(id,fn)=>{assert.equal(id,0x031d);handler=fn;},unhookWindowMessage:()=>handler=null};
  const native={sequence:()=>board.seq,listen:()=>true,unlisten:()=>removed++,has:f=>board.formats.includes(f)};
  const clipboard={
    readText(){board.reads++;return board.text;},readBuffer:()=>board.flag,
    readImage(){board.reads++;return image(board.bytes);},availableFormats:()=>board.formats,
    writeText(text){board.text=text;board.bytes=Buffer.alloc(0);board.formats=[13];board.seq++;},
    writeImage(img){board.bytes=img.toPNG();board.text='';board.formats=[8];board.seq++;},
    clear(){board.text='';board.bytes=Buffer.alloc(0);board.formats=[];board.seq++;}
  };
  const store=new ClipboardStore({dir,clipboard,native,nativeImage:{createFromPath:p=>image(fs.readFileSync(p))},alert:r=>events.push(r)});
  store.listen(win);
  t.after(()=>{store.stop();store.clear();fs.rmSync(root,{recursive:true,force:true});});
  const put=(formats,text='',bytes=Buffer.alloc(0))=>{Object.assign(board,{formats,text,bytes});board.seq++;store.capture();};
  return {dir,board,native,clipboard,store,events,put,message:()=>handler?.(),removed:()=>removed};
}
test('clipboard settings migrate with both switches independently configurable',()=>{
  for(const v of [true,false]){const cfg=settings({clipboardEnabled:v,clipboardAlerts:!v},new Set());assert.equal(cfg.clipboardEnabled,v);assert.equal(cfg.clipboardAlerts,!v);}
  const cfg=settings({},new Set());assert(cfg.clipboardEnabled&&cfg.clipboardAlerts);
});
test('text history keeps exact whitespace, deduplicates, caps at 30, and copies by ID',t=>{
  const {store,put,board,events}=fixture(t);
  for(let i=0;i<31;i++)put([13],'desk '+i);
  assert.equal(store.texts.length,30);assert(!store.texts.some(i=>i.text==='desk 0'));
  const id=store.texts.at(-1).id;put([13],'desk 1');assert.equal(store.texts[0].id,id);
  put([13],' project\nnotes ');assert.equal(store.texts[0].preview,'project notes');
  assert.deepEqual(store.copy(id),{ok:true});assert.equal(board.text,'desk 1');
  const size=events.length;store.capture();assert.equal(events.length,size);
  assert(store.remove(id));assert.equal(store.copy(id).ok,false);store.clear();assert.equal(store.texts.length,0);
});
test('image SHA deduplication, bounded cache, native drag lifetime and clearing',t=>{
  const {store,put,dir,events}=fixture(t);
  const add=i=>put([8],'',Buffer.from('png fixture '+i));
  add(0);add(1);const first=store.images[1];add(0);assert.equal(store.images[0].id,first.id);
  assert(store.copy(first.id).ok);for(let i=2;i<=13;i++)add(i);
  assert.equal(store.images.length,12);assert.equal(fs.readdirSync(dir).length,12);assert(!fs.existsSync(first.p));
  const removed=store.images[0],pinned=store.images[1];fs.unlinkSync(removed.p);assert(!store.copy(removed.id).ok);
  store.dragPaths.add(pinned.p);store.clear();assert(fs.existsSync(pinned.p));
  store.finishDrag([pinned.p]);assert.deepEqual(fs.readdirSync(dir),[]);assert.equal(store.images.length,0);
  put([8],'',Buffer.alloc(15*1024*1024+1));assert.match(events.at(-1).detail,/15 MB/);assert.equal(store.images.length,0);
});
test('privacy flags, self writes, file drops, whitespace and empty clipboard stay silent',t=>{
  const {put,store,board,events,clipboard}=fixture(t);
  for(const tag of ['ExcludeClipboardContentFromMonitorProcessing','ClipboardViewerIgnore'])put([13,8,tag],'private',Buffer.from('preview'));
  board.flag=Buffer.alloc(4);put([13,8,'CanIncludeInClipboardHistory'],'private');
  store.write(()=>clipboard.writeText('123456'));store.capture();
  put([15]);put([]);put([13,8,15],'shell selection',Buffer.from('file preview'));assert.equal(board.reads,0);
  put([13],' \t');assert.deepEqual(events,[]);assert.deepEqual(store.texts,[]);assert.deepEqual(store.images,[]);
  board.flag=Buffer.from([1,0,0,0]);put([13,'CanIncludeInClipboardHistory'],'ordinary');assert.equal(store.texts[0].text,'ordinary');
});
test('ordinary links, paths, notes and four through eight digit numbers are retained verbatim',t=>{
  const {put,store,events}=fixture(t);
  const values=['https://github.com/example/app/issues/4070','C:\\Users\\demo\\2026\\clip2.png',
    '密码字段只是文档示例。\nThe secret parameter is optional.','demo42@example.com','v1.5.0','1080p','RTX4070',
    '2026','8080','12345','123456','1234567','00123456'];
  for(const value of values){put([13],value);assert.equal(store.texts[0].text,value);assert.equal(events.at(-1).ok,true);}
  assert.equal(events.length,values.length);
});
test('image copy accepts alpha rounding but requires a changed sequence and a nonempty image of the stored size',t=>{
  const {put,store,clipboard}=fixture(t);
  const original=Buffer.from([128,64,32,128]),rounded=Buffer.from([127,64,32,128]);
  put([8],'',original);const id=store.images[0].id;
  clipboard.readImage=()=>image(rounded);assert.deepEqual(store.copy(id),{ok:true});
  clipboard.readImage=()=>({...image(rounded),getSize:()=>({width:15,height:12})});assert.equal(store.copy(id).ok,false);
  clipboard.readImage=()=>image(Buffer.alloc(0));assert.equal(store.copy(id).ok,false);
  clipboard.readImage=()=>image(rounded);clipboard.writeImage=()=>{};assert.equal(store.copy(id).ok,false);
});
test('mixed Office formats share one notification and history update, with independent size limits',t=>{
  const {put,store,events}=fixture(t);
  let updates=0;store.changed=()=>updates++;
  const small=Buffer.from('table preview'),max=15*1024*1024,atLimit='x'.repeat(20000),over=atLimit+'x';
  put([8,13],'A1\tB1',small);store.capture();
  assert.equal(store.images.length,1);assert.equal(store.texts[0].text,'A1\tB1');
  assert.deepEqual(events,[{ok:true,detail:'A1 B1'}]);assert.equal(updates,1);
  put([8,13],atLimit,Buffer.alloc(max+1));
  assert.equal(store.texts[0].text,atLimit);assert.equal(store.images.length,1);assert.equal(events.at(-1).ok,true);
  put([8,13],over,Buffer.alloc(max));
  assert.equal(store.images.length,2);assert.equal(store.texts.length,2);assert.match(events.at(-1).detail,/图片/);
  put([13],over);assert.deepEqual(events.at(-1),{ok:false,detail:'文字超过 20000 字上限'});
  put([8],'',Buffer.alloc(max+1));assert.deepEqual(events.at(-1),{ok:false,detail:'图片超过 15 MB 上限'});
  assert.equal(events.length,5);assert.equal(updates,3);
});
test('session cleanup preserves system content and explicit clear suppresses its native update',t=>{
  const {put,store,board,events,dir}=fixture(t),bytes=Buffer.from('preview');
  put([8,13],'first',bytes);const seq=board.seq;store.clear();
  assert.deepEqual(fs.readdirSync(dir),[]);assert.deepEqual(store.texts,[]);assert.deepEqual(store.images,[]);
  assert.equal(board.seq,seq);assert.equal(board.text,'first');assert.deepEqual(board.bytes,bytes);
  put([8,13],'second',bytes);assert.equal(store.clear(true),true);
  assert.equal(store.suppressed,board.seq);assert.equal(board.text,'');assert.equal(board.bytes.length,0);assert.deepEqual(board.formats,[]);
  store.capture();assert.equal(events.length,2);assert.deepEqual(fs.readdirSync(dir),[]);
  assert.deepEqual(store.texts,[]);assert.deepEqual(store.images,[]);
});
test('native updates debounce and retry once, obsolete retries and stopped listeners stay quiet',async t=>{
  const {board,message,store,events,removed}=fixture(t),wait=ms=>new Promise(ok=>setTimeout(ok,ms));
  board.seq++;board.formats=[13];message();message();await wait(100);assert.deepEqual(events,[]);
  board.text='now readable';await wait(85);assert.equal(events.length,1);assert(events[0].ok);
  board.seq++;board.text='';message();await wait(190);assert.equal(events.length,2);assert.equal(events[1].ok,false);
  board.seq++;message();store.stop();await wait(160);assert.equal(removed(),1);assert.equal(events.length,2);
});
