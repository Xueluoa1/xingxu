const test=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),os=require('node:os'),path=require('node:path');
const crypto=require('node:crypto'),tls=require('node:tls');
const colors=require('../app/ui/cover-color'),{SpringAxis}=require('../app/ui/spring');
const lyrics=require('../app/ui/lyric-timeline');
const {extractOtp,extractMailOtp,senderLabel}=require('../app/otp');
const {settings,selectCompact}=require('../app/island-state');
const {MailSecretStore,decodeRfc2047,parseMailMessage,MailOtpManager,validPublicHost,inferImapServer}=require('../app/mail-otp');

function makeEphemeralTlsCert(){
  const tag=(t,b)=>{const l=b.length,len=l<128?[l]:l<256?[0x81,l]:[0x82,l>>8,l&255];return Buffer.concat([Buffer.from([t,...len]),b]);};
  const seq=a=>tag(0x30,Buffer.concat(a)),set=a=>tag(0x31,Buffer.concat(a)),oid=h=>tag(0x06,Buffer.from(h,'hex'));
  const {privateKey,publicKey}=crypto.generateKeyPairSync('ec',{namedCurve:'prime256v1'});
  const spki=publicKey.export({type:'spki',format:'der'});
  const alg=seq([oid('2a8648ce3d040302')]);
  const name=seq([set([seq([oid('550403'),tag(0x0c,Buffer.from('localhost'))])])]);
  const utc=d=>tag(0x17,Buffer.from(d.toISOString().replace(/[-:T]/g,'').slice(2,14)+'Z'));
  const now=Date.now();
  const tbs=seq([
    tag(0xa0,tag(0x02,Buffer.from([2]))),
    tag(0x02,crypto.randomBytes(8).map((v,i)=>i?v:v&0x7f|1)),
    alg,name,seq([utc(new Date(now-60000)),utc(new Date(now+86400000))]),name,spki
  ]);
  const sig=crypto.sign('sha256',tbs,privateKey);
  const der=seq([tbs,alg,tag(0x03,Buffer.concat([Buffer.from([0]),sig]))]);
  return {
    key:privateKey.export({type:'pkcs8',format:'pem'}),
    cert:'-----BEGIN CERTIFICATE-----\n'+der.toString('base64').match(/.{1,64}/g).join('\n')+'\n-----END CERTIFICATE-----\n'
  };
}

test('island card selection joins the rotation once and survives settings reload',()=>{
  for(const mode of ['music','fps','system','battery','weather']){
    const cfg=settings({contents:['system'],compact:'system'},new Set());
    assert.equal(selectCompact(cfg,mode),true);
    assert.equal(selectCompact(cfg,mode),true);
    assert.deepEqual(cfg.contents,mode==='system'?['system']:['system',mode]);
    assert.equal(cfg.compact,mode);
    const saved=settings(JSON.parse(JSON.stringify(cfg)),new Set());
    assert.equal(saved.compact,mode);
    assert.deepEqual(new Set(saved.contents),new Set(cfg.contents));
  }
});

test('disabled music and invalid compact requests leave the saved choice and rotation intact',()=>{
  const cfg=settings({contents:['weather'],compact:'weather',music:false},new Set());
  for(const invalid of ['music','auto','devices','',null,{}]){
    assert.equal(selectCompact(cfg,invalid),false);
    assert.deepEqual(cfg.contents,['weather']);
    assert.equal(cfg.compact,'weather');
  }
  assert.equal(selectCompact(cfg,'battery'),true);
  assert.equal(cfg.compact,'battery');
});

