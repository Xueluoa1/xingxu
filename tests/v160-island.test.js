const {test}=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const {pathToFileURL}=require('node:url');
const {settings,bounds,remainingShelf}=require('../app/island-state');
const {importSticker}=require('../app/stickers');
const {solarDay,fetchCity}=require('../app/weather');
const {SpringAxis}=require('../app/ui/spring');
test('legacy capsule defaults and validated shape, style and sticker settings',()=>{
  const clean=raw=>settings(raw,new Set());
  assert.deepEqual([clean({}).form,clean({}).style,clean({}).shelfAutoRemove],['capsule','workbench',true]);
  for(const style of ['workbench','glow','terminal','pixel','vinyl'])for(const form of ['notch','split','capsule','strip']){
    const s=clean({style,form,sticker:'ghost',stickerGlobal:false,stickerPixelated:false,stickerScale:800,shelfAutoRemove:false});
    assert.deepEqual([s.style,s.form,s.sticker,s.stickerGlobal,s.stickerPixelated,s.stickerScale,s.shelfAutoRemove],[style,form,'ghost',false,false,130,false]);
  }
  assert.equal(clean({style:'bad',sticker:'custom_missing'}).sticker,'none');
});
test('imported animated bytes stay intact, external and malformed references are discarded',t=>{
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'xx-pet-'));t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  const dir=path.join(root,'img');fs.mkdirSync(dir);
  const file=path.join(root,'source.svg');
  const vector='<svg xmlns="http://www.w3.org/2000/svg"><circle r="4"><animate attributeName="r" values="4;8;4" dur="2s" repeatCount="indefinite"/></circle></svg>';
  fs.writeFileSync(file,vector);const pending=new Set(),item=importSticker(file,dir,pending);
  assert.equal(fs.readFileSync(new URL(item.src),'utf8'),vector);assert.equal(pending.size,1);
  const gif=Buffer.from('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7','base64');
  const animated=Buffer.concat([gif.subarray(0,-1),gif.subarray(19)]);
  const sprite=path.join(root,'twice.gif');fs.writeFileSync(sprite,animated);
  const kept=importSticker(sprite,dir,pending);assert.deepEqual(fs.readFileSync(new URL(kept.src)),animated);
  const clean=(list)=>settings({sticker:item.id,customStickers:list},new Set(),dir);
  assert.deepEqual(clean([item,item]).customStickers,[item]);assert.equal(clean([item]).sticker,item.id);
  for(const src of [pathToFileURL(file).href,'https://example.invalid/a.svg',item.src+'?a','file://host/share/a.svg','file:///%zz',item.src+'.gif']){
    assert.deepEqual(clean([{...item,src}]).customStickers,[]);
  }
  assert.equal(clean(Array.from({length:20},(_,i)=>({...item,id:'custom_item'+i}))).customStickers.length,16);
  for(const bad of ['<svg><script/></svg>','<svg onload="x"/>','<svg><style>@import "remote";</style></svg>','<svg><image href="https://example.invalid/x"/></svg>','<svg><path fill="url(https://example.invalid/x)"/></svg>']){
    fs.writeFileSync(file,bad);assert.throws(()=>importSticker(file,dir,pending));
  }
});
test('all dock edges respect virtual monitor origins and scaled safety margins',()=>{
  const d={x:-2560,y:100,width:2560,height:1440};
  for(const scale of [80,100,135])for(const edge of ['top','left','right']){
    const s=settings({form:'notch',style:'pixel',gap:24,scale,edge},new Set()),b=bounds(d,s);
    assert.deepEqual(b,bounds(d,{...s,gap:0}));
    if(edge==='top')assert.equal(b.y,d.y);
    else {assert(b.width>=408*scale/100+64);assert.equal(edge==='left'?b.x:b.x+b.width,edge==='left'?d.x:d.x+d.width);}
    const tiny=bounds({...d,width:240,height:140},s);assert(tiny.width<=240&&tiny.height<=140);
  }
});
test('solar clock uses station date and offset, honours upstream observations and polar days',async()=>{
  const station={lat:31.23,lon:121.47,utcMinutes:480},noon=Date.parse('2026-06-21T04:00:00Z');
  const sun=solarDay(station,noon);
  assert.match(sun.sunrise,/^04:/);assert.match(sun.sunset,/^19:/);assert(sun.progress>.45&&sun.progress<.55);
  const known=solarDay({...station,astronomy:[{date:'2026-06-21',rise:'04:50 AM',set:'07:00 PM'}]},noon);
  assert.equal(known.sunset,'19:00');assert.match(known.label,/日落 7 小时/);
  assert.match(solarDay(station,noon+12*3600000).label,/日出/);
  assert.equal(solarDay({lat:85,lon:0,utcMinutes:0},noon).label,'极昼');
  assert.equal(solarDay({lat:85,lon:0,utcMinutes:0},Date.parse('2026-12-20')).label,'极夜');
  assert.equal(solarDay({}),null);
  const w=await fetchCity('openmeteo','Shanghai',async url=>url.includes('geocoding')?{results:[{name:'Shanghai',latitude:31.2,longitude:121.5}]}:{current:{temperature_2m:24},utc_offset_seconds:28800,daily:{time:['2026-06-21'],weather_code:[0],temperature_2m_max:[30],temperature_2m_min:[20],sunrise:['2026-06-21T04:50'],sunset:['2026-06-21T19:00']}});
  assert.equal(w.lon,121.5);assert.equal(w.utcMinutes,480);assert.equal(w.astronomy[0].set,'2026-06-21T19:00');
});
test('spring impulses preserve instantaneous position, add velocity and converge in both directions',()=>{
  for(const [z,w] of [[.82,30],[.98,34],[.95,26],[1,52]]){
    const a=new SpringAxis(40);a.retarget(398,10,z,w);const [p,v]=a.sample(64);
    a.impulse(-140,64);assert.equal(a.goal,398);assert(Math.abs(a.sample(64)[0]-p)<1e-9);assert(Math.abs(a.sample(64)[1]-v+140)<1e-7);
    a.retarget(40,90,.98,34);const [end,speed]=a.sample(1500);assert(Math.abs(end-40)<1e-8);assert(Math.abs(speed)<1e-7);
  }
});
test('shelf retention and partial accepted deliveries keep independent references',()=>{
  const shelf=[{p:'C:\\A'},{p:'D:\\B'},{p:'E:\\C'}];
  const d={cfg:{shelf,shelfAutoRemove:false},chosen:shelf.slice(0,2),internal:true,accepted:new Set(['d:\\b'])};
  assert.equal(remainingShelf(d),shelf);d.cfg.shelfAutoRemove=true;
  assert.deepEqual(remainingShelf(d),[shelf[0],shelf[2]]);
  assert.deepEqual(remainingShelf({...d,internal:false}),[shelf[2]]);
});
