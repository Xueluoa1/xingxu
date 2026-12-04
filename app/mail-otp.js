const fs=require('node:fs'),path=require('node:path'),tls=require('node:tls'),crypto=require('node:crypto');
const {extractMailOtp,senderLabel}=require('./otp');

const PROVIDERS={
  'qq.com':'imap.qq.com','foxmail.com':'imap.qq.com','vip.qq.com':'imap.qq.com','exmail.qq.com':'imap.exmail.qq.com',
  '163.com':'imap.163.com','126.com':'imap.126.com','yeah.net':'imap.yeah.net','188.com':'imap.188.com',
  'gmail.com':'imap.gmail.com','googlemail.com':'imap.gmail.com',
  'outlook.com':'outlook.office365.com','hotmail.com':'outlook.office365.com','live.com':'outlook.office365.com','msn.com':'outlook.office365.com',
  'icloud.com':'imap.mail.me.com','me.com':'imap.mail.me.com','mac.com':'imap.mail.me.com',
  'aliyun.com':'imap.aliyun.com','sina.com':'imap.sina.com','sina.cn':'imap.sina.com','sohu.com':'imap.sohu.com',
  '139.com':'imap.139.com','189.cn':'imap.189.cn','wo.cn':'imap.wo.cn','2925.com':'imap.2925.com'
};

function inferImapServer(email){
  const domain=String(email||'').trim().toLowerCase().split('@')[1]||'';
  return PROVIDERS[domain]?{host:PROVIDERS[domain],port:993}:null;
}

