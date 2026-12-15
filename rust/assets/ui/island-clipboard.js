let clipData={revision:-1,images:[],texts:[]};
const clipColumns=$('#clipColumns');
function forgetClips(){
  clipData={revision:-1,images:[],texts:[]};
  clipColumns.querySelectorAll('[data-clip-id]').forEach(row=>row.remove());
  delete clipColumns.dataset.revision;
}
function receiveClips(data){
  if(!opened||tab!=='clipboard'||!data||!Array.isArray(data.images)||!Array.isArray(data.texts)||data.revision<clipData.revision)return;
  clipData=data;paintClipboard();
}
X.onClips(receiveClips);
function syncClipRows(parent,items,image){
  const old=new Map(Array.from(parent.children,row=>[row.dataset.clipId,row]));
  items.forEach((item,i)=>{
    let row=old.get(item.id);
    if(!row){
      row=document.createElement('div');row.className=image?'clip-image':'clip-row';row.dataset.clipId=item.id;
      const copy=document.createElement('button'),remove=document.createElement('button');
      copy.type=remove.type='button';copy.className='clip-copy';copy.dataset.copy=item.id;
      if(image){
        const img=document.createElement('img'),caption=document.createElement('small');
        img.alt='';img.draggable=false;img.src=item.url;caption.textContent=item.width+'×'+item.height;
        copy.setAttribute('aria-label','复制图片 '+caption.textContent);copy.append(img,caption);
      }else{
        copy.textContent=item.preview;copy.title=item.text;
      }
      remove.className='clip-remove';remove.dataset.clipDelete=item.id;remove.textContent='×';
      remove.setAttribute('aria-label',image?'移除图片':'移除文字');row.append(copy,remove);
    }
    if(image){row.style.setProperty('--fan-i',i-(items.length-1)/2);row.style.zIndex=items.length-i;}
    if(parent.children[i]!==row)parent.insertBefore(row,parent.children[i]||null);
    old.delete(item.id);
  });
  for(const row of old.values())row.remove();
}
function paintClipboard(){
  const deck=isDeck(),host=deck?$('#deck [data-page="clipboard"]'):$('#clipboard');
  if(clipColumns.parentNode!==host)host.prepend(clipColumns);
  const empty=!clipData.images.length&&!clipData.texts.length;
  (deck?$('#dockLink'):$('#clipClear')).disabled=empty;
  if(clipColumns.dataset.revision===String(clipData.revision))return;
  syncClipRows(clipColumns.querySelector('.clip-fan'),clipData.images.slice(0,4),true);
  syncClipRows(clipColumns.querySelector('.clip-texts'),clipData.texts,false);
  clipColumns.dataset.revision=clipData.revision;
}
async function copyClip(button){
  const result=await X.island('clips-copy',button.dataset.copy).catch(()=>null);
  message(result?.ok?'复制成功 ✓':result?.message||'复制失败');
  if(result?.ok){
    squash(70);button.classList.add('copied');setTimeout(()=>button.classList.remove('copied'),650);
  }
}
