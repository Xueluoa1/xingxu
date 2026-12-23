// Runs only on a selected provider's page. No page text, links or account data leave here.
(spec => {
  if (window !== top || location.href !== spec.url || !document.body) return null;
  const read = (el) => {
    if (!el || el.closest('input,textarea,select,[contenteditable],form,[hidden],[aria-hidden="true"]') ||
        !el.getClientRects().length || el.childElementCount > 4) return null;
    const text = el.innerText?.trim().replace(/,/g,'');
    if (!text || text.length > 45) return null;
    const parts = /^(?:(used|remaining|left|已用|已使用|剩余|可用)\s*[:：]?\s*)?(\d{1,10}(?:\.\d{1,4})?)\s*(%|％|credits?|积分|点|ACUs?)?\s*(used|left|remaining|已用|已使用|剩余|可用)?$/i.exec(text);
    if (!parts) return null;
    const n=+parts[2], pct=/[%％]/.test(parts[3]||''), label=(parts[1]||parts[4]||'').toLowerCase();
    if (pct !== (spec.mode!=='credits') || (pct && n>100)) return null;
    if (label && /^(used|已用|已使用)$/.test(label) !== (spec.mode==='used')) return null;
    const trail=[];
    let shape=text.replace(parts[2],'#');
    for (let node=el;node!==document.body;node=node.parentElement) {
      if(!node?.parentElement||trail.length>=48)return null;
      trail.unshift(Array.prototype.indexOf.call(node.parentElement.children,node));
      shape+='|'+node.tagName+':'+node.childElementCount;
    }
    // Structural check only. A changed widget is safer to reselect than to guess.
    let sig=0;
    for (const ch of shape) sig=(Math.imul(31,sig)+ch.charCodeAt(0))>>>0;
    return {trail,sig,n};
  };
  if(spec.trail) {
    const el=spec.trail.reduce((node,i)=>node?.children[i],document.body);
    const result=read(el);
    return result?.sig===spec.sig?result:null;
  }
  if(!window.__xingxuQuotaPicker){
    const picker=window.__xingxuQuotaPicker={};
    window.addEventListener('click',event=>{
      if(!event.isTrusted||!event.altKey)return;
      event.preventDefault();event.stopImmediatePropagation();
      let el=event.target;
      for(let i=0;i<3&&el;i++,el=el.parentElement){
        const result=read(el);
        if(result){picker.result=result;return}
      }
      picker.result={mismatch:true};
    },true);
  }
  const result=window.__xingxuQuotaPicker.result;
  window.__xingxuQuotaPicker.result=null;
  return result||null;
})
