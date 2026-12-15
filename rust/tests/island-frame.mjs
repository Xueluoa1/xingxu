import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import path from 'node:path';
import {runBoth,until} from './widget-parity-runner.mjs';

process.env.XINGXU_PARITY_ENGINE='Rust';
await runBoth({name:'刘海连续轮廓与外观同步',prepare({cfg}){
  cfg.on.island=true;
  Object.assign(cfg.island,{tutorialDone:true,clipboardEnabled:false,mailboxes:[],music:false,autoCycle:false,
    form:'notch',style:'glow',preset:'classic',op:79,edge:'top',compact:'system',trigger:'click',fullscreen:'show'});
},async check({page,configFile}){
  const island=await page('island'),cc=await page('cc');
  const render=async (key,val)=>{
    const pair=JSON.stringify([key,val]);
    assert.ok(await cc.evaluate('xx.islandConfig(...'+pair+')'));
    await until(async()=>await island.evaluate('S.island['+JSON.stringify(key)+']==='+JSON.stringify(val)+'&&!motionFrame'),'状态未同步 '+pair);
    assert.equal(JSON.parse(await readFile(configFile,'utf8')).island[key],val);
  };
  await island.evaluate("document.body.style.background='#29435a'");
  let pixels=0;
  const capture=async()=> (await island.send('Page.captureScreenshot',{format:'png'})).data;
  for(const edge of ['top','left','right']){
    await render('edge',edge);
    for(const expanded of [false,true]){
      await island.evaluate('setOpen('+expanded+');true');
      await until(()=>island.evaluate('opened==='+expanded+'&&!motionFrame'),'未完成形态切换');
      const shot=await capture();
      if(process.env.XINGXU_TEST_IMAGES)await writeFile(path.join(process.env.XINGXU_TEST_IMAGES,edge+Number(expanded)+'.png'),Buffer.from(shot,'base64'));
      await island.evaluate("root.style.setProperty('--outline','transparent')");
      const plain=await capture();
      await island.evaluate("root.style.removeProperty('--outline')");
      const stats=await island.evaluate('('+String(async (a,b)=>{
        async function pixels(data){
          const image=new Image();image.src='data:image/png;base64,'+data;await image.decode();
          const c=document.createElement('canvas');c.width=image.width;c.height=image.height;
          const ctx=c.getContext('2d');ctx.drawImage(image,0,0);return ctx.getImageData(0,0,c.width,c.height);
        }
        const [x,y]=await Promise.all([pixels(a),pixels(b)]);
        const svg=document.querySelector('#notchOutline'),p=document.querySelector('#notchPath');
        const r=svg.getBoundingClientRect(),scale=r.width/svg.clientWidth,length=p.getTotalLength();
        let total=0,miss=0,gap=0,worst=0;
        for(let i=2;i<length-1;i++){
          const pt=p.getPointAtLength(i),cx=Math.floor((r.x+pt.x*scale)*x.width/innerWidth),cy=Math.floor((r.y+pt.y*scale)*x.height/innerHeight);
          let hit=false;
          for(let u=Math.max(0,cx-1);u<=Math.min(x.width-1,cx+1);u++)
            for(let v=Math.max(0,cy-1);v<=Math.min(x.height-1,cy+1);v++){
              const offset=4*(v*x.width+u);
              if(Math.abs(x.data[offset]-y.data[offset])>=2)hit=true;
            }
          total++;if(hit)gap=0;else{miss++;worst=Math.max(worst,++gap);}
        }
        return {total,miss,worst,d:p.getAttribute('d'),edge:root.dataset.edge,state:root.dataset.state,stroke:getComputedStyle(svg.lastElementChild).stroke};
      })+')('+JSON.stringify(shot)+','+JSON.stringify(plain)+')');
      assert.ok(stats.total>200&&stats.worst<=2&&stats.miss<stats.total*.02,JSON.stringify(stats));
      pixels+=stats.total;
    }
    await island.evaluate('setOpen(false);true');
    await until(()=>island.evaluate('!motionFrame'),'未收起');
  }
  await render('edge','top');
  for(const z of [85,125,100])await render('scale',z);
  for(const form of ['split','strip','capsule','notch']){
    await render('form',form);
    assert.equal(await island.evaluate("getComputedStyle(document.querySelector('#surface')).clipPath!=='none'"),form==='notch');
  }
  await island.evaluate('setOpen(true);true');
  for(const style of ['pixel','terminal','vinyl','workbench','glow']){
    await render('style',style);
    assert.ok(await island.evaluate("opened&&root.dataset.style===S.island.style&&!drawer.hidden"));
  }
  return {pixelSamples:pixels,edges:3,states:2,forms:4,styles:5,scaleChanges:3};
}});
