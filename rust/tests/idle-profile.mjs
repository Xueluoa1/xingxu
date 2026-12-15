import assert from 'node:assert/strict';
const read=async p=>Object.fromEntries((await p.send('Performance.getMetrics')).metrics.map(x=>[x.name,x.value]));
export async function observe(pages){
  return Promise.all(pages.map(async p=>{
    await p.send('Performance.enable');
    await p.eval(`(()=>{
      window.idleProfile={mutations:0,targets:{},calls:{},petPositions:new Set(),clockChanges:0};
      const stats=window.idleProfile;
      for(const k of ['render','updateSystem','updateFpsWidgets','report','updateMedia','reportHit','tickProgress','onLine','drawMotion','update','updateClock','onLive']){
        const prev=window[k];if(typeof prev!=='function')continue;
        window[k]=function(...args){
          const label=k==='onLive'?k+'-'+args[0]:k;
          stats.calls[label]=(stats.calls[label]||0)+1;return prev.apply(this,args);
        }
      }
      window.profileObserver=new MutationObserver(records=>{
        stats.mutations+=records.length;
        for(const r of records){
          const e=r.target;
          if(e.classList?.contains('sticker-art')&&r.attributeName==='style')stats.petPositions.add(e.style.transform);
          if(e.dataset?.k==='time'&&r.type==='childList')stats.clockChanges++;
          const key=(e.closest?.('[data-t]')?.dataset.t||'')+'/'+(e.dataset?.k||e.id||e.tagName)+'/'+(r.attributeName||r.type);
          stats.targets[key]=(stats.targets[key]||0)+1;
        }
      });
      window.profileObserver.observe(document.body,{subtree:true,attributes:true,childList:true});
    })()`);
    return await read(p);
  }));
}
export async function observations(pages,start){
  return Object.fromEntries(await Promise.all(pages.map(async (p,i)=>{
    const last=await read(p);
    const info=await p.eval(`(()=>{
      window.profileObserver.disconnect();
      const stats=window.idleProfile;
      const top=Object.entries(stats.targets).sort((a,b)=>b[1]-a[1]).slice(0,10);
      return {visible:!document.hidden&&!LIVE.paused,petPositions:stats.petPositions.size,clockChanges:stats.clockChanges,calls:stats.calls,mutations:stats.mutations,top,animations:[...new Set(document.getAnimations().filter(a=>a.playState==='running').map(a=>a.animationName||a.transitionProperty))]};
    })()`);
    const out={};for(const name of ['TaskDuration','ScriptDuration','RecalcStyleDuration','LayoutDuration','LayoutCount','RecalcStyleCount','ThreadTime','Timestamp'])if(start[i][name]!=null)out[name]=+(last[name]-start[i][name]).toFixed(5);
    return [p.role,{...out,...info}];
  })));
}
export function measure(points){
  const initial=points[0],end=points.at(-1);
  assert.ok(end.clock>initial.clock);
  const byRole={};let core=0,changes=0,helper=0;
  for(let i=1;i<points.length;i++){
    const a=points[i-1].byProcess,b=points[i].byProcess;
    for(const id of new Set([...Object.keys(a),...Object.keys(b)])){
      if(!a[id]||!b[id]||a[id].started!==b[id].started){changes++;continue;}
      const diff=b[id].cpu-a[id].cpu;
      assert.ok(diff>=0);
      const usage=100*diff/(end.clock-initial.clock);
      const role=b[id].role;
      if(role==='helper')helper+=usage;
      else {core+=usage;byRole[role]=(byRole[role]||0)+usage;}
    }
  }
  return {logical:initial.logical,core,helper,machine:core/initial.logical,byRole,changes,seconds:(end.clock-initial.clock)/1e7};
}