test('cover seed rejects transparent, grey and extremes, generated colors meet both contrast bounds',()=>{
  for(const c of [[0,0,0,255],[255,255,255,255],[145,145,145,255],[215,22,20,15]])assert.equal(colors.seed(Uint8Array.from(c)),null);
  for(const bg of ['#fafafd','#20242d','#888888','#123456'])for(const seed of ['#ff0023','#10dd66','#43cfff','#132646']){
    const p=colors.palette(seed,bg);assert(p);assert(colors.ratio(colors.rgb(bg),colors.rgb(p.ac))>=4.5);
    assert(colors.ratio(colors.rgb(p.on),colors.rgb(p.ac))>=4.5);
  }
  assert.equal(colors.seed(Uint8Array.from([170,40,32,255,170,40,32,255,36,115,180,255])),'#aa2820');
});

test('spring preserves position and velocity across interruption at all damping ratios',()=>{
  for(const z of [.76,1,1.35]){
    const a=new SpringAxis(4);a.retarget(424,0,z);
    const pos=a.sample(63);assert(pos[1]>0);a.retarget(38,63,z);const next=a.sample(63);
    for(let i=0;i<2;i++)assert(Math.abs(pos[i]-next[i])<1e-8);
    assert(Math.abs(a.sample(1500)[0]-38)<.001);assert(Math.abs(a.sample(1500)[1])<.01);
  }
});

test('timestamp alignment, YRC, enhanced LRC and bilingual local files',()=>{
  const [line]=lyrics.parse('[200,800](200,400,0)作词：某某\n[1000,2000](1000,700,0)你(1700,1300,0)好','[00:01.18]Hello');
  assert.equal(line.tr,'Hello');assert.equal(line.x,'你好');assert.equal(line.words[1].t,1.7);assert.equal(line.dur,2);
  const a=lyrics.parse('[00:01.00]<00:01.00>hello <00:01.50>world<00:02.00>\n[00:01.00]你好\n[00:04.00]end');
  assert.equal(a[0].tr,'你好');assert.equal(a[0].words[0].d,.5);assert.equal(a[0].dur,3);
});

test('mail OTP extraction supports inline and multi-line layouts while rejecting unrelated numbers',()=>{
  for(const [s,v] of [
    ['验证码：３２６７９１','326791'],
    ['Your verification code is 639210','639210'],
    ['登录码 AZ34H9','AZ34H9'],
    ['523192 是您的验证码','523192'],
    ['one-time code 123 456','123456'],
    ['验证码 123‑456','123456'],
    ['Verification code:\n\n849201\n\nThis code expires in 10 minutes.','849201']
  ])assert.equal(extractOtp(s),v,s);
  assert.equal(extractMailOtp({
    subject:'[Steam] 您的 Steam 令牌安全码',
    text:'您好！\n以下是您登录账户所需的令牌代码，有效期 15 分钟。\n\nX7K92\n\n© 2026 Valve Corporation'
  }),'X7K92');
  for(const s of [
    '错误码 123456','登录验证码：错误码 12345','安全码：2026-12-03',
    'OTP: https://example.test/?code=112233','验证码：手机号 13800138000',
    '优惠券 999999','邮编 123456','普通消息 428603','Content-Type: UTF8 HTML5'
  ])assert.equal(extractOtp(s),null,s);
  assert.equal(senderLabel('"GitHub" <noreply@github.com>'),'GitHub');
  assert.equal(senderLabel('<service@mail.bilibili.com>'),'mail.bilibili.com');
});

