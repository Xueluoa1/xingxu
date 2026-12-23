import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import vm from 'node:vm';

const js=readFileSync(new URL('../assets/ui/desk2.js',import.meta.url),'utf8');
const timers=new Map(), nodes=new Map(), listeners=new Map();
let seq=0,now=0,bars=0;
class Clock extends Date {
  constructor(){super(now)}
  static now(){return now}
}
const ctx=vm.createContext({
  Date:Clock,performance:{now:()=>now},
  LIVE:{paused:false,media:null}, S:{clock:{h24:true,sec:true}},ROLE:'desk',
  ENV:{},devicePixelRatio:1,WK:[],pad:x=>String(x).padStart(2,'0'),
  document:{hidden:false,body:{classList:{toggle(){}}},addEventListener:(k,f)=>listeners.set(k,f)},
  L:{querySelector:s=>s.split(',').map(k=>nodes.get(k)).find(Boolean),
     querySelectorAll:s=>nodes.has(s)?[nodes.get(s)]:[]},
  setTimeout(fn,ms){timers.set(++seq,{fn,ms});return seq},
  clearTimeout(id){timers.delete(id)}
});
vm.runInContext(js,ctx);
const pending=()=>{assert.equal(timers.size,1);return timers.values().next().value};
const fire=()=>{const {fn,ms}=pending();timers.clear();now+=ms;fn()};
ctx.scheduleDesktop();
assert.equal(timers.size,0);
const time={};
nodes.set('[data-k=time]',time);
ctx.scheduleDesktop();
assert.equal(pending().ms,1000);
fire();
assert.match(time.textContent,/:01$/);
ctx.S.clock.sec=false;
ctx.scheduleDesktop();
assert.equal(pending().ms,59000);
ctx.S.clock.sec=true;
nodes.set('.wg[data-t=sys]',{});
ctx.updateSystem=()=>{};
now+=1000;
ctx.onDesktopLive('sys');
assert.match(time.textContent,/:02$/);
assert.equal(pending().ms,1800);
fire();
assert.match(time.textContent,/:03$/);
ctx.document.hidden=true;
listeners.get('visibilitychange')();
assert.equal(timers.size,0);
nodes.clear();
ctx.LIVE.media={playing:true};
nodes.set('.bars',{});
ctx.tickBars=()=>bars++;
ctx.document.hidden=false;
listeners.get('visibilitychange')();
assert.equal(pending().ms,90);
fire();
assert.equal(bars,2);
ctx.LIVE.paused=true;
ctx.scheduleDesktop();
assert.equal(timers.size,0);
ctx.LIVE.paused=false;
ctx.LIVE.media.playing=false;
ctx.scheduleDesktop();
assert.equal(timers.size,0);
console.log('Desktop timers passed');
