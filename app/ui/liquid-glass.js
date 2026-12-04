// Each desktop layer shares one WebGL context. The island draws directly into its surface.
const LiquidGlass=(()=>{
  const targets=new Map();let gl,program,texture,uniforms,img,url='',observer,failed=false;
  const vertex=`#version 300 es
  void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0.,1.);}`;
  const fragment=`#version 300 es
  precision highp float;
  uniform sampler2D wall;
  uniform vec2 pixels,box,origin,screenSize,imageSize,dock;
  uniform float radius;
  uniform vec3 dye;
  out vec4 color;
  void main(){
    vec2 pos=vec2(gl_FragCoord.x,pixels.y-gl_FragCoord.y)*box/pixels;
    float r=clamp(radius,1.,min(box.x,box.y)*.5);
    // Extend the lens past its docked edge so only exposed edges refract and catch light.
    vec2 extension=dock*(r+80.);
    vec2 p=pos-(box+extension)*.5,q=abs(p)-(box+abs(extension))*.5+r;
    float sd=length(max(q,0.))+min(max(q.x,q.y),0.)-r;
    vec2 outward=length(max(q,0.))>.001?normalize(max(q,0.))*sign(p):
      (q.x>q.y?vec2(sign(p.x),0.):vec2(0.,sign(p.y)));
    float edge=exp(-max(0.,-sd)*.105);
    vec2 size=imageSize*max(screenSize.x/imageSize.x,screenSize.y/imageSize.y);
    vec2 uv=(origin+pos+(size-screenSize)*.5)/size;
    vec2 bend=outward*edge*14./size;
    vec3 c=vec3(texture(wall,uv-bend*1.12).r,texture(wall,uv-bend).g,texture(wall,uv-bend*.86).b);
    vec2 blur=vec2(2.)/size;
    c=mix(c,.5*(texture(wall,uv-bend+blur).rgb+texture(wall,uv-bend-blur).rgb),edge*.43);
    c=mix(c*.64,dye,.09)+vec3(.7,.84,1.)*pow(edge,5.)*(.2+.35*max(0.,dot(outward,normalize(vec2(-.4,-1.)))));
    color=vec4(c,1.-smoothstep(-1.,0.,sd));
  }`;
  function dispose(){
    observer?.disconnect();observer=null;
    if(gl){gl.deleteProgram(program);gl.deleteTexture(texture);gl.getExtension('WEBGL_lose_context')?.loseContext();}
    gl=program=texture=uniforms=img=null;url='';failed=false;
  }
  function remove(el){
    const entry=targets.get(el);if(!entry)return;
    entry.canvas.remove();targets.delete(el);if(!targets.size)dispose();
  }
  function setup(canvas){
    gl=canvas.getContext('webgl2',{alpha:true,antialias:false,depth:false,stencil:false,premultipliedAlpha:false});
    if(!gl)throw Error('WebGL2 unavailable');
    program=gl.createProgram();
    for(const [type,src] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]){
      const shader=gl.createShader(type);gl.shaderSource(shader,src);gl.compileShader(shader);
      gl.attachShader(program,shader);gl.deleteShader(shader);
    }
    gl.linkProgram(program);if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error('shader link');
    gl.useProgram(program);
    uniforms=Object.fromEntries(['pixels','box','origin','screenSize','imageSize','dock','radius','dye'].map(k=>[k,gl.getUniformLocation(program,k)]));
    texture=gl.createTexture();gl.bindTexture(gl.TEXTURE_2D,texture);
    for(const [p,v] of [[gl.TEXTURE_MIN_FILTER,gl.LINEAR],[gl.TEXTURE_MAG_FILTER,gl.LINEAR],[gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE],[gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE]])gl.texParameteri(gl.TEXTURE_2D,p,v);
  }
  function draw(entry){
    if(!gl||!img||failed||!entry.el.isConnected)return;
    const {canvas,geom:g}=entry,[x,y,w,h,sw,sh,r,ac,scale,edge]=g;
    const pw=Math.max(1,Math.min(3072,Math.round(w*scale))),ph=Math.max(1,Math.min(3072,Math.round(h*scale)));
    const key=JSON.stringify([g,url]);if(entry.key===key)return;
    for(const c of new Set([canvas,gl.canvas])){if(c.width!==pw)c.width=pw;if(c.height!==ph)c.height=ph;}
    gl.viewport(0,0,pw,ph);gl.uniform2f(uniforms.pixels,pw,ph);gl.uniform2f(uniforms.box,w,h);
    gl.uniform2f(uniforms.origin,x,y);gl.uniform2f(uniforms.screenSize,sw,sh);
    gl.uniform2f(uniforms.dock,edge==='left'?-1:edge==='right'?1:0,edge==='top'?-1:0);
    gl.uniform2f(uniforms.imageSize,img.width,img.height);gl.uniform1f(uniforms.radius,r);
    gl.uniform3fv(uniforms.dye,CoverColor.rgb(ac).map(v=>v/255));gl.drawArrays(gl.TRIANGLES,0,3);
    if(gl.canvas!==canvas){const ctx=canvas.getContext('2d');ctx.clearRect(0,0,pw,ph);ctx.drawImage(gl.canvas,0,0);}
    entry.key=key;
  }
  function update(el,src,geom){
    if(!src||!geom||geom[2]<=0||geom[3]<=0){remove(el);return;}
    let entry=targets.get(el);
    if(entry&&!entry.canvas.isConnected&&el.isConnected)el.prepend(entry.canvas);
    if(!entry){
      const canvas=document.createElement('canvas');canvas.className='liquid-surface';canvas.setAttribute('aria-hidden','true');
      el.prepend(canvas);entry={el,canvas};targets.set(el,entry);
      if(!observer){observer=new MutationObserver(()=>{for(const el of targets.keys())if(!el.isConnected)remove(el);});observer.observe(document.body,{subtree:true,childList:true});}
      if(!gl&&!failed){try{setup(X.role==='island'?canvas:document.createElement('canvas'));}catch{failed=true;}}
    }
    entry.geom=geom;
    if(failed)return;
    if(url!==src){url=src;img=null;const next=new Image();
      next.onload=()=>{if(url!==src||!gl)return;try{gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,next);img=next;
        for(const e of targets.values()){e.key=null;draw(e);}
      }catch{failed=true;}};next.src=src;
    }else draw(entry);
  }
  return {update,remove};
})();