test('island settings default otpAlerts off, sanitize mailbox metadata and reject private hosts',()=>{
  const valid=new Set(['liquid']),old=settings({},valid);
  assert(old.coverColor&&old.osdAlerts&&!old.otpAlerts&&!old.tutorialDone);
  assert.deepEqual(old.mailboxes,[]);
  assert.equal('notifyAlerts' in old,false);
  assert.equal(settings({otpAlerts:'true'},valid).otpAlerts,false);
  assert.equal(settings({otpAlerts:true},valid).otpAlerts,true);
  const s=settings({
    preset:'liquid',
    mailboxes:[
      {id:'mb_0001',email:' user@qq.com ',host:'IMAP.QQ.COM',port:993,enabled:true,secret:'should_drop'},
      {id:'mb_dup1',email:'USER@qq.com',host:'imap.qq.com',port:993,enabled:false},
      {id:'bad id!',email:'a@163.com',host:'imap.163.com',port:993},
      {id:'mb_0002',email:'dev@163.com',host:'imap.163.com',port:993,enabled:false}
    ]
  },valid);
  assert.deepEqual(s.mailboxes,[
    {id:'mb_0001',email:'user@qq.com',host:'imap.qq.com',port:993,enabled:true},
    {id:'mb_0002',email:'dev@163.com',host:'imap.163.com',port:993,enabled:false}
  ]);
  assert.equal(inferImapServer('demo@foxmail.com')?.host,'imap.qq.com');
  assert.equal(inferImapServer('demo@163.com')?.host,'imap.163.com');
  assert.equal(validPublicHost('imap.qq.com'),true);
  assert.equal(validPublicHost('127.0.0.1'),false);
  assert.equal(validPublicHost('localhost'),false);
  assert.equal(validPublicHost('192.168.1.1'),false);
});

test('Windows DPAPI secret store encrypts secrets locally without plaintext on disk',()=>{
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'xingxu-dpapi-'));
  const file=path.join(dir,'mail-secrets.json');
  try{
    const store=new MailSecretStore(file);
    const plain='my-super-secret-auth-code-9988';
    store.set('mb_test01',plain);
    const rawDisk=fs.readFileSync(file,'utf8');
    assert.equal(rawDisk.includes(plain),false);
    const reloaded=new MailSecretStore(file);
    assert.equal(reloaded.get('mb_test01'),plain);
    reloaded.prune([]);
    assert.equal(reloaded.get('mb_test01'),null);
    reloaded.clear();
    assert.equal(fs.existsSync(file),false);
  }finally{
    fs.rmSync(dir,{recursive:true,force:true});
  }
});

test('RFC 2047 split multi-byte headers and GB18030 / multipart HTML emails decode cleanly',()=>{
  const fullSubject=Buffer.from('【星叙通行证】您的登录验证码','utf8');
  const part1=fullSubject.subarray(0,11).toString('base64'); // 故意截断在 UTF-8 多字节字符中间
  const part2=fullSubject.subarray(11).toString('base64');
  assert.equal(decodeRfc2047(`=?UTF-8?B?${part1}?= =?UTF-8?B?${part2}?=`),'【星叙通行证】您的登录验证码');

  // GBK/GB18030: "验证码：639210"
  const gbkBody=Buffer.concat([Buffer.from([0xd1,0xe9,0xd6,0xa4,0xc2,0xeb,0xa3,0xba]),Buffer.from('639210','ascii')]);
  const boundary='----=_Part_XingXu_150';
  const header=Buffer.from(
    `Subject: =?UTF-8?B?${part1}?=\r\n =?UTF-8?B?${part2}?=\r\n`+
    `From: "XingXu Auth" <no-reply@xueluo.online>\r\n`+
    `Content-Type: multipart/alternative; boundary="${boundary}"\r\n\r\n`,'latin1'
  );
  const htmlBytes=Buffer.concat([Buffer.from('<style>.n{font-size:14px}</style><div>','ascii'),gbkBody,Buffer.from('</div>','ascii')]);
  const mimeBody=Buffer.concat([
    Buffer.from(`--${boundary}\r\nContent-Type: text/html; charset="gb18030"\r\nContent-Transfer-Encoding: base64\r\n\r\n`,'latin1'),
    Buffer.from(htmlBytes.toString('base64')+'\r\n--'+boundary+'--\r\n','latin1')
  ]);
  const parsed=parseMailMessage(header,mimeBody);
  assert.equal(parsed.subject,'【星叙通行证】您的登录验证码');
  assert.equal(extractMailOtp(parsed),'639210');
  assert.equal(senderLabel(parsed.from),'XingXu Auth');
});

