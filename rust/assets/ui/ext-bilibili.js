(()=>{
  const labels={reply:'回复',at:'@我',private:'私信',like:'点赞',system:'系统'};
  const action=(name,id)=>X.extension('bilibili',name,id);
  const avatar=data=>data?.avatar?.startsWith('data:image/jpeg;base64,')?'<img alt="" width="28" height="28" style="border-radius:50%;object-fit:cover" src="'+esc(data.avatar)+'">':'';
  const name=data=>data?.name||('UID '+data?.uid);
  if(typeof ExtUI!=='undefined'){
    async function login(d){
      const pane=d.querySelector('[data-bili-login]');
      const info=pane.querySelector('small'),button=pane.querySelector('button');
      button.disabled=true;
  const remove=pane.querySelector('[data-bili="logout"]');
  if(remove)remove.disabled=true;
      info.textContent='正在向 B 站申请二维码…';
      const qr=await action('qr');
      if(!d.open){if(qr?.ok)action('cancelQr');return}
      if(!qr?.ok){if(remove)remove.disabled=false;info.textContent=qr?.error||'暂时无法登录';button.disabled=false;return}
      const canvas=document.createElement('canvas'),size=qr.size;
      canvas.width=canvas.height=(size+8)*4;
      canvas.style.cssText='display:block;max-width:100%;margin:8px auto;image-rendering:pixelated';
      const g=canvas.getContext('2d');
      g.fillStyle='white';g.fillRect(0,0,canvas.width,canvas.height);
      g.fillStyle='black';
      for(let y=0;y<size;y++)for(let x=0;x<size;x++)if(qr.bits[y*size+x]==='1')g.fillRect((x+4)*4,(y+4)*4,4,4);
      qr.bits='';
      pane.append(canvas);
      canvas.scrollIntoView({block:'nearest'});
      info.textContent='请用哔哩哔哩客户端扫码并确认。关闭此窗口可取消。';
      let timer;
      const stop=()=>{clearTimeout(timer);canvas.width=0;canvas.remove();d.removeEventListener('close',stop);action('cancelQr')};
      d.addEventListener('close',stop,{once:true});
      const poll=async()=>{
        if(!d.open)return;
        const r=await action('scan');
        if(!d.open)return;
        if(!r?.ok||r.done){
          stop();button.disabled=false;
      if(remove){remove.disabled=false;remove.hidden=!!r?.done;}
          info.textContent=r?.done?'登录成功，凭据已在本机加密保存。':r?.error||'请重新扫码';
          button.hidden=!!r?.done;
        }else{
          if(r.scanned)info.textContent='已扫码，请在哔哩哔哩客户端确认登录。';
          timer=setTimeout(poll,4200);
        }
      };
      timer=setTimeout(poll,4200);
    }
    ExtUI.definitions.bilibili={
      warning:p=>'扫码后用 Windows DPAPI 保存本机登录凭据，每 '+p.pollSeconds+' 秒串行查询 B 站消息与头像。消息摘要可能包含私信，使用非官方接口可能触发账号风控，遇限流会自动暂停。'+(p.autoSign?'同时开启每日自动登录签到，北京时间每天最多尝试一次，失败不重试。':'每日自动签到已关闭。'),
      initialize(p){if(!p.categories.length)p.categories=Object.keys(labels)},
      sensitive:(p,old)=>p.autoSign&&!old.autoSign||p.categories.some(k=>!old.categories.includes(k)),
      fields(p){
        const data=ExtUI.snapshot().bilibili;
        const auth=!p.enabled||!data?'请先确认开启并保持桌面组件或联动可见，再扫码登录。':
          '<div data-bili-login><div>'+ (data.login?avatar(data)+esc(name(data)):'使用 B 站客户端扫码')+'</div><button class="btn" type="button" data-bili="'+(data.login?'logout':'qr')+'">'+(data.login?'退出并删除本机凭据':data.expired?'重新扫码':'生成二维码')+'</button>'+
    (data.expired?'<button class="btn" type="button" data-bili="logout">删除已失效凭据</button>':'')+'<small>'+esc(data.status||'')+'</small></div>';
        return auth+'<b>消息类别</b><div class="ext-options">'+Object.keys(labels).map(k=>'<label><input type="checkbox" data-cat="'+k+'" '+(p.categories.includes(k)?'checked':'')+'>'+labels[k]+'</label>').join('')+'</div>'+
          '<label>查询间隔（60–600 秒）<input type="number" min="60" max="600" class="tin" data-period value="'+Number(p.pollSeconds)+'"></label>'+
          ExtUI.checks({autoSign:'每日自动登录签到（非官方接口）'},p)+'<small>扫码登录与退出立即生效，取消设置不会撤销账号操作。</small>';
      },
      mount(d,p){
        if(!p.enabled)d.querySelector('[data-pref="autoSign"]').disabled=true;
        for(const b of d.querySelectorAll('[data-bili]'))b.onclick=async()=>{
          if(b.dataset.bili==='qr')return login(d);
          const r=await action('logout');
          d.querySelector('[data-bili-login]').textContent=r?.ok?'已退出登录':r?.error||'退出失败';
        };
      },
      read(d,p){
        p.categories=Array.from(d.querySelectorAll('[data-cat]:checked'),e=>e.dataset.cat);
        p.pollSeconds=Math.min(600,Math.max(60,Math.round(+d.querySelector('[data-period]').value||120)));
      }
    };
  }
  if(typeof ExtDesk!=='undefined')ExtDesk.views.bilibili=(data,p)=>{
    const status=data.status?'<small>'+esc(data.status)+'</small>':'';
    if(!data.login)return status+'<p>请在控制中心的哔哩哔哩设置中扫码登录</p>';
    return '<div class="ext-summary">'+avatar(data)+'<b>'+esc(name(data))+'</b><button data-a="ext-sign" '+(data.sign==='每日登录'?'':'disabled')+'>'+esc(data.sign||'每日登录')+'</button></div>'+status+
      '<div style="display:flex;gap:6px;flex-wrap:wrap">'+p.categories.map(k=>{
        const n=Number(data.counts?.[k]||0);
        return '<button data-a="ext-open" data-app="'+esc(k)+'">'+labels[k]+' <b style="color:var(--ac)">'+(n>99?'99+':n)+'</b></button>';
      }).join('')+'</div>'+
      ((data.items||[]).map(item=>'<button class="ext-msg" data-a="ext-open" data-app="'+esc(item.id)+'"><b>'+esc(item.title)+'</b><small>'+esc(item.detail)+'</small></button>').join('')||'<p>暂无新消息</p>');
  };
})();
