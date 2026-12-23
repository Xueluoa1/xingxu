import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {runInNewContext} from 'node:vm';

// Exercise the real WebView header, with no devices, timers or IPC required.
const src=await readFile(new URL('../assets/ui/island-ui.js',import.meta.url),'utf8');
function section(from,to){
  const start=src.indexOf(from),end=src.indexOf(to,start);
  assert.ok(start>=0&&end>start,from);
  return src.slice(start,end);
}
const fields={},peripherals={threshold:20,devices:[]};
const ctx={
  live:{peripherals},LIVE:{media:{thumbUrl:'cover',playing:true}},
  S:{island:{style:'pixel',stickerGlobal:true,sticker:'pet'}},
  esc:s=>s.replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;'),
  $:id=>fields[id]??={removeAttribute(){},classList:{toggle(){}}},
  syncPixelPet(){}
};
runInNewContext([
  section('const deviceGlyph=','const selected='),
  section('function html(','function ring('),
  section('function batteryHead(','function noticeView('),
  section('function updateHead(','function music(')
].join('\n'),ctx);

const mouse={type:'mouse',name:'<Mouse "1">',pct:70};
const headset={type:'headset',name:'耳机',pct:70};
const gamepad={type:'gamepad',name:'手柄',pct:50};
const keyboard={type:'keyboard',name:'键盘',pct:100,charging:true};
const cached={...mouse,pct:0,stale:true};
function check(devices,expected){
  peripherals.devices=devices;
  for(const side of [false,true]){
    ctx.updateHead('battery',side,'collapsed');
    assert.equal(fields['#badge'].innerHTML,'');
    const html=fields['#first'].innerHTML;
    assert.equal(html.replace(/<[^>]*>/g,''),expected);
    assert.doesNotMatch(html,/<Mouse/);
  }
  return fields['#first'].innerHTML;
}
const trio='\uE96270%\uE7F670%\uE7FC50%';
check([mouse,headset,gamepad],trio);
check([cached,mouse,headset,gamepad,keyboard],trio);
assert.match(check([cached,headset,{...gamepad,stale:true},keyboard],'\uE962上次 0%\uE7F670%\uE765100%'),/#34d399/);
assert.match(check([{...mouse,pct:0}],'\uE9620%'),/#f87171/);
check([{...gamepad,type:'other'}],'\uE77250%');
check([{...mouse,presence:'disconnected'},...[null,-1,NaN,10.5,101,'42'].map(pct=>({...mouse,pct}))],'暂无电量');
check([{...mouse,pct:64,stale:true}],'\uE962上次 64%');
assert.equal(ctx.lowDevices().length,0);
console.log('WebView 外设电量横排、侧边、缓存与实时优先级通过');
