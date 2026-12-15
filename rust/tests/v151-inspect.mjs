import {runBoth} from './widget-parity-runner.mjs';
import assert from 'node:assert/strict';
process.env.XINGXU_PARITY_ENGINE='Rust';
await runBoth({name:'v151-installed',async check({desk,cfg,page}){
  const pages=[desk];
  if(cfg.widgets.some(w=>w.top||(w.type==='lyrics'&&cfg.ly.top)))pages.push(await page('deskTop'));
  const ids=[];let fullyVisible=0,decodedWidgetImages=0;
  for(const p of pages){
    const v=await p.evaluate('(async()=>{const widgets=[...document.querySelectorAll("#layer>.wg")],images=widgets.flatMap(w=>[...w.querySelectorAll(":scope>.wimg")]);for(const e of images){const img=new Image();img.src=JSON.parse(e.style.backgroundImage.slice(4,-1));await img.decode()}const inside=widgets.filter(w=>{const r=w.getBoundingClientRect();return r.width>0&&r.height>0&&r.left>=-.1&&r.top>=-.1&&r.right<=innerWidth+.1&&r.bottom<=innerHeight+.1});return {ids:widgets.map(w=>w.dataset.id),images:images.length,inside:inside.length,version:ENV.version}})()');
    assert.equal(v.version,(process.env.XINGXU_TEST_VERSION||'1.5.1')+' Rust');
    ids.push(...v.ids);fullyVisible+=v.inside;decodedWidgetImages+=v.images;
  }
  assert.deepEqual(ids.sort(),cfg.widgets.map(w=>w.id).sort());
  assert.equal(fullyVisible,15);assert.equal(decodedWidgetImages,6);
  return {visible:ids.length,fullyVisible,decodedWidgetImages};
}});
