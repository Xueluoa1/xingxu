import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import path from 'node:path';
export async function check({cc,desk,profile,until,delay}){
  assert.ok(!process.argv.includes('--inspect-widgets')&&path.basename(profile).startsWith('xingxu-editor-'),'组件测试仅可使用新建的隔离配置');
  if(process.argv.includes('--quota-settings'))return (await import('./quota-settings.mjs')).check({cc,delay});
  const saved=async()=>JSON.parse(await readFile(path.join(profile,'config.json'),'utf8'));
  const click=async selector=>cc.evaluate(`(()=>{let e=document.querySelector(${JSON.stringify(selector)});if(!e)throw Error('missing '+${JSON.stringify(selector)});e.click();return true})()`);
  const exists=selector=>cc.evaluate(`!!document.querySelector(${JSON.stringify(selector)})`);
  const all=process.argv.includes('--all-extensions');
  const kinds=all?(process.argv.includes('--account-prefs')?['bilibili','ai_quota']:['privacy','notify','translate','bilibili','ai_quota']):['privacy','notify'];
  const results=[];
  await cc.evaluate("window.extSeen=xx.env().extensions||{};xx.on('extensions',s=>window.extSeen=s);go('components');true");
  const active=k=>cc.evaluate(`Object.hasOwn(window.extSeen,'${k}')`);
  if(process.argv.includes('--account-check')){
    const cfg=await saved();
    assert.ok(!cfg.widgets.some(w=>w.type==='ai_quota')&&!cfg.extensions.ai_quota.codexAccount);
    assert.equal(await active('ai_quota'),false);
    await click('[data-ext-settings="ai_quota"]');
    await until(()=>cc.evaluate("document.querySelector('[data-local-status]')?.textContent.includes('已发现 Codex')"),'没有识别本机 Codex');
    await click('#extSettings [data-codex-once]');
    await until(()=>cc.evaluate("document.querySelector('[data-codex-result]')?.textContent.includes('剩余')"),'联网查询未显示额度');
    const counters=await cc.evaluate("document.querySelector('[data-codex-result]').textContent.match(/剩余/g)?.length");
    assert.ok(counters>=1);
    await click('#extSettings [data-ext-cancel]');
    assert.equal((await saved()).extensions.ai_quota.codexAccount,false);
    const live=await cc.evaluate("({initial:!!xx.env().extensions?.bilibili,settings:!!ExtUI.snapshot().bilibili,listener:!!window.extSeen.bilibili,paused:xx.env().paused})");
    console.log(JSON.stringify(live));
    await until(()=>cc.evaluate("!!ExtUI.snapshot().bilibili"),'设置页未收到 B 站组件状态');
    await click('[data-ext-settings="bilibili"]');
    await until(()=>exists('#extSettings [data-bili="qr"]'),'二维码入口未显示');
    await click('#extSettings [data-bili="qr"]');
    const qr=await until(()=>cc.evaluate(`(()=>{
      const canvas=document.querySelector('[data-bili-login] canvas');
      if(!canvas)return false;
      const visible=canvas.getBoundingClientRect().width>0;
      const dark=canvas.getContext('2d').getImageData(16,16,1,1).data[0]===0;
      const white=canvas.getContext('2d').getImageData(0,0,1,1).data[0]===255;
      return visible&&dark&&white&&canvas.width===canvas.height;
    })()`),'登录二维码未绘制');
    await click('#extSettings [data-ext-cancel]');
    await until(async()=>!await exists('#extSettings canvas'),'取消后仍有二维码');
    assert.equal((await saved()).extensions.bilibili.autoSign,false);
    return {codexInstalled:true,withoutWidget:true,counters,qr,autoSign:false};
  }
  for(const k of kinds){
    const off=async()=>!(await active(k))&&!(await saved()).extensions[k].enabled;
    assert.ok(await off());
    const add='[data-add="'+k+'"]',toggle='[data-ext-toggle="'+k+'"]';
    const invoke=async(sel,approve)=>{
      if(sel===add)await cc.evaluate("go('widgets','library');true");
      await click(sel);
      await until(()=>exists('#extConsent [data-ext-confirm]'),k+' 未弹出开启确认');
      assert.ok(await off());
      await click('#extConsent [data-ext-'+(approve?'confirm':'cancel')+']');
      await delay(260);
    };
    await invoke(add,false);
    assert.ok(await off());
    assert.ok(!(await saved()).widgets.some(w=>w.type===k));
    await invoke(add,true);
    await until(()=>active(k),k+' 没有启动');
    const current=await saved(),w=current.widgets.find(w=>w.type===k);
    assert.ok(w&&current.extensions[k].enabled&&current.extensions[k].consented);
    await until(()=>desk.evaluate(`!!document.querySelector('.wg[data-t="${k}"]')`),k+' 未渲染');
    const vis='[data-pick="'+w.id+'"] [data-wt="vis"]';
    await click(vis);
    await until(async()=>!(await active(k)),k+' 隐藏后仍运行');
    await click(vis);
    await until(()=>active(k),k+' 恢复后没有启动');
    await cc.evaluate("go('components');true");
    const extra={};
    if(all&&['translate','bilibili','ai_quota'].includes(k)){
      const prefs=async()=>(await saved()).extensions[k];
      const edit=async()=>{
        await click('[data-ext-settings="'+k+'"]');
        await until(()=>exists('#extSettings[open][data-kind="'+k+'"]'),k+' 设置未打开');
      };
      const finish=async approve=>{
        await click('#extSettings [data-ext-confirm]');
        if(approve!==undefined){
          await until(()=>exists('#extConsent[open]'),k+' 缺少敏感操作确认');
          await click('#extConsent [data-ext-'+(approve?'confirm':'cancel')+']');
        }
        await delay(240);
      };
      const cancelSensitive=async prop=>{
        const before=await prefs();
        assert.equal(before[prop],false);
        await edit();
        await click('#extSettings [data-pref="'+prop+'"]');
        await finish(false);
        assert.deepEqual(await prefs(),before);
        assert.equal(await cc.evaluate("xx.getState().extensions."+k+"."+prop),false);
        extra[prop+'Cancelled']=true;
      };
      const marker='fixture-not-a-real-key-'+k;
      const checkVault=async()=>{
        const files=(await readdir(profile)).filter(f=>f.startsWith('vault-'+k+'-')&&f.endsWith('.dpapi'));
        assert.equal(files.length,1,k+' 缺少加密凭据');
        const blob=await readFile(path.join(profile,files[0]));
        assert.ok(blob.length>marker.length&&!blob.includes(marker));
        assert.ok(!JSON.stringify(await saved()).includes(marker));
        assert.ok(!await cc.evaluate('JSON.stringify(xx.getState()).includes('+JSON.stringify(marker)+')'));
        extra.encryptedOnly=true;
      };
      const setField=(sel,v)=>cc.evaluate("(()=>{const e=document.querySelector("+JSON.stringify('#extSettings '+sel)+");if(!e||e.disabled)throw Error('输入项不可用');e.value="+JSON.stringify(v)+";e.dispatchEvent(new Event('change',{bubbles:true}));return true})()");
      if(k==='bilibili')await cancelSensitive('autoSign');
      if(k==='translate'){
        await cancelSensitive('selection');
        await cancelSensitive('clipboardFallback');
        assert.equal((await prefs()).hotkey,'Alt+Q');
        await edit();
        await click('#extSettings [data-record]');
        const recorded=await cc.evaluate("(()=>{const e=document.activeElement;e.dispatchEvent(new KeyboardEvent('keydown',{code:'F21',key:'F21',ctrlKey:true,shiftKey:true,bubbles:true,cancelable:true}));return e.value})()");
        assert.equal(recorded,'Ctrl+Shift+F21');
        await finish();
        await until(async()=>(await prefs()).hotkey===recorded,'热键未更新');
        await edit();
        await click('#extSettings [data-clear]');
        await finish();
        await until(async()=>(await prefs()).hotkey==='','热键未清空');
        extra.hotkeyRecordedAndCleared=true;
        await edit();
        await setField('[data-pref=engine]','deepl');
        await finish(true);
        await until(async()=>(await prefs()).engine==='deepl','翻译引擎未切换');
        await edit();
        await setField('[data-secret]',marker);
        await click('#extSettings [data-store]');
        await until(()=>cc.evaluate("document.querySelector('#extSettings [data-auth-status]')?.textContent==='已加密保存'"),'翻译密钥未保存');
        await checkVault();
        await click('#extSettings [data-delete]');
        await until(()=>cc.evaluate("document.querySelector('#extSettings [data-auth-status]')?.textContent==='已删除'"),'翻译密钥未删除');
        await click('#extSettings [data-ext-cancel]');
      }
      if(k==='ai_quota'){
        await cancelSensitive('localProbe');
        await cancelSensitive('codexAccount');
        await cancelSensitive('claudeAccount');
        await cancelSensitive('agyAccount');
        await edit();
        assert.ok(!await exists('[data-desktop-once]')&&!await exists('[data-pref="antigravityDesktop"]'));
        const checkClients=process.argv.includes('--login-check');
        if(checkClients){
          await click('#extSettings [data-client-status="claude"]');
          await until(()=>cc.evaluate("document.querySelector('[data-claude-result]')?.textContent.includes('已登录')"),'Claude Code 未检测到当前登录');
          extra.claudeSignedIn=true;
          await click('#extSettings [data-claude-once]');
          const report=await cc.evaluate(`(async()=>{
            const button=document.querySelector('[data-claude-once]');
            const end=Date.now()+38000;
            while(button.disabled&&Date.now()<end)await new Promise(r=>setTimeout(r,120));
            const text=document.querySelector('[data-claude-result]').textContent;
            return {hasLimits:text.includes('剩余'),noLimits:text.includes('已登录，但未返回订阅额度')};
          })()`);
          assert.ok(report.hasLimits!==report.noLimits,'Claude Code 未正确区分会话用量与订阅窗口');
          extra.claudeWindows=report.hasLimits;
        }
        assert.ok(await exists('[data-meter-site]')&&await exists('[data-pick-meter]'));
        for(const action of ['agyPrepare','agyLogin']){
          await click('#extSettings [data-google="'+action+'"]');
          await until(()=>exists('#quotaGoogleConfirm[open]'),'Google 工具未二次确认');
          if(checkClients&&action==='agyPrepare'){
            const state=await cc.evaluate(`(async()=>{
              const button=document.querySelector('#quotaGoogleConfirm [data-ext-confirm]');
              const detail=document.querySelector('[data-tool-size]');
              const end=Date.now()+46000;
              while(detail.textContent.startsWith('正在')&&Date.now()<end)await new Promise(r=>setTimeout(r,120));
              return {label:button.textContent,blocked:button.disabled,disk:detail.textContent.includes('保存后文件占用'),
                network:detail.textContent.includes('下载量'),error:button.disabled?detail.textContent.slice(0,80):''};
            })()`);
            assert.ok(!state.blocked&&state.disk&&state.network&&/[MG]iB/.test(state.label),JSON.stringify(state));
            extra.googleSize=state.label;
          }
          await click('#quotaGoogleConfirm [data-ext-cancel]');
          await until(async()=>!(await exists('#quotaGoogleConfirm')),'授权提示未关闭');
          assert.ok(!(await readdir(profile)).includes('QuotaTools'));
        }
        await click('#extSettings [data-aq-tab="site"]');
        assert.ok(await exists('#aq-site:not([hidden])'));
        await click('#extSettings [data-pick-meter]');
        await until(()=>exists('#quotaPageConfirm[open]'),'官网选取未告知授权范围');
        await click('#quotaPageConfirm [data-ext-cancel]');
        await until(async()=>!(await exists('#quotaPageConfirm')),'用量页确认框未关闭');
        await click('#extSettings [data-ext-cancel]');
        await until(async()=>!(await exists('#extSettings')),'关闭后未释放旧的额度设置窗口');
        assert.deepEqual((await prefs()).pages,[]);
        assert.equal((await prefs()).claudeAccount,false);
        assert.equal((await prefs()).refreshMinutes,0);
        await edit();
        await setField('#aq-rate','custom');
        await setField('[data-pref=refreshMinutes]','27');
        await finish(false);
        assert.equal((await prefs()).refreshMinutes,0);
        await edit();
        await setField('#aq-rate','custom');
        await setField('[data-pref=refreshMinutes]','27');
        await finish(true);
        await until(async()=>(await prefs()).refreshMinutes===27,'自定义刷新频率未保存');
        await edit();
        assert.ok(await cc.evaluate("document.querySelector('#aq-rate').value==='custom'&&document.querySelector('[data-pref=refreshMinutes]').value==='27'"));
        await setField('#aq-rate','15');
        await finish(true);
        await until(async()=>(await prefs()).refreshMinutes===15,'预设刷新频率未保存');
        await edit();
        await setField('#aq-rate','0');
        await finish();
        await until(async()=>(await prefs()).refreshMinutes===0,'切回手动刷新失败');
        assert.equal((await prefs()).agyAccount,false);
        assert.ok(!(await readdir(profile)).includes('QuotaTools'));
        extra.intervals=true;
        await edit();
        await click('#extSettings [data-aq-tab="api"]');
        await click('#extSettings [data-new-quota]');
        await until(()=>exists('#extSettings[open] [data-quota]'),'手动余额卡片没有进入新的设置窗口');
        await finish(true);
        await until(async()=>(await prefs()).cards.length===1,'未添加手动余额卡片');
        await edit();
        await click('#extSettings [data-aq-tab="api"]');
        await setField('[data-key]',marker);
        await click('#extSettings [data-op=bind]');
        await until(()=>exists('#quotaConfirm[open]'),'密钥未二次确认');
        await click('#quotaConfirm [data-ext-confirm]');
        await until(()=>cc.evaluate("document.querySelector('#extSettings [data-result]')?.textContent==='已加密保存'"),'AI 密钥未保存');
        await checkVault();
        await click('#extSettings [data-op=forget]');
        await until(()=>cc.evaluate("document.querySelector('#extSettings [data-result]')?.textContent==='已清除密钥'"),'AI 密钥未清除');
        await click('#extSettings [data-ext-cancel]');
      }
      await delay(160);
      assert.ok(!(await readdir(profile)).some(f=>f.startsWith('vault-'+k+'-')&&f.endsWith('.dpapi')));
    }
    await click(toggle);
    await until(off,k+' 未关闭');
    await invoke(toggle,false);
    assert.ok(await off());
    results.push({kind:k,cancel:true,confirm:true,hide:true,restore:true,stop:true,...extra});
  }
  return {results};
}
