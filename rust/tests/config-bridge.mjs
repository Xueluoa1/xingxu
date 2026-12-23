// Exercise the actual bridge with a synchronous mock, no WebView or user profile.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import vm from 'node:vm';
const read=p=>readFileSync(new URL('../assets/'+p,import.meta.url),'utf8');
const js=read('bridge.js').replace('__BOOT__','initial')
    .replace('__SOLAR__',()=>read('ui/solar.js'))
    .replace('__WEATHER__',()=>read('weather.js').replace("const {solarDay}=require('./ui/solar');",""));
const state=JSON.parse(read('defaults.json'));
state.todos=[{id:'x',t:'a'.repeat(24*1024*1024)}];
const messages=[];
let deliver,accept=true;
const win={chrome:{webview:{addEventListener(_,fn){deliver=fn}}},ipc:{postMessage(raw){
    assert.ok(Buffer.byteLength(raw)<=48*1024*1024);
    const msg=JSON.parse(raw);
    messages.push(msg);
    if(msg.id)deliver({data:['reply',[msg.id,accept]]});
}}};
win.top=win;
vm.runInNewContext(js,{window:win,document:{addEventListener(){}},location:{origin:'https://xingxu.localhost'},
    initial:{role:'cc',state,env:{},smoke:false},structuredClone,TextEncoder,setTimeout,clearTimeout});
const saved={...state,preset:'mono'};
assert.equal(await win.xx.setState(saved),true);
assert.deepEqual(messages[0].args,[{preset:'mono'},false,{preset:state.preset}]);
assert.equal(win.xx.getState().preset,'mono');
assert.equal(await win.xx.setState({...saved,todos:[{id:'x',t:'中'.repeat(9*1024*1024)}]}),false);
assert.equal(messages.at(-1).cmd,'syncState');
assert.equal(win.xx.getState().todos[0].t.length,24*1024*1024);
accept=false;
assert.equal(await win.xx.setState({...saved,preset:'dark'}),false);
assert.equal(win.xx.getState().preset,'mono');
console.log('config bridge: sparse update, byte limit, rollback passed');
