import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {measure} from './idle-profile.mjs';

const [mainFile,ccFile,liveFile,installed,output]=process.argv.slice(2);
assert.ok(output,'node tests/summarize-installed.mjs <normal> <control center> <live markers> <installed exe> <output>');
const text=async path=>(await readFile(path,'utf8')).replace(/^\uFEFF/,'');
const parse=async path=>JSON.parse(await text(path));
const hash=async path=>createHash('sha256').update(await readFile(path)).digest('hex');
const main=await parse(mainFile),cc=await parse(ccFile);
const manifest=await parse('release/v1.5.2/v1.5.2-SHA256.json');
assert.equal(manifest.hostSha256.toLowerCase(),await hash(installed));
assert.equal(main.metadata.hashes.Rust,await hash(installed));
assert.equal(main.metadata.hashes.Electron,await hash('target/widget-parity/electron/electron.exe'));
for(const k of ['rounds','seconds','warmupMs','settleMs','installedCheck','hashes','helperId','sourceConfigSha256','configSha256','widgets','imageCounts','isolatedMailAndClipboard']){
  assert.deepEqual(cc.metadata[k],main.metadata[k],k);
}
assert.ok(main.metadata.installedCheck&&main.metadata.isolatedMailAndClipboard&&cc.metadata.controlOnly&&!main.metadata.controlOnly);
assert.equal(main.metadata.rounds,3);
assert.equal(main.metadata.widgets,15);
assert.equal(Object.values(main.metadata.imageCounts).reduce((a,b)=>a+b,0),6);
assert.equal(main.rows.length,24);assert.equal(cc.rows.length,6);
const logical=main.rows[0].cpu.logical;
const round=(value,n=3)=>Number(value.toFixed(n));
const mean=(rows,fn)=>rows.reduce((n,p)=>n+fn(p),0)/rows.length;
const scenarios=[
  ['idle',false,false,false],['expanded',false,true,false],
  ['music',true,false,false],['musicExpanded',true,true,false],
  ['controlCenter',false,false,true]
];
const metrics={},rounds=[];
for(const [scenario,music,expanded,controlCenter] of scenarios){
  const results={};
  for(const engine of ['Electron','Rust']){
    const data=(controlCenter?cc:main).rows.filter(r=>r.engine===engine&&r.music===music&&r.expanded===expanded&&!!r.controlCenter===controlCenter);
    assert.deepEqual(data.map(r=>r.round).sort(),[1,2,3]);
    const rows=data.map(r=>{
      const cpu=measure(r.points);
      assert.deepEqual(cpu,r.cpu);
      assert.equal(cpu.logical,logical);
      assert.ok(cpu.changes===0&&cpu.seconds>=main.metadata.seconds);
      if(music)assert.ok(r.cover&&r.lyricLines===80&&r.positionDelta>=main.metadata.seconds/2&&(!expanded||r.coverDecoded));
      const points=r.points.map(p=>({elapsed:round((p.clock-r.points[0].clock)/1e7),cpuTicks:Object.values(p.byProcess).reduce((n,o)=>n+(o.role==='helper'?0:o.cpu),0),helperTicks:p.byProcess[main.metadata.helperId].cpu,processes:p.processes,workingSetMiB:round(p.treeMiB+p.helperMiB),commitMiB:round(p.committedMiB)}));
      const item={engine,scenario,round:r.round,seconds:round(cpu.seconds),cpuPercent:round(cpu.machine,5),singleCorePercent:round(cpu.core,5),helperPercent:round(cpu.helper/logical,5),workingSetMiB:round(r.resident),commitMiB:round(r.commit),helperMiB:round(r.helper),mode:r.mode,points};
      assert.ok(Math.abs(mean(points,p=>p.workingSetMiB)-r.resident)<.001);
      assert.ok(Math.abs(mean(points,p=>p.commitMiB)-r.commit)<.001);
      if(music)item.playback={advance:round(r.positionDelta),lyrics:r.lyricLines,cover:r.cover,expandedCoverDecoded:expanded?r.coverDecoded:undefined};
      rounds.push(item);
      return item;
    });
    const m={};
    for(const key of ['cpuPercent','singleCorePercent','helperPercent','workingSetMiB','commitMiB','helperMiB'])
      m[key]=round(mean(rows,r=>r[key]),key.includes('Percent')?6:4);
    m.cpuRange=rows.map(r=>round(r.cpuPercent,4));
    m.workingSetRounds=rows.map(r=>round(r.workingSetMiB,1));
    results[engine]=m;
  }
  for(const k of ['cpuPercent','workingSetMiB','commitMiB'])
    results[k+'Reduction']=round(100*(1-results.Rust[k]/results.Electron[k]),1);
  metrics[scenario]=results;
}
const live=(await text(liveFile)).trim().split(/\r?\n/).map(line=>JSON.parse(line));
assert.ok(live.length>2);
const start=live[0].clock;
const end=live.at(-1).clock;
const uptime=(end-start)/1e7;
assert.ok(uptime>=900);
const hostId=Object.keys(live[0].byProcess).find(k=>live[0].byProcess[k].role==='host');
const medId=Object.keys(live[0].byProcess).find(k=>live[0].byProcess[k].role==='media');
assert.ok(hostId&&medId);
const alive=live.every(p=>p.byProcess[hostId]?.role==='host'&&p.byProcess[medId]?.role==='media'&&p.byProcess[main.metadata.helperId]?.role==='helper');
const samples=live.map(p=>({seconds:round((p.clock-start)/1e7),processes:p.processes,workingSetMiB:round(p.treeMiB+p.helperMiB),helperMiB:round(p.helperMiB),commitMiB:round(p.committedMiB)}));
const summary=points=>{
 const stats={};
 for(const k of ['workingSetMiB','commitMiB','processes']){
    const v=points.map(p=>p[k]);
    stats[k]={min:round(Math.min(...v),1),max:round(Math.max(...v),1),mean:round(mean(v,x=>x),1)};
 }
 return stats;
};
const liveObservation={alive,seconds:round(uptime),count:live.length,largestGapSeconds:round(Math.max(...samples.slice(1).map((p,i)=>p.seconds-samples[i].seconds))),overall:summary(samples),firstMinute:summary(samples.filter(p=>p.seconds<60)),lastMinute:summary(samples.filter(p=>p.seconds>=uptime-60)),samples};
const segments=live.slice(1).map((p,i)=>{
  const before=live[i].byProcess,after=p.byProcess;
  const same=Object.keys(before).length===Object.keys(after).length&&Object.keys(before).every(id=>after[id]&&after[id].cpu>=before[id].cpu);
  if(!same)return null;
  const ticks=Object.keys(before).reduce((a,id)=>a+after[id].cpu-before[id].cpu,0);
  return {duration:p.clock-live[i].clock,ticks};
}).filter(Boolean);
liveObservation.cpuStableSeconds=round(segments.reduce((v,s)=>v+s.duration,0)/1e7,2);
liveObservation.cpuMachineEstimate=segments.length?round(segments.reduce((v,s)=>v+s.ticks,0)*100/(liveObservation.cpuStableSeconds*1e7*logical),4):null;
liveObservation.excludedIntervals=live.length-1-segments.length;
const atEndpoint=(p,role)=>round(Object.values(p.byProcess).filter(o=>o.role===role).reduce((sum,o)=>sum+o.ws,0),2);
liveObservation.endpointWorkingSetMiB=Object.fromEntries(['host','media','renderer','gpu-process','helper'].map(role=>[role,[atEndpoint(live[0],role),atEndpoint(live.at(-1),role)]]));
const info={...main.metadata,logical,version:manifest.version};delete info.helperId;
const report={info,metrics,liveObservation,rounds};
await writeFile(output,JSON.stringify(report,null,2)+'\n');
for(const [k,m] of Object.entries(metrics))console.log(k,m.Electron.cpuPercent,m.Rust.cpuPercent,m.Electron.workingSetMiB,m.Rust.workingSetMiB,m.Rust.commitMiB);
delete liveObservation.samples;
console.log(JSON.stringify(liveObservation));
