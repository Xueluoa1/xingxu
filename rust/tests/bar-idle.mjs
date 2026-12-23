import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import vm from 'node:vm';

const js=readFileSync(new URL('../assets/ui/bar.js',import.meta.url),'utf8');
const pending=new Map(),listeners=new Map(),elements=new Map();
let next=0;
const document={
  hidden:false,body:{classList:{toggle(){}}},
  addEventListener(k,fn){listeners.set(k,fn)},
  querySelector(sel){return elements.get(sel)?.[0]},
  querySelectorAll(sel){return elements.get(sel)||[]}
};
const globals={
  document,window:{}, X:{onState(){}}, S:{on:{tbw:false},todos:[]},ENV:{},
  LIVE:{media:null,lines:[],paused:false,sys:{cpu:0,mem:0}},
  $:()=>({style:{}}),requestAnimationFrame(){},pad:n=>String(n).padStart(2,'0'),
  WK:[],setTimeout(fn,ms){pending.set(++next,{fn,ms});return next},
  clearTimeout(id){pending.delete(id)}
};
vm.runInNewContext(js,globals);
assert.equal(pending.size,0);
elements.set('[data-k=twtime]',[{}]);
elements.set('[data-k=cpu]',[{},{}]);
const emit=globals.window.onLive;
emit('pause');
assert.equal(pending.size,1);
const clock=[...pending.values()][0];
assert(clock.ms>0&&clock.ms<=60000);
assert.match(document.querySelector('[data-k=twtime]').textContent,/^\d\d:\d\d$/);
globals.LIVE.sys.cpu=33;
emit('sys');
assert.deepEqual(document.querySelectorAll('[data-k=cpu]').map(x=>x.textContent),['33%','33%']);
assert.equal([...pending.values()][0],clock);
elements.set('.bars',[{children:[]}]);
globals.LIVE.media={playing:true};
for(let i=0;i<10;i++)emit('media');
assert.equal(pending.size,2);
assert([...pending.values()].some(x=>x.ms===100));
globals.LIVE.media.playing=false;
emit('media');
assert.equal(pending.size,1);
document.hidden=true;
listeners.get('visibilitychange')();
assert.equal(pending.size,0);
document.hidden=false;
elements.delete('[data-k=twtime]');
elements.set('[data-k=twdate]',[{}]);
listeners.get('visibilitychange')();
assert.equal(pending.size,1);
assert([...pending.values()][0].ms>0);
globals.LIVE.paused=true;
emit('pause');
assert.equal(pending.size,0);
console.log('Bar time, date, duplicate system widgets, playback and suspension passed');
