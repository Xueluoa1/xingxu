const CoverColor=(()=>{
  const rgb=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16));
  const hex=v=>'#'+v.map(n=>Math.round(n).toString(16).padStart(2,'0')).join('');
  function luminance(v){
    const [r,g,b]=v.map(c=>{c/=255;return c<=.04045?c/12.92:((c+.055)/1.055)**2.4;});return .2126*r+.7152*g+.0722*b;
  }
  function ratio(a,b){const l=luminance(a),k=luminance(b);return (Math.max(l,k)+.05)/(Math.min(l,k)+.05);}
  function seed(bytes){
    const bins=Array.from({length:24},()=>({score:0,sum:[0,0,0]}));
    for(let i=0;i<bytes.length;i+=4){
      if(bytes[i+3]<200)continue;
      const [r,g,b]=bytes.subarray(i,i+3),hi=Math.max(r,g,b),lo=Math.min(r,g,b),c=hi-lo,l=(hi+lo)/510;
      if(l<.1||l>.94||c<20||c/hi<.13)continue;
      const h=hi===r?(g-b)/c:hi===g?2+(b-r)/c:4+(r-g)/c;
      const bin=bins[(Math.round(h*4)+24)%24],weight=c/255;
      bin.score+=weight;[r,g,b].forEach((v,j)=>bin.sum[j]+=v*weight);
    }
    const best=bins.reduce((a,b)=>a.score>=b.score?a:b);return best.score?hex(best.sum.map(v=>v/best.score)):null;
  }
  function ink(ac){return ratio(rgb(ac),rgb('#161310'))>=ratio(rgb(ac),[255,255,255])?'#161310':'#ffffff';}
  function palette(seed,bg){
    if(!seed)return null;
    const source=rgb(seed),base=rgb(bg),end=luminance(base)>.179?0:255;
    for(let i=0;i<=255;i++){
      const ac=hex(source.map(c=>c+(end-c)*i/255)),on=ink(ac);
      if(ratio(rgb(ac),base)>=4.5&&ratio(rgb(ac),rgb(on))>=4.5)return {ac,on};
    }
    return null;
  }
  function sample(url){
    if(!url||!url.startsWith('http://xingxu.localhost/image/'))return Promise.resolve(null);
    // The main process shares the pending sample across all interested windows.
    return new Promise(resolve=>{const img=new Image();
      img.onerror=()=>resolve(null);
      img.onload=()=>{const canvas=document.createElement('canvas');canvas.width=canvas.height=48;
        try{const ctx=canvas.getContext('2d',{willReadFrequently:true});ctx.drawImage(img,0,0,48,48);resolve(seed(ctx.getImageData(0,0,48,48).data));}
        catch{resolve(null);}finally{canvas.width=canvas.height=0;}
      };img.src=url;
    });
  }
  return {seed,ratio,rgb,palette,sample,ink};
})();
if(typeof module!=='undefined')module.exports=CoverColor;
