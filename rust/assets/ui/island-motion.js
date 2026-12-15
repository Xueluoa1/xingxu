// The same open path clips every background layer and paints its inner stroke.
// The implicit closing edge of the clip sits flush against the display.
function notchPath(edge,w,h,radius){
  const side=edge!=='top',span=side?h:w,depth=side?w:h;
  const a=Math.min(16,depth/2),r=Math.max(0,Math.min(radius,span/2,depth-a));
  const start=16,end=span+16,sweep=edge==='left'?0:1;
  const point=(x,y)=>edge==='top'?[x,y]:[edge==='left'?y:depth-y,x];
  const arc=(rad,s,x,y)=>'A'+rad+','+rad+' 0 0 '+s+' '+point(x,y);
  return 'M'+point(start-a,0)+arc(a,sweep,start,a)+
    'L'+point(start,depth-r)+arc(r,1-sweep,start+r,depth)+
    'L'+point(end-r,depth)+arc(r,1-sweep,end,depth-r)+
    'L'+point(end,a)+arc(a,sweep,end+a,0);
}
function paintNotch(){
  if(root.dataset.form!=='notch')return;
  const px=k=>parseFloat(root.style.getPropertyValue('--'+k));
  const path=$('#notchPath'),d=notchPath(root.dataset.edge,px('w'),px('h'),px('radius'));
  if(path.getAttribute('d')!==d)path.setAttribute('d',d);
}
function hitEnvelope(r){
  const z=S.island.scale/100,pad=S.island.form==='notch'?16*z:0,side=S.island.edge!=='top';
  return [r.x-(side?0:pad),r.y-(side?pad:0),r.width+(side?0:2*pad),r.height+(side?2*pad:0)];
}
function addStripHit(rects){
  const bridge=$('#stripBridge');
  if(bridge.hidden)return;
  const r=bridge.getBoundingClientRect();
  rects.push([r.x,r.y,r.width,r.height]);
}
function reserveHit(v){
  const s=S.island,z=s.scale/100,w=v.w*z,h=v.h*z,gap=v.inset*z;
  const x=s.edge==='top'?(innerWidth-w)/2:s.edge==='left'?gap:innerWidth-gap-w;
  const y=s.edge==='top'?gap:(innerHeight-h)/2;
  const a=hitEnvelope(root.getBoundingClientRect()),b=hitEnvelope({x,y,width:w,height:h});
  const left=Math.min(a[0],b[0]),top=Math.min(a[1],b[1]);
  const rects=[[left,top,Math.max(a[0]+a[2],b[0]+b[2])-left,Math.max(a[1]+a[3],b[1]+b[3])-top]];
  addStripHit(rects);
  if(live.coach){const h=$('#coachHint').getBoundingClientRect();rects.push([h.x,h.y,h.width,h.height]);}
  const key=JSON.stringify(rects);if(lastHit!==key){lastHit=key;X.hit({capture:false,rects});}
}
const pillMotion=new WeakMap();
function movePill(el,target){
  if(!target||!target.offsetWidth)return;
  const left=target.offsetLeft,right=left+target.offsetWidth;
  let p=pillMotion.get(el);
  if(!p){p={a:new SpringAxis(left),b:new SpringAxis(right)};pillMotion.set(el,p);}
  if(p.key===left+'/'+right)return;p.key=left+'/'+right;
  const now=performance.now(),forward=left>=p.a.goal;
  p.a.retarget(left,now,forward ? .94 : .88,forward?24:38);
  p.b.retarget(right,now,forward ? .88 : .94,forward?38:24);
  cancelAnimationFrame(p.frame);
  function draw(t){
    let l=p.a.sample(t)[0],r=p.b.sample(t)[0];
    const done=reduceMotion.matches||Math.abs(l-left)+Math.abs(r-right)<.1;
    if(done){p.a.settle();p.b.settle();l=left;r=right;}
    el.style.left=l+'px';el.style.width=Math.max(2,r-l)+'px';
    if(!done)p.frame=requestAnimationFrame(draw);
  }
  draw(now);
}
const switches=new WeakMap();
function switchContent(el,key,paint){
  let c=switches.get(el);
  if(!c){c={key};switches.set(el,c);paint();return;}
  if(c.key===key){if(!c.wait)paint();return;}
  c.key=key;clearTimeout(c.timer);c.animation?.cancel();
  if(reduceMotion.matches||el.hidden||!el.offsetWidth){c.wait=false;paint();return;}
  c.wait=true;
  const small={opacity:0,filter:'blur(2.5px)',transform:'scale(.97)'};
  c.animation=el.animate([{opacity:1},small],{duration:70,fill:'forwards'});
  c.timer=setTimeout(()=>{
    c.animation.cancel();c.wait=false;if(!el.isConnected||!el.getClientRects().length)return;paint();
    c.animation=el.animate([{...small,transform:root.dataset.edge==='top'?'translateY(-5px)':'translateX('+ (root.dataset.edge==='left'?-6:6)+'px)'},{opacity:1,filter:'none',transform:'none'}],{duration:155,easing:'cubic-bezier(.16,1,.3,1)'});
  },72);
}
function revealPage(){
  const node=$('#deck article:not([hidden])');
  if(!node||reduceMotion.matches)return;
  node.classList.remove('reveal');
  requestAnimationFrame(()=>{if(!node.hidden)node.classList.add('reveal');});
}
function rubber(el,x,vertical=false){
  if(reduceMotion.matches)return;
  el.getAnimations().filter(a=>a.id==='rubber').forEach(a=>a.cancel());
  if(!x){if(el.style.scale){el.animate([{scale:el.style.scale},{scale:'1'}],{id:'rubber',duration:180,easing:'ease-out'});el.style.scale='';}return;}
  const stretch=1+Math.min(.05,Math.log1p(Math.abs(x)/12)*.015);
  el.style.scale=vertical?'1 '+stretch:stretch+' 1';
}
function animatePlay(el,playing){
  if(el._play!==undefined&&el._play!==playing&&!reduceMotion.matches)el.animate([{transform:'rotate(-12deg) scale(.82)'},{transform:'none'}],{duration:170});
  el._play=playing;
}
function installIslandMotion(){
  let seek=null;
  document.addEventListener('pointermove',ev=>{
    if(!seekDrag)return;
    seek=seekDrag.el;const r=seek.getBoundingClientRect();
    rubber(seek,ev.clientX<r.left?ev.clientX-r.left:Math.max(0,ev.clientX-r.right));
  });
  for(const k of ['pointerup','pointercancel','lostpointercapture'])document.addEventListener(k,()=>{if(seek)rubber(seek,0);seek=null;},true);
  X.on('edgeStretch',x=>rubber(root,x,S.island.edge!=='top'));
  const x=new SpringAxis(0),y=new SpringAxis(0);let frame=0;
  function tilt(a,b){
    const el=$('#content'),now=performance.now();
    if(reduceMotion.matches){cancelAnimationFrame(frame);el.style.transform='';return;}
    x.retarget(a,now,.96,34);y.retarget(b,now,.96,34);
    cancelAnimationFrame(frame);
    function draw(t){
      const [u,du]=x.sample(t),[v,dv]=y.sample(t);
      if(Math.abs(u-x.goal)+Math.abs(v-y.goal)<.015&&Math.abs(du)+Math.abs(dv)<.2){
        if(x.goal||y.goal){tilt(0,0);return;}el.style.transform='';frame=0;return;
      }
      const angle=Math.hypot(u,v);el.style.transform=angle?'perspective(720px) rotate3d('+u/angle+','+v/angle+',0,'+Math.min(2,angle)+'deg)':'';
      frame=requestAnimationFrame(draw);
    }
    frame=requestAnimationFrame(draw);
  }
  root.addEventListener('pointermove',e=>{
    if(!opened||dragging||shelfDragging||seekDrag)return;
    const r=root.getBoundingClientRect();tilt(2-4*(e.clientY-r.y)/r.height,4*(e.clientX-r.x)/r.width-2);
  });
  root.addEventListener('pointerleave',()=>{if(frame)tilt(0,0);});
  reduceMotion.addEventListener('change',()=>{if(reduceMotion.matches)tilt(0,0);});
}
