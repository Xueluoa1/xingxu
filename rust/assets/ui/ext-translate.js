(()=>{
  const action=(name,value)=>X.extension('translate',name,value);
  if(typeof ExtUI!=='undefined'){
    const engines={google:'Google 翻译',deepl:'DeepL Free','deepl-pro':'DeepL Pro',openai:'OpenAI 兼容'};
    const options=(map,key)=>Object.entries(map).map(([k,v])=>'<option value="'+k+'" '+(key===k?'selected':'')+'>'+v+'</option>').join('');
    const routes={google:'translate.googleapis.com',deepl:'api-free.deepl.com','deepl-pro':'api.deepl.com'};
    ExtUI.definitions.translate={
      warning:p=>'仅在按下快捷键、点击浮标或手动翻译时，才会将文本发到 '+(routes[p.engine]||p.baseUrl)+'。请勿发送机密信息。快捷键 '+(p.hotkey||'未启用')+'，使用 Windows 辅助功能读取选区。'+(p.selection?'浮标会在鼠标拖选时读取选区并短暂保存在内存中。':'')+(p.clipboardFallback?'若快捷键无法读取选区，系统历史与云同步关闭且剪贴板为空或纯文本时，将尝试模拟复制并还原。第三方工具可能记录内容，其他应用同时复制也可能导致恢复失败。':'不模拟复制。')+'高级引擎需要低权限 API Key，可能产生费用。',
      sensitive:(p,o)=>p.selection&&!o.selection||p.clipboardFallback&&!o.clipboardFallback||p.engine!==o.engine||p.baseUrl!==o.baseUrl,
      fields:p=>`
      <label>全局快捷键</label>
      <div style="display:flex;gap:8px"><input class="tin" aria-label="按下新快捷键" data-pref="hotkey" value="${esc(p.hotkey)}" placeholder="已禁用" readonly><button class="btn sm" data-record>录制</button><button class="btn sm" data-clear>清空</button></div>
      <small data-record-info>支持 Ctrl、Alt、Shift、Win 组合，按 Esc 取消录制。</small>
      ${ExtUI.checks({selection:'拖选文字时显示翻译浮标',clipboardFallback:'热键无法读取时尝试剪贴板回退'},p)}
      <label>翻译引擎<select class="tin" data-pref="engine">${options(engines,p.engine)}</select></label>
      <label>译为<select class="tin" data-pref="target">${options({auto:'自动 · 中文译英，其他译中',zh:'简体中文',en:'英语',ja:'日语',ko:'韩语'},p.target)}</select></label>
      <div data-custom>
        <label>HTTPS Base URL<input class="tin" data-pref="baseUrl" value="${esc(p.baseUrl)}" placeholder="https://api.openai.com/v1"></label>
        <label>模型<input class="tin" data-pref="model" value="${esc(p.model)}"></label>
      </div>
      <div data-auth>
      <p>先保存引擎并开启组件，再返回此处单独管理密钥。建议使用低权限密钥，按用量计费。密钥仅由本机 DPAPI 保护。</p>
      <input class="tin" type="password" autocomplete="off" placeholder="API Key" data-secret>
      <button class="btn sm" data-store>保存密钥</button> <button class="btn sm" data-delete>删除密钥</button>
      <span data-auth-status></span></div>`,
      mount(d,p){
        const q=s=>d.querySelector(s), hot=q('[data-pref=hotkey]'), info=q('[data-record-info]'), engine=q('[data-pref=engine]'), url=q('[data-pref=baseUrl]');
        const update=()=>{
          q('[data-custom]').hidden=engine.value!=='openai';
          q('[data-auth]').hidden=engine.value==='google';
          const changed=!p.enabled||engine.value!==p.engine||url.value!==p.baseUrl;
          for(const el of d.querySelectorAll('[data-store],[data-delete],[data-secret]'))el.disabled=changed;
          q('[data-secret]').value='';
          q('[data-auth-status]').textContent='';
        };
        update();engine.onchange=update;url.oninput=update;
        const key=async save=>{
          const field=q('[data-secret]'),secret=field.value.trim();
          field.value='';
          const r=await action(save?'setKey':'deleteKey',save?secret:null);
          q('[data-auth-status]').textContent=r?.ok?(save?'已加密保存':'已删除'):r?.error||'操作失败';
        };
        q('[data-store]').onclick=()=>key(true);
        q('[data-delete]').onclick=()=>key(false);
        q('[data-clear]').onclick=()=>{hot.value='';info.textContent='保存后将取消注册。'};
        q('[data-record]').onclick=()=>hot.focus();
        hot.onfocus=()=>info.textContent='请按下新组合键';
        hot.onkeydown=e=>{
          e.preventDefault();e.stopPropagation();
          if(e.key==='Escape'){hot.blur();info.textContent='已取消录制';return}
          const mods=[e.ctrlKey&&'Ctrl',e.altKey&&'Alt',e.shiftKey&&'Shift',e.metaKey&&'Win'].filter(Boolean);
          const k=e.code.replace(/^(Key|Digit)/,'');
          if(!/^(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4])|Numpad\d|Space|Enter|Tab|Backspace|Insert|Delete|Home|End|PageUp|PageDown|Arrow(?:Right|Left|Up|Down)|Comma|Period|Minus|Equal|Slash|Semicolon|Quote|BracketLeft|BracketRight|Backslash|Backquote)$/.test(k)||!mods.length&&!/^F\d+$/.test(k)){
            info.textContent='请同时按修饰键与主键';return
          }
          hot.value=[...mods,k].join('+');hot.blur();info.textContent='保存时检查快捷键冲突。';
        };
      },
      read(d,p){
        if(p.engine==='openai'&&(!/^https:\/\/[\w.-]+(?:\/[\w.-]*)*$/.test(p.baseUrl)||!/^[-\w.:/]{1,96}$/.test(p.model))){
          toast(IC.warn,'请检查 HTTPS 地址与模型名');return false
        }
      }
    };
  }
  if(typeof ExtDesk!=='undefined'){
    ExtDesk.views.translate=(data,p)=>`
      <textarea rows="2" style="resize:vertical;width:100%;font:inherit;color:inherit;background:transparent;border:1px solid currentColor;border-radius:8px;padding:6px;user-select:text" maxlength="4000" data-trans-input placeholder="输入或粘贴文字，Ctrl + Enter 翻译"></textarea>
      <div class="ext-summary"><small>${esc(p.hotkey||'手动翻译')}</small><button data-trans-send ${data.busy?'disabled':''}>${data.busy?'翻译中…':'翻译'}</button></div>
      <div data-trans-results>${data.warning?'<small>'+esc(data.warning)+'</small>':''}
      ${(data.history||[]).map((item,i)=>`<div class="ext-group"><small>${esc(item.source)}</small><button data-trans-copy="${i}">复制</button></div><div style="white-space:pre-wrap;overflow-wrap:anywhere;user-select:text">${esc(item.text)}</div>`).join('')}</div>`;
    // Keep the textarea, its IME composition, and the actual submit button mounted.
    ExtDesk.views.translate.patch=(el,html)=>{
      const result=el.querySelector('[data-trans-results]');
      if(!result||!html.includes('data-trans-results'))return false;
      const next=document.createElement('template');
      next.innerHTML=html;
      const send=el.querySelector('[data-trans-send]'),pending=next.content.querySelector('[data-trans-send]');
      send.disabled=pending.disabled;
      send.textContent=pending.textContent;
      send.previousElementSibling.textContent=pending.previousElementSibling.textContent;
      const updated=next.content.querySelector('[data-trans-results]');
      if(result.innerHTML!==updated.innerHTML)result.replaceWith(updated);
      return true;
    };
    L.addEventListener('keydown',e=>{
      if(e.target.matches('[data-trans-input]')&&e.ctrlKey&&e.key==='Enter'&&!e.isComposing){
        e.preventDefault();e.target.closest('[data-ext-card]').querySelector('[data-trans-send]').click()
      }
    });
    L.addEventListener('click',async e=>{
      const btn=e.target.closest('[data-trans-send],[data-trans-copy]');if(!btn)return;
      if(btn.hasAttribute('data-trans-send')){
        const value=btn.closest('[data-ext-card]').querySelector('textarea').value.trim();
        if(!value)return;
        const r=await action('translate',value);
        if(!r?.ok)toast(IC.warn,esc(r?.error||'翻译失败'));
      }else{
        const text=ExtDesk.snapshot().translate?.history?.[Number(btn.dataset.transCopy)]?.text;
        if(!text)return;
        try{await navigator.clipboard.writeText(text)}catch{
          const t=document.createElement('textarea');t.value=text;document.body.append(t);t.select();
          const success=document.execCommand('copy');t.remove();if(!success){toast(IC.warn,'复制失败，请手动选择译文');return}
        }
        btn.textContent='已复制';
      }
    });
  }
})();