function validEmail(email){
  return typeof email==='string'&&email.length<=128&&!/[\r\n\x00]/.test(email)&&
    /^[^\s@"'\\\x00-\x1f\x7f<>]{1,64}@[a-z0-9](?:[a-z0-9.-]{0,118}[a-z0-9])?\.[a-z]{2,24}$/i.test(email.trim());
}

function validPublicHost(host,allowLocal=false){
  if(typeof host!=='string')return false;
  const h=host.trim().toLowerCase();
  if(!h||h.length>128||/[\s\r\n\x00/:[\]]/.test(h))return false;
  if(allowLocal&&(h==='127.0.0.1'||h==='localhost'))return true;
  if(h==='localhost'||h.endsWith('.local')||h.endsWith('.internal')||h.endsWith('.lan'))return false;
  if(/^\d+\.\d+\.\d+\.\d+$/.test(h))return false;
  return /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/.test(h)&&/\.[a-z]{2,24}$/.test(h);
}

function imapQuote(value){
  const s=String(value??'');
  if(/[\r\n\x00]/.test(s))throw new Error('输入包含非法控制字符');
  return '"'+s.replace(/\\/g,'\\\\').replace(/"/g,'\\"')+'"';
}

/* ---------------- Windows DPAPI 凭据加密 ---------------- */
let dpapi=null;
const ENTROPY=Buffer.from('XingXu.MailOtp.v1','utf8');
function loadDpapi(){
  if(dpapi)return dpapi;
  const koffi=require('koffi');
  const crypt32=koffi.load('crypt32.dll'),kernel32=koffi.load('kernel32.dll');
  const BLOB=koffi.struct('XX_DPAPI_BLOB',{cbData:'uint32',pbData:'void *'});
  dpapi={
    koffi,
    protect:crypt32.func('int __stdcall CryptProtectData(XX_DPAPI_BLOB *pDataIn, const char16_t *szDataDescr, XX_DPAPI_BLOB *pOptionalEntropy, void *pvReserved, void *pPromptStruct, uint32 dwFlags, _Out_ XX_DPAPI_BLOB *pDataOut)'),
    unprotect:crypt32.func('int __stdcall CryptUnprotectData(XX_DPAPI_BLOB *pDataIn, void *ppszDataDescr, XX_DPAPI_BLOB *pOptionalEntropy, void *pvReserved, void *pPromptStruct, uint32 dwFlags, _Out_ XX_DPAPI_BLOB *pDataOut)'),
    free:kernel32.func('void * __stdcall LocalFree(void *hMem)')
  };
  return dpapi;
}

function dpapiEncrypt(secret){
  if(typeof secret!=='string'||!secret)throw new Error('授权码不能为空');
  const {koffi,protect,free}=loadDpapi();
  const plain=Buffer.from(secret,'utf8'),out={};
  try{
    if(!protect({cbData:plain.length,pbData:plain},'XingXu Mail OTP',{cbData:ENTROPY.length,pbData:ENTROPY},null,null,1,out))
      throw new Error('Windows DPAPI 加密失败');
    const bytes=Buffer.from(koffi.decode(out.pbData,'uint8',out.cbData));
    return bytes.toString('base64');
  }finally{
    plain.fill(0);
    if(out.pbData)free(out.pbData);
  }
}

function dpapiDecrypt(cipherB64){
  if(typeof cipherB64!=='string'||!cipherB64)return null;
  const {koffi,unprotect,free}=loadDpapi();
  let enc;
  try{enc=Buffer.from(cipherB64,'base64');}catch{return null;}
  if(!enc.length)return null;
  const out={};
  let plain=null;
  try{
    if(!unprotect({cbData:enc.length,pbData:enc},null,{cbData:ENTROPY.length,pbData:ENTROPY},null,null,1,out))return null;
    plain=Buffer.from(koffi.decode(out.pbData,'uint8',out.cbData));
    return plain.toString('utf8');
  }catch{return null;}
  finally{
    plain?.fill(0);
    if(out.pbData)free(out.pbData);
  }
}

class MailSecretStore{
  constructor(file){this.file=file;this.items=null;}
  _load(){
    if(this.items)return this.items;
    this.items=Object.create(null);
    try{
      const st=fs.lstatSync(this.file,{throwIfNoEntry:false});
      if(!st||!st.isFile()||st.isSymbolicLink())return this.items;
      const raw=JSON.parse(fs.readFileSync(this.file,'utf8'));
      if(raw?.v===1&&raw.items&&typeof raw.items==='object'){
        for(const [k,v] of Object.entries(raw.items))if(/^[a-z0-9_-]{4,40}$/i.test(k)&&typeof v==='string'&&v.length<=4096)this.items[k]=v;
      }
    }catch{}
    return this.items;
  }
  _save(){
    const items=this._load(),dir=path.dirname(this.file);
    fs.mkdirSync(dir,{recursive:true});
    if(fs.lstatSync(dir).isSymbolicLink())throw new Error('凭据目录不能是符号链接');
    const st=fs.lstatSync(this.file,{throwIfNoEntry:false});
    if(st?.isSymbolicLink())throw new Error('凭据文件不能是符号链接');
    const tmp=this.file+'.tmp';
    fs.writeFileSync(tmp,JSON.stringify({v:1,items}),'utf8');
    fs.renameSync(tmp,this.file);
  }
  has(id){return Boolean(this._load()[id]);}
  get(id){const v=this._load()[id];return v?dpapiDecrypt(v):null;}
  set(id,secret){this._load()[id]=dpapiEncrypt(secret);this._save();}
  delete(id){const map=this._load();if(Object.hasOwn(map,id)){delete map[id];this._save();}}
  prune(validIds){
    const keep=new Set(validIds),map=this._load();
    let dirty=false;
    for(const k of Object.keys(map))if(!keep.has(k)){delete map[k];dirty=true;}
    if(dirty)this._save();
  }
  clear(){
    this.items=Object.create(null);
    try{fs.unlinkSync(this.file);}catch{}
  }
}

/* ---------------- RFC 2047 与 MIME 解码 ---------------- */
function normalizeCharset(cs){
  const c=String(cs||'utf-8').trim().toLowerCase().replace(/^["']|["']$/g,'');
  if(!c||c==='utf8'||c==='utf-8')return 'utf-8';
  if(['gbk','gb2312','gb18030','cp936','ms936','chinese'].includes(c))return 'gb18030';
  if(c==='big5'||c==='big5-hkscs')return 'big5';
  if(['iso-8859-1','latin1','us-ascii','ascii'].includes(c))return 'latin1';
  return c;
}

function decodeBytes(buf,charset){
  if(!buf?.length)return '';
  try{return new TextDecoder(normalizeCharset(charset),{fatal:false}).decode(buf);}
  catch{return new TextDecoder('utf-8',{fatal:false}).decode(buf);}
}

function decodeQuotedPrintable(latinStr,isHeader=false){
  const src=isHeader?latinStr.replace(/_/g,' '):latinStr.replace(/=\r?\n/g,'');
  const out=Buffer.allocUnsafe(src.length);
  let w=0;
  for(let i=0;i<src.length;i++){
    if(src[i]==='='&&i+2<src.length&&/^[0-9a-f]{2}$/i.test(src.slice(i+1,i+3))){
      out[w++]=parseInt(src.slice(i+1,i+3),16);i+=2;
    }else out[w++]=src.charCodeAt(i)&0xff;
  }
  return out.subarray(0,w);
}

function decodeRfc2047(raw){
  if(typeof raw!=='string'||!raw.includes('=?'))return String(raw||'');
  const joined=raw.replace(/(\?=)[ \t\r\n]+(=\?)/g,'$1$2');
  const tokenRe=/=\?([^?]+)\?([bBqQ])\?([^?]*)\?=/g;
  let out='',last=0,runCharset='',runChunks=[];
  const flush=()=>{
    if(!runChunks.length)return;
    out+=decodeBytes(Buffer.concat(runChunks),runCharset);
    runChunks=[];runCharset='';
  };
  for(const m of joined.matchAll(tokenRe)){
    if(m.index>last){flush();out+=joined.slice(last,m.index);}
    const cs=normalizeCharset(m[1]),enc=m[2].toUpperCase(),payload=m[3];
    const bytes=enc==='B'?Buffer.from(payload.replace(/\s+/g,''),'base64'):decodeQuotedPrintable(payload,true);
    if(runCharset&&runCharset!==cs)flush();
    runCharset=cs;runChunks.push(bytes);
    last=m.index+m[0].length;
  }
  flush();
  return out+joined.slice(last);
}

function parseHeaders(rawLatin){
  const unfolded=String(rawLatin||'').replace(/\r?\n([ \t]+)/g,' ');
  const map=Object.create(null);
  for(const line of unfolded.split(/\r?\n/)){
    const idx=line.indexOf(':');
    if(idx<=0)continue;
    const k=line.slice(0,idx).trim().toLowerCase();
    const v=line.slice(idx+1).trim();
    map[k]=map[k]?map[k]+' '+v:v;
  }
  return map;
}

function headerParam(value,name){
  if(!value)return '';
  const re=new RegExp('(?:^|;)\\s*'+name+'\\*?\\s*=\\s*(?:"([^"]*)"|\'([^\']*)\'|([^;\\s]+))','i');
  const m=re.exec(value);
  const raw=(m?.[1]??m?.[2]??m?.[3]??'').trim();
  const rfc2231=/^([^']+)'[^']*'(.*)$/.exec(raw);
  if(rfc2231){
    try{return decodeURIComponent(rfc2231[2]);}catch{return rfc2231[2];}
  }
  return decodeRfc2047(raw);
}

function decodeTransferBytes(buf,encoding){
  const enc=String(encoding||'').trim().toLowerCase();
  if(enc==='base64'){
    return Buffer.from(buf.toString('latin1').replace(/[^A-Za-z0-9+/=]/g,''),'base64');
  }
  if(enc==='quoted-printable'){
    return decodeQuotedPrintable(buf.toString('latin1'),false);
  }
  return buf;
}

function htmlToText(html){
  return String(html||'')
    .replace(/<!--[\s\S]*?-->/g,' ')
    .replace(/<(?:style|script|head|svg|noscript)\b[\s\S]*?<\/(?:style|script|head|svg|noscript)>/gi,' ')
    .replace(/<br\s*\/?>/gi,'\n')
    .replace(/<\/(?:p|div|tr|li|h[1-6]|table|section|article|blockquote|header|footer)>/gi,'\n')
    .replace(/<\/(?:td|th|span)>/gi,' ')
    .replace(/<[^>]+>/g,' ')
    .replace(/&nbsp;/gi,' ')
    .replace(/&amp;/gi,'&')
    .replace(/&lt;/gi,'<')
    .replace(/&gt;/gi,'>')
    .replace(/&quot;/gi,'"')
    .replace(/&apos;|&#39;/gi,"'")
    .replace(/&#(\d{1,7});/g,(_,n)=>{const cp=Number(n);return cp>0&&cp<=0x10ffff?String.fromCodePoint(cp):' ';})
    .replace(/&#x([0-9a-f]{1,6});/gi,(_,h)=>{const cp=parseInt(h,16);return cp>0&&cp<=0x10ffff?String.fromCodePoint(cp):' ';});
}

function splitHeaderBody(partBuf){
  const s=partBuf.toString('latin1');
  const crlf=s.indexOf('\r\n\r\n');
  if(crlf>=0)return [s.slice(0,crlf),partBuf.subarray(crlf+4)];
  const lf=s.indexOf('\n\n');
  if(lf>=0)return [s.slice(0,lf),partBuf.subarray(lf+2)];
  return ['',partBuf];
}

function extractMimeBody(headers,bodyBuf,depth=0){
  if(!bodyBuf?.length||depth>3)return '';
  const ct=headers['content-type']||'text/plain; charset=utf-8';
  const mime=(ct.split(';')[0]||'text/plain').trim().toLowerCase();
  const charset=headerParam(ct,'charset')||'utf-8';
  const cte=headers['content-transfer-encoding']||'';
  if(mime.startsWith('multipart/')){
    const boundary=headerParam(ct,'boundary');
    if(!boundary)return '';
    const raw=bodyBuf.toString('latin1'),delim='--'+boundary;
    const plain=[],html=[];
    let pos=raw.indexOf(delim);
    let count=0;
    while(pos>=0&&count<10){
      pos+=delim.length;
      if(raw.slice(pos,pos+2)==='--')break;
      if(raw.slice(pos,pos+2)==='\r\n')pos+=2;
      else if(raw[pos]==='\n')pos+=1;
      const next=raw.indexOf(delim,pos);
      const end=next>=0?next:raw.length;
      let trimEnd=end;
      if(raw.slice(trimEnd-2,trimEnd)==='\r\n')trimEnd-=2;
      else if(raw[trimEnd-1]==='\n')trimEnd-=1;
      const partBuf=bodyBuf.subarray(pos,Math.max(pos,trimEnd));
      const [hStr,bBuf]=splitHeaderBody(partBuf);
      const subHeaders=parseHeaders(hStr);
      const subType=((subHeaders['content-type']||'text/plain').split(';')[0]||'').trim().toLowerCase();
      const text=extractMimeBody(subHeaders,bBuf,depth+1);
      if(text){if(subType==='text/html')html.push(text);else plain.push(text);}
      if(next<0)break;
      pos=next;count++;
    }
    return [...plain,...html].join('\n');
  }
  if(!mime.startsWith('text/')&&mime!=='')return '';
  const decodedBytes=decodeTransferBytes(bodyBuf,cte);
  const text=decodeBytes(decodedBytes,charset);
  if(mime==='text/html')return htmlToText(text);
  if(/<(?:html|body|div|table|span|p)\b/i.test(text))return text+'\n'+htmlToText(text);
  return text;
}

function parseMailMessage(headerBuf,bodyBuf){
  const headers=parseHeaders(decodeBytes(headerBuf,'latin1'));
  const subject=decodeRfc2047(headers.subject||'').trim();
  const from=decodeRfc2047(headers.from||'').trim();
  const text=extractMimeBody(headers,bodyBuf,0);
  return {subject,from,text};
}

/* ---------------- 只读 IMAP/TLS 会话 ---------------- */
function friendlyImapError(err){
  const msg=String(err?.message||err||'');
  if(/Unsafe Login/i.test(msg))return '服务器拒绝连接：请先在邮箱网页版开启 IMAP/SMTP 服务';
  if(/AUTHENTICATIONFAILED|Invalid credentials|auth|login|password|535|授权码|密码/i.test(msg))
    return '认证失败：请填写邮箱开启 IMAP 后生成的「客户端授权码 / 应用专用密码」，而非登录密码';
  if(/ENOTFOUND|EAI_AGAIN/i.test(msg))return '无法解析服务器域名，请检查邮箱后缀或自定义 IMAP 地址';
  if(/ECONNREFUSED|ETIMEDOUT|ECONNRESET|timeout|超时/i.test(msg))
    return '连接超时：请检查 IMAP 地址与 993 端口，若杀毒软件弹出联网拦截请选择允许';
  if(/CERT_|certificate|SSL|TLS/i.test(msg))return 'TLS 证书校验未通过，请确认服务器地址与 SSL 端口（通常为 993）';
  return msg.slice(0,96)||'连接邮箱服务器失败';
}

function isAuthFailure(err){
  return /AUTHENTICATIONFAILED|Invalid credentials|LOGIN failed|auth.*fail|password|授权码|认证失败/i.test(String(err?.message||err||''));
}

class ImapSession{
  constructor(opts){
    this.opts=opts;
    this.socket=null;
    this.buf=Buffer.alloc(0);
    this.seq=0;
    this.pending=null;
    this.idleState=null;
    this.closed=false;
    this.capabilities=new Set();
  }
  connect(timeoutMs=12000){
    return new Promise((resolve,reject)=>{
      const {host,port=993,tlsOptions={}}=this.opts;
      let greeted=false;
      const timer=setTimeout(()=>{this.close();reject(new Error('连接服务器超时'));},timeoutMs);
      const sock=tls.connect({
        host,port,servername:tlsOptions.servername??host,
        minVersion:'TLSv1.2',rejectUnauthorized:true,...tlsOptions
      });
      this.socket=sock;
      sock.setKeepAlive(true,45000);
      sock.on('data',chunk=>{
        if(this.closed)return;
        this.buf=this.buf.length?Buffer.concat([this.buf,chunk]):chunk;
        if(this.buf.length>524288){this.close();return;}
        if(!greeted){
          const rec=this._readRecord();
          if(!rec)return;
          greeted=true;clearTimeout(timer);
          if(/^\* (?:OK|PREAUTH)\b/i.test(rec.head))resolve(rec.head);
          else{this.close();reject(new Error('IMAP 服务不可用：'+rec.head));}
        }
        this._drain();
      });
      sock.once('error',err=>{
        clearTimeout(timer);
        if(!greeted)reject(err);
        this._failActive(err);
        this.close();
      });
      sock.once('close',()=>{
        clearTimeout(timer);
        if(!greeted)reject(new Error('连接已关闭'));
        this._failActive(new Error('连接已断开'));
        this.closed=true;
      });
    });
  }
  _readRecord(){
    const idx=this.buf.indexOf('\r\n');
    if(idx<0)return null;
    let pos=idx+2;
    const head=this.buf.subarray(0,idx).toString('latin1');
    const parts=[];
    let curLabel=head;
    let lit=/\{(\d+)\}$/.exec(curLabel);
    while(lit){
      const len=Number(lit[1]);
      if(!Number.isSafeInteger(len)||len<0||len>262144)throw new Error('IMAP 响应长度异常');
      if(this.buf.length<pos+len)return null;
      const nextIdx=this.buf.indexOf('\r\n',pos+len);
      if(nextIdx<0)return null;
      const bytes=Buffer.from(this.buf.subarray(pos,pos+len));
      parts.push({label:curLabel,bytes});
      curLabel=this.buf.subarray(pos+len,nextIdx).toString('latin1');
      pos=nextIdx+2;
      lit=/\{(\d+)\}$/.exec(curLabel);
    }
    this.buf=this.buf.subarray(pos);
    return {head,parts,tail:parts.length?curLabel:''};
  }
  _drain(){
    while(!this.closed&&this.buf.length){
      let rec;
      try{rec=this._readRecord();}catch(err){this._failActive(err);this.close();return;}
      if(!rec)return;
      if(this.idleState){
        const st=this.idleState;
        if(rec.head.startsWith('+')){st.ready=true;if(st.stopRequested)this._endIdle();continue;}
        if(/^\* \d+ EXISTS\b/i.test(rec.head)){st.exists=true;this._endIdle();continue;}
        if(rec.head.startsWith(st.tag+' ')){
          clearTimeout(st.timer);clearTimeout(st.doneTimer);
          this.idleState=null;st.resolve({exists:st.exists});continue;
        }
        continue;
      }
      if(this.pending){
        const p=this.pending;
        if(rec.head.startsWith(p.tag+' ')){
          clearTimeout(p.timer);this.pending=null;
          const m=/^(OK|NO|BAD)\b\s*(.*)$/i.exec(rec.head.slice(p.tag.length+1));
          const status=(m?.[1]||'BAD').toUpperCase(),rest=m?.[2]||'';
          p.resolve({status,rest,untagged:p.untagged});
        }else{
          p.untagged.push(rec);
        }
      }
    }
  }
  _failActive(err){
    if(this.pending){clearTimeout(this.pending.timer);const p=this.pending;this.pending=null;p.reject(err);}
    if(this.idleState){clearTimeout(this.idleState.timer);clearTimeout(this.idleState.doneTimer);const s=this.idleState;this.idleState=null;s.reject(err);}
  }
  cmd(line,timeoutMs=12000){
    if(this.closed||!this.socket)return Promise.reject(new Error('连接未就绪'));
    const tag='A'+(++this.seq);
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{this.pending=null;this.close();reject(new Error('命令响应超时'));},timeoutMs);
      this.pending={tag,untagged:[],timer,resolve,reject};
      this.socket.write(tag+' '+line+'\r\n');
    });
  }
  idle(maxMs=600000){
    if(this.closed||!this.socket)return Promise.reject(new Error('连接未就绪'));
    const tag='IDL'+(++this.seq);
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>this._endIdle(),maxMs);
      timer.unref?.();
      this.idleState={tag,ready:false,doneSent:false,stopRequested:false,exists:false,timer,doneTimer:null,resolve,reject};
      this.socket.write(tag+' IDLE\r\n');
    });
  }
  _endIdle(){
    const st=this.idleState;
    if(!st||this.closed)return;
    st.stopRequested=true;
    if(!st.ready||st.doneSent)return;
    st.doneSent=true;
    clearTimeout(st.timer);
    st.doneTimer=setTimeout(()=>{if(this.idleState===st){this.idleState=null;this.close();st.reject(new Error('IDLE 结束超时'));}},8000);
    st.doneTimer.unref?.();
    this.socket.write('DONE\r\n');
  }
  close(){
    if(this.closed)return;
    this.closed=true;
    this._failActive(new Error('连接已关闭'));
    try{this.socket?.destroy();}catch{}
    this.socket=null;this.buf=Buffer.alloc(0);
  }
}

async function openReadOnlyInbox(opts){
  const session=new ImapSession(opts);
  await session.connect(12000);
  const capRes=await session.cmd('CAPABILITY');
  for(const u of capRes.untagged){
    const m=/^\* CAPABILITY\s+(.+)$/i.exec(u.head);
    if(m)for(const token of m[1].trim().split(/\s+/))session.capabilities.add(token.toUpperCase());
  }
  const loginRes=await session.cmd('LOGIN '+imapQuote(opts.email)+' '+imapQuote(opts.secret),15000);
  for(const u of [...loginRes.untagged,{head:loginRes.rest}]){
    const m=/CAPABILITY\s+([^\]]+)/i.exec(u.head||'');
    if(m)for(const token of m[1].trim().split(/\s+/))session.capabilities.add(token.toUpperCase());
  }
  if(loginRes.status!=='OK'){
    session.close();
    throw new Error('AUTHENTICATIONFAILED '+loginRes.rest);
  }
  // 网易 163 / 126 / yeah 要求登录后声明 RFC 2971 客户端身份，未支持该扩展的服务端忽略返回即可
  await session.cmd('ID ("name" "XingXu" "version" "1.5.0" "vendor" "XingXu")',8000).catch(()=>null);
  const exam=await session.cmd('EXAMINE INBOX',12000);
  if(exam.status!=='OK'){
    session.close();
    throw new Error('EXAMINE failed: '+exam.rest);
  }
  let exists=0,uidNext=0;
  for(const u of exam.untagged){
    const ex=/^\* (\d+) EXISTS\b/i.exec(u.head);if(ex)exists=Number(ex[1]);
    const un=/UIDNEXT\s+(\d+)/i.exec(u.head);if(un)uidNext=Number(un[1]);
  }
  return {session,exists,uidNext};
}

async function queryMaxUid(session,exists,uidNext){
  if(uidNext>1)return uidNext-1;
  if(exists<=0)return 0;
  const r=await session.cmd('UID FETCH * (UID)',10000);
  let max=0;
  for(const u of r.untagged){
    const m=/\bUID\s+(\d+)/i.exec(u.head+' '+u.tail);
    if(m)max=Math.max(max,Number(m[1]));
  }
  return max;
}

async function fetchNewMessages(session,afterUid){
  const search=await session.cmd('UID SEARCH UID '+(afterUid+1)+':*',10000);
  if(search.status!=='OK')return {lastUid:afterUid,messages:[]};
  const uids=[];
  for(const u of search.untagged){
    const m=/^\* SEARCH\s+(.+)$/i.exec(u.head);
    if(m)for(const s of m[1].trim().split(/\s+/)){
      const n=Number(s);if(Number.isSafeInteger(n)&&n>afterUid)uids.push(n);
    }
  }
  uids.sort((a,b)=>a-b);
  if(!uids.length)return {lastUid:afterUid,messages:[]};
  const lastUid=uids[uids.length-1];
  const recent=uids.slice(-3);
  const messages=[];
  for(const uid of recent){
    const f=await session.cmd(`UID FETCH ${uid} (UID INTERNALDATE BODY.PEEK[HEADER.FIELDS (SUBJECT FROM DATE CONTENT-TYPE CONTENT-TRANSFER-ENCODING)] BODY.PEEK[TEXT]<0.32768>)`,12000);
    if(f.status!=='OK')continue;
    for(const rec of f.untagged){
      if(!/^\* \d+ FETCH\b/i.test(rec.head))continue;
      const meta=rec.head+' '+rec.parts.map(p=>p.label).join(' ')+' '+rec.tail;
      const dateMatch=/INTERNALDATE\s+"([^"]+)"/i.exec(meta);
      if(dateMatch){
        const ts=Date.parse(dateMatch[1]);
        if(Number.isFinite(ts)&&Date.now()-ts>180000)continue;
      }
      let headerBuf=Buffer.alloc(0),bodyBuf=Buffer.alloc(0);
      for(const p of rec.parts){
        if(/BODY\[HEADER/i.test(p.label))headerBuf=p.bytes;
        else if(/BODY\[TEXT\]/i.test(p.label))bodyBuf=p.bytes;
      }
      if(!bodyBuf.length){
        const inline=/BODY\[TEXT\][^\r\n"]*"((?:\\.|[^"\\])*)"/i.exec(meta);
        if(inline)bodyBuf=Buffer.from(inline[1].replace(/\\(["\\])/g,'$1'),'latin1');
      }
      messages.push({uid,headerBuf,bodyBuf});
    }
  }
  return {lastUid,messages};
}

class AccountWatcher{
  constructor(account,secretStore,tlsOptions,onStatus,onMailOtp){
    this.account=account;
    this.secretStore=secretStore;
    this.tlsOptions=tlsOptions;
    this.onStatus=onStatus;
    this.onMailOtp=onMailOtp;
    this.stopped=false;
    this.session=null;
    this.waitTimer=null;
    this.waitResolve=null;
    this.lastUid=null;
    this.offlineSince=0;
  }
  signature(){return `${this.account.email}|${this.account.host}|${this.account.port}|${this.account.enabled}`;}
  start(){
    this.stopped=false;
    this._loop();
  }
  stop(){
    this.stopped=true;
    clearTimeout(this.waitTimer);this.waitTimer=null;
    const wake=this.waitResolve;this.waitResolve=null;wake?.();
    this.session?.close();this.session=null;
  }
  _sleep(ms){
    return new Promise(resolve=>{
      if(this.stopped){resolve();return;}
      this.waitResolve=()=>{this.waitResolve=null;resolve();};
      this.waitTimer=setTimeout(()=>{this.waitTimer=null;this.waitResolve=null;resolve();},ms);
      this.waitTimer.unref?.();
    });
  }
  async _loop(){
    let backoff=3000;
    while(!this.stopped){
      let secret=this.secretStore.get(this.account.id);
      if(!secret){
        this.onStatus(this.account.id,{state:'error',detail:'需重新填写授权码'});
        return;
      }
      this.onStatus(this.account.id,{state:'connecting',detail:'正在连接…'});
      try{
        const opened=await openReadOnlyInbox({
          host:this.account.host,port:this.account.port,email:this.account.email,secret,tlsOptions:this.tlsOptions
        });
        secret='';
        if(this.stopped){opened.session.close();return;}
        this.session=opened.session;
        const maxUid=await queryMaxUid(this.session,opened.exists,opened.uidNext);
        if(this.lastUid==null||(this.offlineSince&&Date.now()-this.offlineSince>300000)){
          this.lastUid=maxUid;
        }else if(maxUid>this.lastUid){
          await this._checkNew();
        }
        this.offlineSince=0;backoff=3000;
        const useIdle=this.session.capabilities.has('IDLE');
        this.onStatus(this.account.id,{state:'ready',detail:useIdle?'实时待命中':'轮询待命中'});
        while(!this.stopped&&!this.session.closed){
          if(useIdle){
            const r=await this.session.idle(600000);
            if(this.stopped)break;
            if(r.exists)await this._checkNew();
            else await this.session.cmd('NOOP',8000);
          }else{
            await this._sleep(this.tlsOptions?.pollMs||20000);
            if(this.stopped)break;
            await this.session.cmd('NOOP',8000);
            await this._checkNew();
          }
        }
      }catch(err){
        secret='';
        this.session?.close();this.session=null;
        if(this.stopped)return;
        if(isAuthFailure(err)){
          this.onStatus(this.account.id,{state:'error',detail:friendlyImapError(err)});
          return;
        }
        if(!this.offlineSince)this.offlineSince=Date.now();
        this.onStatus(this.account.id,{state:'retrying',detail:friendlyImapError(err)});
        await this._sleep(backoff);
        backoff=Math.min(60000,backoff*2);
      }
    }
  }
  async _checkNew(){
    if(!this.session||this.stopped)return;
    const {lastUid,messages}=await fetchNewMessages(this.session,this.lastUid??0);
    this.lastUid=Math.max(this.lastUid??0,lastUid);
    for(const msg of messages){
      try{
        const parsed=parseMailMessage(msg.headerBuf,msg.bodyBuf);
        const code=extractMailOtp(parsed);
        if(code)this.onMailOtp({code,source:senderLabel(parsed.from,this.account.email),email:this.account.email});
      }finally{
        msg.headerBuf.fill(0);msg.bodyBuf.fill(0);
      }
    }
  }
}

class MailOtpManager{
  constructor({secretFile,onOtp,onStatus,tlsOptions,allowLocal=false}){
    this.secrets=new MailSecretStore(secretFile);
    this.onOtp=onOtp;
    this.onStatus=onStatus;
    this.tlsOptions=tlsOptions;
    this.allowLocal=allowLocal;
    this.watchers=new Map();
    this.statuses=new Map();
    this.recentCodes=new Map();
    this._statusQueued=false;
  }
  _notifyStatus(){
    if(this._statusQueued||!this.onStatus)return;
    this._statusQueued=true;
    queueMicrotask(()=>{this._statusQueued=false;this.onStatus?.();});
  }
  _setStatus(id,st){
    this.statuses.set(id,st);
    this._notifyStatus();
  }
  _emitOtp(payload){
    const now=Date.now();
    for(const [k,t] of this.recentCodes)if(now-t>60000)this.recentCodes.delete(k);
    if(this.recentCodes.has(payload.code))return;
    this.recentCodes.set(payload.code,now);
    this.onOtp?.(payload);
  }
  statusList(mailboxes=[]){
    return mailboxes.map(m=>({
      id:m.id,email:m.email,host:m.host,port:m.port,enabled:m.enabled,
      hasSecret:this.secrets.has(m.id),
      ...(this.statuses.get(m.id)||{state:m.enabled?'idle':'paused',detail:m.enabled?'待命':'已暂停'})
    }));
  }
  resolveServer(email,customHost,customPort){
    const e=String(email||'').trim();
    if(!validEmail(e))return {ok:false,error:'请输入有效的邮箱地址'};
    const inferred=inferImapServer(e);
    const host=String(customHost||'').trim().toLowerCase()||inferred?.host||'';
    if(!host)return {ok:false,error:'未能自动识别该邮箱服务商，请展开「自定义服务器」填写 IMAP 地址'};
    if(!validPublicHost(host,this.allowLocal))return {ok:false,error:'请输入有效的公网 IMAP 服务器域名'};
    const port=customPort==null||customPort===''?(inferred?.port||993):Number(customPort);
    if(!Number.isInteger(port)||port<1||port>65535)return {ok:false,error:'端口号需在 1–65535 之间（通常为 993）'};
    return {ok:true,email:e,host,port};
  }
  async verifyAccount({email,secret,host,port}){
    const srv=this.resolveServer(email,host,port);
    if(!srv.ok)return srv;
    const cleanSecret=typeof secret==='string'?secret.trim():'';
    if(!cleanSecret||cleanSecret.length>256||/[\r\n\x00]/.test(cleanSecret))return {ok:false,error:'请填写有效的邮箱客户端授权码'};
    let session=null;
    try{
      const opened=await openReadOnlyInbox({host:srv.host,port:srv.port,email:srv.email,secret:cleanSecret,tlsOptions:this.tlsOptions});
      session=opened.session;
      await session.cmd('LOGOUT',4000).catch(()=>null);
      return {ok:true,email:srv.email,host:srv.host,port:srv.port};
    }catch(err){
      return {ok:false,error:friendlyImapError(err)};
    }finally{
      session?.close();
    }
  }
  async testSaved(mailbox){
    if(!mailbox)return {ok:false,error:'未找到该邮箱配置'};
    const secret=this.secrets.get(mailbox.id);
    if(!secret)return {ok:false,error:'本机未找到该邮箱授权码，请重新绑定'};
    const res=await this.verifyAccount({email:mailbox.email,secret,host:mailbox.host,port:mailbox.port});
    if(res.ok){
      const w=this.watchers.get(mailbox.id);
      if(w){w.stop();this.watchers.delete(mailbox.id);}
    }
    return res;
  }
  saveSecret(id,secret){this.secrets.set(id,secret.trim());}
  removeSecret(id){
    const w=this.watchers.get(id);
    if(w){w.stop();this.watchers.delete(id);}
    this.statuses.delete(id);
    this.secrets.delete(id);
  }
  clearAll(){
    this.stopAll();
    this.statuses.clear();
    this.secrets.clear();
  }
  stopAll(){
    for(const w of this.watchers.values())w.stop();
    this.watchers.clear();
  }
  sync(mailboxes=[],active=false){
    const validIds=new Set(mailboxes.map(m=>m.id));
    for(const [id,w] of this.watchers){
      const cur=mailboxes.find(m=>m.id===id);
      if(!active||!cur||!cur.enabled||w.signature()!==`${cur.email}|${cur.host}|${cur.port}|${cur.enabled}`){
        w.stop();this.watchers.delete(id);
      }
    }
    for(const id of this.statuses.keys())if(!validIds.has(id))this.statuses.delete(id);
    if(!active){
      for(const m of mailboxes)this.statuses.set(m.id,{state:m.enabled?'idle':'paused',detail:m.enabled?'待命':'已暂停'});
      this._notifyStatus();
      return;
    }
    for(const m of mailboxes){
      if(!m.enabled){
        this.statuses.set(m.id,{state:'paused',detail:'已暂停'});
        continue;
      }
      if(!this.secrets.has(m.id)){
        this.statuses.set(m.id,{state:'error',detail:'需重新填写授权码'});
        continue;
      }
      if(!this.watchers.has(m.id)){
        const watcher=new AccountWatcher(m,this.secrets,this.tlsOptions,(id,st)=>this._setStatus(id,st),p=>this._emitOtp(p));
        this.watchers.set(m.id,watcher);
        watcher.start();
      }
    }
    this._notifyStatus();
  }
   randomId(){return 'mb_'+crypto.randomBytes(6).toString('hex');}
}

module.exports={
  PROVIDERS,inferImapServer,validEmail,validPublicHost,
  dpapiEncrypt,dpapiDecrypt,MailSecretStore,
  decodeRfc2047,parseMailMessage,MailOtpManager
};
