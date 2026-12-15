// Only reads configuration and image files. No mailbox details are printed.
import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {isDeepStrictEqual as equal} from 'node:util';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const [beforeFile,afterFile,mode]=process.argv.slice(2);
const parse=async file=>JSON.parse((await readFile(file,'utf8')).replace(/^\uFEFF/,''));
const before=await parse(beforeFile),after=await parse(afterFile);
const sum=async p=>createHash('sha256').update(await readFile(p)).digest('hex');
const widgets=c=>c.widgets.filter(w=>w.vis);
if(widgets(before).length!==15||widgets(after).length!==15)throw Error('插件数量不符');
if(before.island.mailboxes.length!==2||!equal(before.island.mailboxes,after.island.mailboxes))throw Error('邮箱配置改变');
let moved=0,images=0;
const base=process.env.APPDATA;
for(const w of widgets(before)){
 const other=after.widgets.find(row=>row.id===w.id);
 if(!other)throw Error('插件标识改变');
 if(!w.s.img)continue;
 images++;
 const old=fileURLToPath(w.s.img),cur=fileURLToPath(other.s.img);
 const legacy=path.join(base,'XingXu','img'),rust=path.join(base,'XingXu-Rust','img');
 if(path.dirname(old).toLowerCase()===legacy.toLowerCase()){
    const expected=path.join(rust,path.basename(old));
    if(await sum(old)!==await sum(expected))throw Error('旧目录和新版副本图片哈希不同');
    if(mode==='migrated'){
       if(path.normalize(cur).toLowerCase()!==expected.toLowerCase())throw Error('图片未迁入新目录');
       const a=new URL(w.s.img),b=new URL(other.s.img);
       if(a.search!==b.search||a.hash!==b.hash)throw Error('图片标记发生变化');
       moved++;other.s.img=w.s.img;
    }
 }
}
if(images!==6)throw Error('图片数发生变化');
if(!equal(before,after))throw Error('除图片引用外，配置发生变化');
console.log(JSON.stringify({visible:15,bindings:2,images,moved,equivalent:true}));
