const LyricTimeline=(()=>{
  const credits=/^(作词|作曲|编曲|词|曲|制作人?|监制|混音|母带|和声|录音|吉他|贝斯|鼓|键盘|弦乐|出品|发行|OP|SP|Lyrics?|Composer|Arranger|Producer)\s*[:：]/i;
  const stamp=(m,s)=>Number(m)*60+Number(s);
  function rows(text){
    const result=[];
    for(const line of String(text||'').split(/\r?\n/)){
      const y=line.match(/^\s*\[(\d+),(\d+)\](.*)$/);
      if(y){
        const words=Array.from(y[3].matchAll(/\((\d+),(\d+)(?:,\d+)?\)([^()]*)/g),m=>({t:+m[1]/1000,d:+m[2]/1000,w:m[3]}));
        result.push({t:+y[1]/1000,dur:+y[2]/1000,x:words.map(v=>v.w).join('')||y[3],words});continue;
      }
      const plain=line.replace(/\[[^\]]*\]/g,'').trim();
      const parts=Array.from(plain.matchAll(/<(\d+):(\d+(?:\.\d+)?)>([^<]*)/g));
      const words=parts.map((v,i)=>({t:stamp(v[1],v[2]),d:i+1<parts.length?stamp(parts[i+1][1],parts[i+1][2])-stamp(v[1],v[2]):0,w:v[3]})).filter(w=>w.w);
      for(const m of line.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g))result.push({t:stamp(m[1],m[2]),x:plain.replace(/<\d+:\d+(?:\.\d+)?>/g,''),words:words.map(w=>({...w}))});
    }
    return result.filter(r=>r.x.trim()&&!credits.test(r.x.trim())).sort((a,b)=>a.t-b.t);
  }
  function parse(text,translation){
    const out=[];
    for(const r of rows(text)){
      const prev=out.at(-1);
      if(prev&&prev.t===r.t){if(prev.x!==r.x&&!prev.tr)prev.tr=r.x;continue;}
      out.push({...r,tr:''});
    }
    let j=0;
    for(const tr of rows(translation)){
      while(j+1<out.length&&Math.abs(out[j+1].t-tr.t)<Math.abs(out[j].t-tr.t))j++;
      if(out[j]&&Math.abs(out[j].t-tr.t)<=.65&&out[j].x!==tr.x)out[j].tr=tr.x;
    }
    for(let i=0;i<out.length;i++){
      const r=out[i];r.dur||=Math.max(.1,(out[i+1]?.t??r.t+4)-r.t);
      const last=r.words.at(-1);if(last&&!last.d)last.d=Math.max(.1,r.t+r.dur-last.t);
    }
    return out;
  }
  return {parse};
})();
if(typeof module!=='undefined')module.exports=LyricTimeline;
