import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {measure} from './idle-profile.mjs';

const [input,before,after,destination]=process.argv.slice(2);
assert.ok(input&&before&&after&&destination,'node tests/summarize-idle.mjs <three versions> <isolation test> <optimized diagnostic> <results>');
const parse=async f=>JSON.parse((await readFile(f,'utf8')).replace(/^\uFEFF/,''));
const batch=await parse(input);
const {metadata,rows}=batch;
const names=['Electron','Baseline','Rust'];
const mean=xs=>xs.reduce((s,x)=>s+x,0)/xs.length;
const rnd=(x,n=3)=>+x.toFixed(n);
const sum=xs=>xs.reduce((s,x)=>s+x,0);
const order=[names,['Baseline','Rust','Electron'],['Rust','Electron','Baseline']].flat();
assert.deepEqual(rows.map(x=>x.engine),order);
assert.ok(metadata.idle&&!metadata.diagnose&&metadata.rounds===3&&metadata.seconds===30);
const versions={'Electron':'Electron v1.5.0','Baseline':'Rust v1.5.1','Rust':'Rust v1.5.2'};
const digests=['target/widget-parity/electron/electron.exe','release/dist/星叙.exe','target/v152/dist/星叙.exe'];
for(const [i,name] of names.entries()){
  const hash=createHash('sha256').update(await readFile(digests[i])).digest('hex');
  assert.equal(hash,metadata.hashes[name]);
}
function matching(dataset){
  for(const key of ['widgets','sourceConfigSha256','configSha256','isolatedMailAndClipboard','imageCounts'])
    assert.deepEqual(dataset.metadata[key],metadata[key]);
  assert.equal(metadata.widgets,15);assert.equal(sum(Object.values(metadata.imageCounts)),6);
}
matching(batch);
const logical=rows[0].cpu.logical;
const detail=rows.map(row=>{
  const cpu=measure(row.points);
  assert.deepEqual(row.cpu,cpu);
  assert.ok(cpu.seconds>=30&&cpu.changes===0&&cpu.logical===logical);
  assert.ok(!row.music&&!row.expanded&&row.mode==='system');
  const points=row.points.map(p=>({t:rnd((p.clock-row.points[0].clock)/1e7),privateWorkingSet:rnd(p.treeMiB+p.helperMiB),commit:rnd(p.committedMiB),helper:rnd(p.helperMiB),cpuTicks:sum(Object.values(p.byProcess).filter(o=>o.role!=='helper').map(o=>o.cpu)),helperTicks:Object.values(p.byProcess).find(o=>o.role==='helper').cpu}));
  assert.ok(Math.abs(mean(points.map(p=>p.privateWorkingSet))-row.resident)<.001);
  assert.ok(Math.abs(mean(points.map(p=>p.commit))-row.commit)<.001);
  return {engine:row.engine,round:row.round,seconds:rnd(cpu.seconds),cpuSingleCore:cpu.core,cpuMachine:cpu.machine,helperCore:cpu.helper,byRole:cpu.byRole,workingSet:row.resident,commit:row.commit,helper:row.helper,points};
});
const reduce=(group,fn,n)=>rnd(mean(group.map(fn)),n);
const summary={};
for(const engine of names){
  const group=detail.filter(r=>r.engine===engine);
  assert.deepEqual(group.map(r=>r.round),[1,2,3]);
  const avg={};
  for(const k of ['cpuSingleCore','cpuMachine','workingSet','commit','helper','helperCore'])avg[k]=reduce(group,r=>r[k],4);
  avg.cpuMachineWithHelper=rnd((avg.cpuSingleCore+avg.helperCore)/logical,4);
  avg.byRole=Object.fromEntries([...new Set(group.flatMap(r=>Object.keys(r.byRole)))].map(k=>[k,reduce(group,r=>r.byRole[k]||0,4)]));
  for(const k of ['cpuSingleCore','workingSet','commit']){
    const sorted=group.map(r=>r[k]).sort((a,b)=>a-b);
    avg[k+'Median']=rnd(sorted[1]);
  }
  avg.maxObservedWorkingSet=rnd(Math.max(...group.flatMap(r=>r.points.map(p=>p.privateWorkingSet))));
  summary[engine]=avg;
}
const reductionPercent={};
for(const engine of names.slice(0,2)){
  reductionPercent[engine]=Object.fromEntries(['cpuSingleCore','workingSet','commit'].map(k=>[k,rnd((1-summary.Rust[k]/summary[engine][k])*100,1)]));
}
const isolation=await parse(before),candidate=await parse(after);
for(const data of [isolation,candidate]){matching(data);assert.ok(data.metadata.diagnose);}
assert.equal(isolation.metadata.hashes.Rust,metadata.hashes.Baseline);
assert.equal(candidate.metadata.hashes.Rust,metadata.hashes.Rust);
assert.deepEqual(isolation.rows.map(r=>r.suppressed),['none','width','sticker','both']);
assert.equal(candidate.rows.length,1);
const diag=candidate.rows[0].diag;
assert.ok(diag.desk.calls['onLive-sys']>=12&&diag.island.calls['onLive-sys']>=12);
assert.ok(diag.island.visible&&diag.desk.visible);
assert.ok(diag.island.petPositions>=3);
const diagnostic=[...isolation.rows,...candidate.rows].map(r=>{
  const {desk,island,bar}=r.diag;
  return {suppressed:r.suppressed||'optimized',seconds:desk.Timestamp,petPositions:island.petPositions,clockChanges:desk.clockChanges,layoutCount:desk.LayoutCount,layoutPerSecond:rnd(desk.LayoutCount/desk.Timestamp),mediaNotifications:desk.calls['onLive-media']||0,systemNotifications:desk.calls['onLive-sys']||0,desktopChanges:desk.mutations,islandChanges:island.mutations,islandRenders:island.calls.render||0,barChanges:bar.mutations,cpuSingleCore:r.cpu.changes?null:rnd(r.cpu.core),processChanges:r.cpu.changes};
});
const info={...metadata};delete info.helperId;
const result={metadata:info,logical,versions,summary,reductionPercent,diagnostic,detail};
await writeFile(destination,JSON.stringify(result,null,2)+'\n');
console.log(JSON.stringify({summary,reductionPercent,diagnostic},null,2));
