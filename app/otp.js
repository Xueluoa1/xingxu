const keyword=/验证码|校验码|动态码|登录码|确认码|安全码|认证码|激活码|一次性密码|口令码|安全代码|verification\s*code|security\s*code|confirmation\s*code|authentication\s*code|login\s*code|access\s*code|one[- ]time\s*(?:password|passcode|code)|\b(?:otp|2fa|passcode)\b/gi;
const hasKeyword=new RegExp(keyword.source,'i');
const reject=/错误码|状态码|邮编|邮政编码|电话|手机号|客服|群号|订单号|流水号|运单号|快递|金额|优惠券|淘口令|房间号|端口号|版本|error\s*code|status\s*code|postal\s*code|zip\s*code|coupon|[$¥￥€£]/i;
const techToken=/^(?:utf8|html5|http2|ipv[46]|sha\d+|md5|base64|imap4|pop3|smtp\d*|tls\d+|win\d+|oauth2|mp[34]|h26[45]|2fa)$/i;
const unitAfter=/^\s*(?:分钟|小时|秒|天|年|月|日|px|pt|kb|mb|gb|ms|hz|%|\b(?:min|mins|minutes?|hours?|hrs?|sec|seconds?|days?|years?)\b)/i;

function normalizeText(value,maxLen=16384){
  if(typeof value!=='string'||!value)return '';
  return value.slice(0,maxLen).normalize('NFKC')
    .replace(/[\u200B-\u200F\u2060\uFEFF]/g,'')
    .replace(/[‐‑‒–—]/g,'-')
    .replace(/https?:\/\/\S+/gi,' ')
    .replace(/[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+/g,' ')
    .replace(/#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})\b/gi,' ');
}

function validCandidate(code,chunk,index,rawLen){
  if(!/\d/.test(code)||code.length<4||code.length>8||techToken.test(code))return false;
  const around=chunk.slice(Math.max(0,index-18),index+rawLen+14);
  if(reject.test(around))return false;
  const near=chunk.slice(Math.max(0,index-8),index+rawLen+8);
  if(/\b(?:\d{2,4}[-/年.]\d{1,2}(?:[-/月.]\d{1,4})?|\d{1,2}:\d{2})\b|\d\.\d/.test(near))return false;
  if(/^(?:19|20)\d{2}$/.test(code)&&/(?:©|copyright|年|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)\b)/i.test(around))return false;
  if(/^\d+$/.test(code)&&unitAfter.test(chunk.slice(index+rawLen,index+rawLen+10)))return false;
  return true;
}

function scanChunks(text,maxDist){
  let best=null;
  for(const rawChunk of text.split(/[。;；!！]|\n\s*\n\s*\n/)){
    const chunk=rawChunk.replace(/\s+/g,' ').trim();
    if(!chunk)continue;
    keyword.lastIndex=0;
    const keys=[...chunk.matchAll(keyword)];
    if(!keys.length)continue;
    for(const m of chunk.matchAll(/(?<![a-z\d_-])(?:\d{3,4}[- ]\d{3,4}|[a-z\d]{4,8})(?![a-z\d_-])/gi)){
      const code=m[0].replace(/[- ]/g,'');
      if(!validCandidate(code,chunk,m.index,m[0].length))continue;
      const dist=Math.min(...keys.map(k=>Math.max(0,m.index-k.index-k[0].length,k.index-m.index-m[0].length)));
      if(dist>maxDist)continue;
      const score=dist-(/^\d{6}$/.test(code)?2:0);
      if(!best||score<best.score)best={code,score};
    }
  }
  return best?.code||null;
}

function extractOtp(value){
  if(typeof value!=='string'||value.length>16384)return null;
  const text=normalizeText(value);
  if(!text)return null;
  // 先按单行精确匹配，再允许关键词换行后紧跟验证码的邮件排版
  const lineHit=scanChunks(text.replace(/\n/g,'。'),24);
  if(lineHit)return lineHit;
  return scanChunks(text,42);
}

function extractMailOtp({subject='',text=''}={}){
  const sub=normalizeText(subject,512),body=normalizeText(text,16384);
  const combined=[sub,body].filter(Boolean).join('\n');
  if(!combined)return null;
  const direct=extractOtp(combined);
  if(direct)return direct;
  if(!hasKeyword.test(combined))return null;
  for(const rawLine of body.split(/\r?\n/)){
    const line=rawLine.trim();
    if(!/^(?:\d{3,4}[- ]\d{3,4}|\d{4,8}|[A-Z\d]{5,8})$/.test(line))continue;
    const code=line.replace(/[- ]/g,'');
    if(/^(?:19|20)\d{2}$/.test(code))continue;
    if(validCandidate(code,line,0,line.length))return code;
  }
  return null;
}

function senderLabel(from='',fallback='邮箱'){
  const clean=String(from||'').replace(/[\x00-\x1f\x7f]/g,' ').trim();
  const named=/^"?([^"<]+?)"?\s*<([^>]+)>/.exec(clean);
  if(named){
    const label=named[1].trim().replace(/^['"]|['"]$/g,'');
    if(label&&!label.includes('@'))return label.slice(0,24);
    const domain=named[2].split('@')[1]?.trim();
    if(domain)return domain.slice(0,24);
  }
  const addr=/([^\s<>@]+@([^\s<>@]+))/.exec(clean);
  if(addr)return addr[2].slice(0,24);
  return (clean||fallback).slice(0,24);
}

module.exports={extractOtp,extractMailOtp,senderLabel};