test('read-only TLS IMAP session skips old mail, receives IDLE push via BODY.PEEK and never alters unread state',async()=>{
  const {key,cert}=makeEphemeralTlsCert();
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'xingxu-imap-'));
  const commands=[];
  const activeSockets=new Set();
  const messages=new Map([
    [10,{
      internalDate:'03-Dec-2026 09:00:00 +0800',
      header:'Subject: Old verification code\r\nFrom: Old <noreply@old.test>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n',
      body:'Your verification code is 111222'
    }]
  ]);
  let uidNext=11;

  const server=tls.createServer({key,cert},sock=>{
    activeSockets.add(sock);
    sock.on('close',()=>activeSockets.delete(sock));
    sock.write('* OK Mock IMAP4rev1 Service Ready\r\n');
    let idleTag=null,buf='';
    sock._pushExists=count=>{if(!sock.destroyed)sock.write(`* ${count} EXISTS\r\n`);};
    sock.on('data',chunk=>{
      buf+=chunk.toString('utf8');
      let idx;
      while((idx=buf.indexOf('\r\n'))>=0){
        const line=buf.slice(0,idx);buf=buf.slice(idx+2);
        commands.push(line);
        if(idleTag){
          if(line.toUpperCase()==='DONE'){const t=idleTag;idleTag=null;sock.write(`${t} OK IDLE terminated\r\n`);}
          continue;
        }
        const sp=line.indexOf(' '),tag=line.slice(0,sp),rest=line.slice(sp+1);
        const upper=rest.toUpperCase();
        if(upper==='CAPABILITY'){
          sock.write('* CAPABILITY IMAP4rev1 IDLE ID\r\n'+tag+' OK CAPABILITY completed\r\n');
        }else if(upper.startsWith('LOGIN ')){
          if(rest.includes('"good_auth_code"'))sock.write(tag+' OK LOGIN completed\r\n');
          else sock.write(tag+' NO [AUTHENTICATIONFAILED] Invalid credentials\r\n');
        }else if(upper.startsWith('ID ')){
          sock.write('* ID ("name" "MockImap")\r\n'+tag+' OK ID completed\r\n');
        }else if(upper==='EXAMINE INBOX'){
          sock.write(`* ${messages.size} EXISTS\r\n* OK [UIDNEXT ${uidNext}] Predicted next UID\r\n${tag} OK [READ-ONLY] EXAMINE completed\r\n`);
        }else if(upper==='IDLE'){
          idleTag=tag;sock.write('+ idling\r\n');
        }else if(upper==='NOOP'){
          sock.write(tag+' OK NOOP completed\r\n');
        }else if(upper==='LOGOUT'){
          sock.write('* BYE Logging out\r\n'+tag+' OK LOGOUT completed\r\n');
        }else if(upper.startsWith('UID SEARCH UID ')){
          const minUid=Number(rest.split(' ').pop().split(':')[0])||1;
          const found=[...messages.keys()].filter(u=>u>=minUid);
          sock.write('* SEARCH'+(found.length?' '+found.join(' '):'')+'\r\n'+tag+' OK SEARCH completed\r\n');
        }else if(upper.startsWith('UID FETCH ')){
          const uid=Number(rest.split(' ')[2]);
          const msg=messages.get(uid);
          if(msg){
            const hBuf=Buffer.from(msg.header,'utf8'),bBuf=Buffer.from(msg.body,'utf8');
            sock.write(`* ${uid} FETCH (UID ${uid} INTERNALDATE "${new Date().toUTCString()}" BODY[HEADER.FIELDS (SUBJECT FROM DATE CONTENT-TYPE CONTENT-TRANSFER-ENCODING)] {${hBuf.length}}\r\n`);
            sock.write(hBuf);
            sock.write(` BODY[TEXT]<0> {${bBuf.length}}\r\n`);
            sock.write(bBuf);
            sock.write(`)\r\n${tag} OK FETCH completed\r\n`);
          }else sock.write(tag+' OK FETCH empty\r\n');
        }else{
          sock.write(tag+' BAD Unknown command\r\n');
        }
      }
    });
  });

  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const port=server.address().port;
  const received=[];
  let resolveOtp;
  const otpPromise=new Promise(r=>{resolveOtp=r;});

  const mgr=new MailOtpManager({
    secretFile:path.join(dir,'mail-secrets.json'),
    allowLocal:true,
    tlsOptions:{ca:cert,servername:'localhost'},
    onOtp:item=>{received.push(item);resolveOtp(item);}
  });

  try{
    const bad=await mgr.verifyAccount({email:'test@qq.com',secret:'wrong_code',host:'127.0.0.1',port});
    assert.equal(bad.ok,false);
    assert.match(bad.error,/授权码/);

    const ok=await mgr.verifyAccount({email:'test@qq.com',secret:'good_auth_code',host:'127.0.0.1',port});
    assert.equal(ok.ok,true);

    const id=mgr.randomId();
    mgr.saveSecret(id,'good_auth_code');
    const mailboxes=[{id,email:'test@qq.com',host:'127.0.0.1',port,enabled:true}];
    mgr.sync(mailboxes,true);

    // 等待进入 IDLE，确认历史邮件 UID 10 未触发验证码回调
    for(let i=0;i<50&&!commands.some(c=>c.endsWith(' IDLE'));i++)await new Promise(r=>setTimeout(r,20));
    assert.equal(received.length,0);

    // 推送新邮件 UID 11
    messages.set(11,{
      header:'Subject: =?UTF-8?B?W0dpdEh1Yl0g55m75b2V6K+B6K6856CB?=\r\nFrom: "GitHub" <noreply@github.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n',
      body:'您好，本次登录验证码为：\r\n\r\n842917\r\n\r\n5 分钟内有效。'
    });
    uidNext=12;
    for(const s of activeSockets)s._pushExists(messages.size);

    const otp=await Promise.race([otpPromise,new Promise((_,rej)=>setTimeout(()=>rej(new Error('OTP timeout')),5000))]);
    assert.deepEqual(otp,{code:'842917',source:'GitHub',email:'test@qq.com'});
    assert.equal(commands.some(c=>/\bSELECT\b|\bSTORE\b/i.test(c)),false);
    assert.equal(commands.some(c=>/^A\d+ ID \(/i.test(c)),true);
    assert.equal(commands.some(c=>/BODY\.PEEK\[/i.test(c)),true);
  }finally{
    mgr.stopAll();
    for(const s of activeSockets)s.destroy();
    await new Promise(r=>server.close(r));
    fs.rmSync(dir,{recursive:true,force:true});
  }
});

