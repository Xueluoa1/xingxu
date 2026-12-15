import {readFile,writeFile} from 'node:fs/promises';
import assert from 'node:assert/strict';
import path from 'node:path';
import {createHash} from 'node:crypto';
const [original,rust,destination,exe,controlFile]=process.argv.slice(2);
const parse=async file=>JSON.parse(await readFile(file,'utf8'));
const a=await parse(original),b=await parse(rust);
for(const k of ['rounds','seconds','warmupMs','settleMs','configSha256','sourceConfigSha256','helperId','widgets','imageCounts','isolatedMailAndClipboard']){
  assert.deepEqual(a.metadata[k],b.metadata[k],k);
}
assert.equal(a.metadata.hashes.Electron,b.metadata.hashes.Electron);
assert.equal(createHash('sha256').update(await readFile(exe)).digest('hex'),b.metadata.hashes.Rust);
assert.equal(a.metadata.widgets,15);
assert.equal(Object.values(a.metadata.imageCounts).reduce((x,y)=>x+y,0),6);
const clean=n=>Math.round(n*10)/10;
const mean=xs=>xs.reduce((v,x)=>v+x,0)/xs.length;
const median=xs=>[...xs].sort((x,y)=>x-y)[Math.floor(xs.length/2)];
function summary(data,engine,music,expanded){
 const batch=data.rows.filter(v=>v.engine===engine&&v.music===music&&v.expanded===expanded);
 assert.deepEqual(batch.map(r=>r.round).sort(),[1,2,3]);
 for(const row of batch){
   assert.ok(row.points.length>=3&&row.points.at(-1).ms>=15000);
   if(music)assert.ok(row.cover&&row.lyricLines===80&&row.positionDelta>7.5&&(!expanded||row.coverDecoded));
 }
 const metric=key=>{
   const runs=batch.map(v=>v[key]);
   return {mean:clean(mean(runs)),median:clean(median(runs)),rounds:runs.map(clean)};
 };
 const raw=batch.flatMap(v=>v.points);
 const cores=batch.map(row=>{
   const points=row.points;const first=points[0],last=points.at(-1);
   return (last.cpu100ns-first.cpu100ns)/(10000*(last.ms-first.ms));
 });
 return {workingSet:metric('resident'),commit:metric('commit'),peakWorkingSet:clean(Math.max(...raw.map(p=>p.treeMiB+p.helperMiB))),meanHelper:clean(mean(batch.map(v=>v.helper))),samples:raw.length,approxCpuSingleCorePercent:cores.every(c=>c>=0)?clean(mean(cores)*100):null};
}
const rows=[];
const raw=[...a.rows,...b.rows];
function compare(original,rewrite,music,expanded,controlCenter=false){
 const Electron=summary(original,'Electron',music,expanded),Rust=summary(rewrite,'Rust',music,expanded);
 const reduction=key=>clean(100*(1-Rust[key].mean/Electron[key].mean));
 const row={music,expanded,controlCenter,Electron,Rust,residentReductionPercent:reduction('workingSet'),commitReductionPercent:reduction('commit')};
 rows.push(row);
 console.log(JSON.stringify([music,expanded,controlCenter,Electron.workingSet.mean,Rust.workingSet.mean,row.residentReductionPercent,Electron.commit.mean,Rust.commit.mean,row.commitReductionPercent,Electron.workingSet.median,Rust.workingSet.median]));
}
for(const music of [false,true])for(const expanded of [false,true])compare(a,b,music,expanded);
if(controlFile){
 const control=await parse(controlFile);
 for(const k of ['rounds','seconds','configSha256','sourceConfigSha256','hashes','helperId','widgets','imageCounts','warmupMs','settleMs','isolatedMailAndClipboard']){
   assert.deepEqual(control.metadata[k],b.metadata[k],k);
 }
 assert.ok(control.metadata.controlOnly&&control.rows.length===6&&control.rows.every(r=>r.controlCenter===true));
 compare(control,control,false,false,true);
 raw.push(...control.rows);
}
const metadata={...b.metadata};delete metadata.helperId;
await writeFile(destination,JSON.stringify({metadata,rows,raw},null,2));
