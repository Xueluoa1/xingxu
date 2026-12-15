const stickerNames={none:'无贴纸',cat:'奶牛猫',nyan:'彩虹飞猫',pudding:'布丁猫',ghost:'赛博脉冲灵'};
function stickerArt(id,custom=[]){
  if(!id||id==='none')return '';
  const item=custom.find(x=>x.id===id);
  if(item)return '<img class="sticker-art" draggable="false" alt="" src="'+esc(item.src)+'">';
  const cat='<path fill="#faf4e4" d="M5 7V2h3v3h8V2h3v5h2v11h-3v3H6v-3H3V7z"/><path fill="#323743" d="M5 3h3v4h3v5H5zm11 3h3v3h-3z"/><path fill="#ffaaa9" d="M11 14h3v2h-3z"/>';
  const images={
    cat:cat+'<path fill="#303644" d="M7 12h2v2H7zm9 0h2v2h-2zM3 15h4v1H3zm15 0h4v1h-4z"/>',
    nyan:'<path fill="#ff6e87" d="M0 9h14v3H0z"/><path fill="#ffd768" d="M0 12h14v3H0z"/><path fill="#65e9cc" d="M0 15h14v3H0z"/><path fill="#edbc80" d="M7 6h11v12H7z"/><path fill="#f195b0" d="M9 8h8v8H9z"/><path fill="#bfc8df" d="M15 8V5h2v3h3V5h2v4h2v7h-9z"/><path d="M17 11h1v2h-1zm4 0h1v2h-1z"/>',
    pudding:'<path fill="#fff0bb" d="M2 18h20v3H2z"/><path fill="#ffcf69" d="M5 10h2V6h10v4h2v5h2v4H3v-4h2z"/><path fill="#b97141" d="M7 6V3h2v2h6V3h2v6h-4v2h-2V9H7z"/><path fill="#633c31" d="M7 12h2v2H7zm8 0h2v2h-2zm-4 3h2v1h-2z"/>',
    ghost:'<path fill="#98f9f2" d="M3 21V9h2V5h3V3h8v2h3v4h2v12h-3v-2h-3v2h-3v-2H9v2H6v-2H5v2z"/><path fill="#2d244e" d="M6 9h12v5H6z"/><path fill="#ed80fc" d="M8 10h2v3H8zm6 0h2v3h-2z"/>'
  };
  return images[id]?'<svg class="sticker-art" viewBox="0 0 24 24" aria-hidden="true" shape-rendering="crispEdges">'+images[id]+'</svg>':'';
}