test('cover color survives pause and is sampled again after the media session ends',async()=>{
  const vm=require('node:vm');
  let mediaChanged,count=0;
  const noop=()=>{},xx={
    getState:()=>({}),env:()=>({}),on:noop,onMedia:fn=>{mediaChanged=fn;},
    onLyrics:noop,onSys:noop,onWeather:noop,onFps:noop,onPause:noop,onEnv:noop,
    coverSeed:async()=>++count===1?'#ed3557':'#319eec'
  };
  const context=vm.createContext({window:{xx},document:{addEventListener:noop},LyricTimeline:lyrics,CoverColor:colors});
  vm.runInContext(fs.readFileSync(path.join(__dirname,'../app/ui/common.js'),'utf8'),context);
  const accent=()=>vm.runInContext("musicAccent('#151515',true)",context);
  const track={thumbUrl:'file:///cover0.img',playing:true};
  mediaChanged(track);assert.equal(accent(),null);await Promise.resolve();
  const first=accent();assert.ok(first);mediaChanged({...track,playing:false});
  assert.equal(accent(),first);assert.equal(count,1);
  mediaChanged(null);assert.equal(accent(),null);
  mediaChanged(track);assert.equal(accent(),null);await Promise.resolve();
  assert.ok(accent());assert.notEqual(accent(),first);assert.equal(count,2);
});
