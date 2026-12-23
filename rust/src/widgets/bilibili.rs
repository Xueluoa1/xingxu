//! Serial reader. Never persist a QR token or expose the session to a renderer.
use super::{http,Context,Request};
use crate::{config::now,native,vault::{Entry,Secret}};
use serde_json::{Value,json};
use base64::{Engine,engine::general_purpose::STANDARD};
use std::{time::Duration,sync::Mutex};

const API:&str="api.bilibili.com";
const MSG:&str="api.vc.bilibili.com";
const LOGIN:&str="passport.bilibili.com";
const TYPES:[&str;5]=["reply","at","private","like","system"];
const LABELS:[&str;5]=["回复","@我","私信","点赞","系统"];
const PAGES:[&str;5]=["reply","at","whisper","love","system"];
const RISK:&str="B 站限制访问，已暂停请求并延长重试间隔";
const INVALID:&str="B 站返回格式异常";
const EXPIRED:&str="登录已失效，请重新扫码";
const NET:&str="连接 B 站失败";
type Result<T>=std::result::Result<T,&'static str>;
static SERIAL:Mutex<()>=Mutex::new(());
fn text(v:&Value)->&str{v.as_str().unwrap_or("")}
fn num(v:&Value)->u64{v.as_u64().unwrap_or_default()}
fn has(p:&Value,k:&str)->bool{p["categories"].as_array().is_some_and(|v|v.iter().any(|x|x==k))}
pub fn normalize(p:&Value)->Value{
 let categories:Vec<_>=TYPES.into_iter().filter(|k|has(p,k)).collect();
 json!({"enabled":p["enabled"]==true,"consented":p["consented"]==true,
 "pollSeconds":p["pollSeconds"].as_u64().unwrap_or(120).clamp(60,600),
 "autoSign":p["enabled"]==true&&p["autoSign"]==true,"categories":categories})
}
pub fn sensitive(old:&Value,new:&Value)->bool{
 (new["autoSign"]==true&&old["autoSign"]!=true)||TYPES.iter().any(|k|has(new,k)&&!has(old,k))
}
fn day(ms:u64)->u64{(ms+28_800_000)/86_400_000}
fn backoff(strikes:u64)->u64{(600_000u64<<strikes.min(6)).min(21_600_000)}
fn entry(c:&Context,key:&str)->Result<Entry>{Entry::new(&c.profile,"bilibili",key)}
fn saved(e:&Entry)->Value{e.read().ok().and_then(|s|serde_json::from_slice(&s.0).ok()).unwrap_or_else(||json!({}))}
fn save(e:&Entry,v:&Value)->Result<()>{e.write(Secret(serde_json::to_vec(v).map_err(|_|INVALID)?))}
fn check(c:&Context)->Result<()> {if c.stop.stopped(){Err("组件已停用")}else{Ok(())}}
fn cookie(headers:&[String])->Result<Secret<Vec<u8>>>{
 let mut out=Secret(Vec::with_capacity(4096));
 for key in ["SESSDATA","bili_jct","DedeUserID"]{
 let token=headers.iter().filter_map(|h|h.split(';').next()?.trim().split_once('=')).find(|(k,v)|*k==key&&!v.is_empty()).ok_or(INVALID)?.1;
 if token.len()>1024||!token.bytes().all(|b|b.is_ascii_graphic()&&!matches!(b,b','|b'"'|b'\\'))|| (key=="DedeUserID"&&token.parse::<u64>().unwrap_or(0)==0){return Err(INVALID)}
 if !out.0.is_empty(){out.0.extend_from_slice(b"; ")}
 out.0.extend_from_slice(key.as_bytes());out.0.push(b'=');out.0.extend_from_slice(token.as_bytes());
 }
 Ok(out)
}
fn uid(c:&Context)->Option<u64>{
 let cookie=entry(c,"session").ok()?.read().ok()?;
 std::str::from_utf8(&cookie.0).ok()?.rsplit_once("DedeUserID=")?.1.parse().ok()
}
fn validate(status:u32,code:i64)->Result<()>{
 if matches!(status,403|412|429)||matches!(code,-352|-412|-403|-509|-799|-401|-351|412|429){return Err(RISK)}
 if code == -101 || status==401{return Err(EXPIRED)}
 if status!=200||code!=0{return Err(NET)}
 Ok(())
}
fn fetch(c:&Context,h:&str,path:&str)->Result<http::Response>{
 check(c)?;
 let mut headers=vec![("Referer","https://www.bilibili.com/")];
 let session;
 if matches!(h,API|MSG){
 session=entry(c,"session")?.read()?;
 headers.push(("Cookie",std::str::from_utf8(&session.0).map_err(|_|INVALID)?));
 }
 let r=http::raw(c,"GET",h,path,&headers,&[]).map_err(|_|NET)?;
 check(c)?;validate(r.status,0)?;
 Ok(r)
}
fn decode(r:&http::Response)->Result<Value>{
 let mut v:Value=serde_json::from_slice(&r.body).map_err(|_|INVALID)?;
 let status=v["code"].as_i64().ok_or(INVALID).and_then(|n|validate(r.status,n));
 if let Err(e)=status{super::wipe_data(&mut v);return Err(e)}
 let data=v["data"].take();if !data.is_object(){let mut data=data;super::wipe_data(&mut data);return Err(INVALID)} Ok(data)
}
fn get(c:&Context,h:&str,path:&str)->Result<Value>{decode(&fetch(c,h,path)?)}
fn avatar(c:&Context,url:&str)->Result<String>{
 let Some((h,path))=url.split_once("://").and_then(|(_,s)|s.split_once('/')) else{return Ok(String::new())};
 if !matches!(h,"i0.hdslb.com"|"i1.hdslb.com"|"i2.hdslb.com")||path.len()>160||!path.starts_with("bfs/")||path.contains("..")||!path.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-/".contains(&b)){return Ok(String::new())}
 let r=fetch(c,h,&format!("/{path}@64w_64h.jpg"))?;
 if r.body.len()>32768||!r.body.starts_with(&[255,216,255]){return Ok(String::new())}
 Ok(format!("data:image/jpeg;base64,{}",STANDARD.encode(&r.body)))
}
fn maybe_avatar(c:&Context,url:&str)->Result<String>{match avatar(c,url){Err(RISK)=>Err(RISK),r=>Ok(r.unwrap_or_default())}}
fn expire_session(data: &mut Value) {
    // Keep the vault entry until explicit removal or successful replacement.
    *data = json!({"login":false,"expired":true,"status":EXPIRED});
}
#[test]
fn expired_login_allows_new_qr_without_exposing_stale_messages(){
    let mut data=json!({"login":true,"items":[1],"avatar":"old","counts":{"reply":4}});
    expire_session(&mut data);
    assert_eq!(data["login"],false);
    assert_eq!(data["expired"],true);
    assert!(data.get("items").is_none());
    assert_eq!(validate(401,0),Err(EXPIRED));
    assert_eq!(validate(429,0),Err(RISK));
    assert_eq!(validate(503,0),Err(NET));
}

struct Ticket{key:Secret<String>,expires:u64,next:u64}
// The QR payload points at the account site. Generation and polling still
// use the passport API and never follow a URL from the response.
fn qr_target(url:&str)->bool{
 url.len()<=700 && !url.contains(['\\','\r','\n','\t',' ']) &&
 ["https://account.bilibili.com/","https://passport.bilibili.com/"].iter()
    .any(|base|url.strip_prefix(base).is_some_and(|path|!path.is_empty()&&!path.starts_with('/')))
}
fn qr(c:&Context)->Result<(Ticket,Value)>{
 let mut d=get(c,LOGIN,"/x/passport-login/web/qrcode/generate?source=main-fe-header")?;
 let mut take=|name:&str|match d[name].take(){Value::String(s)=>Ok(Secret(s)),_=>Err(INVALID)};
 let key=take("qrcode_key")?;
 let url=take("url")?;
 if !qr_target(&url.0)||key.0.is_empty()||key.0.len()>128||!key.0.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return Err(INVALID)}
 let code=qrcode::QrCode::new(url.0.as_bytes()).map_err(|_|INVALID)?;
 let bits:String=code.to_colors().into_iter().map(|x|if x==qrcode::Color::Dark{'1'}else{'0'}).collect();
 Ok((Ticket{key,expires:now()+175000,next:now()+3500},json!({"ok":true,"size":code.width(),"bits":bits})))
}
#[derive(Debug,PartialEq)]
enum Scan{Waiting,Confirm,Done}
fn scan_state(code:i64)->Result<Scan>{
 match code{
  0=>Ok(Scan::Done),86101=>Ok(Scan::Waiting),86090=>Ok(Scan::Confirm),
  86038=>Err("二维码已失效，请重新生成"),
  n=>{validate(200,n)?;Err(INVALID)}
 }
}
fn scan(c:&Context,t:&mut Ticket)->Result<Scan>{
 if now()>=t.expires{return Err("二维码已失效")}
 if now()<t.next{return Ok(Scan::Waiting)}
 t.next=now()+3500;
 let path=Secret(format!("/x/passport-login/web/qrcode/poll?qrcode_key={}",t.key.0));
 let r=fetch(c,LOGIN,&path.0)?;
 let mut d=decode(&r)?;
 let code=d["code"].as_i64();
 super::wipe_data(&mut d);
 let state=scan_state(code.ok_or(INVALID)?)?;
 if state==Scan::Done{
  let session=cookie(&r.cookies).map_err(|_|"扫码已确认，但登录凭据不完整，请重新生成二维码")?;
  check(c)?;
  entry(c,"session")?.write(session)?;
 }
 Ok(state)
}

fn short(s:&str)->String{s.chars().filter(|ch|!ch.is_control()).take(90).collect()}
fn page(index:usize)->String{format!("https://message.bilibili.com/#/{}",PAGES[index])}
fn describe(i:usize,row:&Value)->Value{
 let mut link=page(i);
 let mut name=String::new();let mut detail=String::new();let mut face="";
 let last=&row["last_msg"];
 let id=if i==2{
 let talk=num(&row["talker_id"]);
 if talk>0 {link.push_str(&format!("/{talk}"));name=format!("UID {talk}");}
 if let Ok(data)=serde_json::from_str::<Value>(text(&last["content"])){detail=short(text(&data["content"]))}
 face=text(&row["face"]);
 num(&last["msg_seqno"])
 }else{
 let user=if row["user"].is_object(){&row["user"]}else{&row["users"][0]};
 name=short(text(&user["nickname"]));
 if name.is_empty(){name=short(text(&user["uname"]))}
 if user["avatar"].is_string(){face=text(&user["avatar"])}
 let item=&row["item"];
 for field in ["source_content","title","target_reply_content","description"]{
 detail=short(text(&item[field]));if !detail.is_empty(){break}
 }
 let uri=text(&item["uri"]);
 if let Some(path)=uri.strip_prefix("https://www.bilibili.com/video/").or_else(||uri.strip_prefix("http://www.bilibili.com/video/")){
 let vid=path.split(['?','#','/']).next().unwrap_or("");
 if (vid.starts_with("BV")||vid.starts_with("av"))&&(3..=24).contains(&vid.len())&&vid.bytes().all(|b|b.is_ascii_alphanumeric()){
 link=format!("https://www.bilibili.com/video/{vid}");
 let rid=num(&item["source_id"]);if rid>0&&i==0{link.push_str(&format!("#reply{rid}"))}
 }
 }
 num(&row["id"])
 };
 let title=if name.is_empty(){LABELS[i].to_string()}else{format!("{} · {name}",LABELS[i])};
 if detail.is_empty(){detail="点击前往消息中心查看".into()}
 json!({"id":format!("{}-{id}-{}",TYPES[i],num(&row["talker_id"])),"title":title,"detail":detail,"url":link,"face":face,"kind":TYPES[i]})
}
fn recent(c:&Context,i:usize)->Result<Vec<Value>>{
 let (h,path)=match i{
 0=>(API,"/x/msgfeed/reply?platform=web&build=0&mobi_app=web"),
 1=>(API,"/x/msgfeed/at?platform=web&build=0&mobi_app=web"),
 2=>(MSG,"/session_svr/v1/session_svr/get_sessions?session_type=1&group_fold=1&unfollow_fold=0&sort_rule=2"),
 3=>(API,"/x/msgfeed/like?platform=web&build=0&mobi_app=web"),
 _=>return Ok(vec![])
 };
 let d=get(c,h,path)?;
 let rows=match i{2=>&d["session_list"],3=>&d["latest"]["items"],_=>&d["items"]};
 Ok(rows.as_array().into_iter().flatten().filter(|r|i!=2||num(&r["unread_count"])>0).take(4).map(|r|describe(i,r)).collect())
}
fn offsets(prev:u64,amount:u64,read:u64)->u64{
 read.min(prev).saturating_sub(prev.saturating_sub(amount))
}
struct Worker<'a>{
 c:&'a Context,
 ticket:Option<Ticket>,
 limit:Value,
 ledger:Value,
 data:Value,
 next:u64,
}
impl<'a> Worker<'a>{
 fn new(c:&'a Context)->Result<Self>{
 let limit=saved(&entry(c,"limits")?);
 let mut s=Self{c,ticket:None,limit,ledger:json!({}),data:json!({}),next:u64::MAX};
 s.load()?; Ok(s)
 }
 fn load(&mut self)->Result<()>{
 self.ticket=None;self.next=u64::MAX;
 self.data=json!({"login":false});self.ledger=json!({});
 if let Some(id)=uid(self.c){
 self.ledger=saved(&entry(self.c,&format!("account{id}"))?);
 self.data=json!({"login":true,"uid":id.to_string(),"name":self.ledger["name"],"counts":{},"items":[]});
 self.next=num(&self.limit["poll"]);
 for k in TYPES{if has(&self.c.prefs,k){self.data["counts"][k]=json!(num(&self.ledger["raw"][k]).saturating_sub(num(&self.ledger["read"][k])));}}
 self.sign_label();
 }
 self.next=self.next.max(num(&self.limit["resume"]));Ok(())
 }
 fn commit(&self)->Result<()>{
 let key=format!("account{}",text(&self.data["uid"]));
 save(&entry(self.c,&key)?,&self.ledger)
 }
 fn publish(&mut self){
 self.c.publish(self.data.clone());self.data["alert"]=Value::Null;
 }
 fn sign_label(&mut self){
 self.data["sign"]=json!(if num(&self.ledger["attempt"])>=day(now()){if self.ledger["success"]==true{"今日已登录"}else{"今日未确认"}}else{"每日登录"});
 }
 fn sign(&mut self)->Result<()>{
 let today=day(now());
 if num(&self.ledger["attempt"])>=today{return Err("今天已尝试登录，不会重复请求")}
 // Reserve the one attempt before any request, even if the process exits.
 self.ledger["attempt"]=json!(today);self.ledger["success"]=json!(false);self.sign_label();self.commit()?;
 get(self.c,API,"/x/web-interface/nav")?;
 let rewards=get(self.c,API,"/x/member/web/exp/reward")?;
 self.ledger["success"]=json!(rewards["login"]==true||rewards["login"]==1);
 self.sign_label();self.commit()?;
 if self.ledger["success"]!=true{return Err("未确认登录奖励，今日不再尝试")} Ok(())
 }
 fn poll(&mut self)->Result<()>{
 let c=self.c;
 self.next=now()+num(&c.prefs["pollSeconds"]).clamp(60,600)*1000;
 self.limit["poll"]=json!(self.next);save(&entry(c,"limits")?,&self.limit)?;
 self.sign_label();
 if c.prefs["autoSign"]==true&&num(&self.ledger["attempt"])<day(now()){self.sign()?}
 if self.data["avatar"].is_null(){
 let nav=get(c,API,"/x/web-interface/nav")?;
 if nav["isLogin"]!=true{return Err(EXPIRED)}
 self.ledger["name"]=json!(short(text(&nav["uname"])));
 self.data["name"]=self.ledger["name"].clone();
 self.data["avatar"]=json!(maybe_avatar(c,text(&nav["face"]))?);
 }
 let p=&c.prefs;
 let d=if TYPES.iter().any(|k|*k!="private"&&has(p,k)){get(c,MSG,"/x/im/web/msgfeed/unread")?}else{Value::Null};
 let pm=if has(p,"private"){get(c,MSG,"/session_svr/v1/session_svr/single_unread")?}else{Value::Null};
 let mut changed=false;
 for (i,k) in TYPES.into_iter().enumerate(){
 if !has(p,k){continue}
 let amount=match i{2=>num(&pm["follow_unread"]).saturating_add(num(&pm["unfollow_unread"])),4=>num(&d["sys_msg"]),_=>num(&d[k])};
 let prev=num(&self.ledger["raw"][k]);let known=self.ledger["raw"][k].is_number();
 let read=offsets(prev,amount,num(&self.ledger["read"][k]));
 let unread=amount-read;
 let initial=self.data["items"].as_array().is_none_or(|v|!v.iter().any(|r|r["kind"]==k));
 if !known||amount!=prev||initial&&unread>0{
 let mut rows=if unread>0{match recent(c,i){Err(RISK)=>return Err(RISK),Err(EXPIRED)=>return Err(EXPIRED),v=>v.unwrap_or_default()}}else{vec![]};
 rows.retain(|r|self.ledger["seen"].as_array().is_none_or(|v|!v.contains(&r["id"])));
 rows.truncate(unread.min(4) as usize);
 if rows.is_empty()&&unread>0{rows.push(describe(i,&Value::Null))}
 if known&&amount>prev&&i<=2&&self.data["alert"].is_null(){
 if let Some(item)=rows.first(){let avatar=maybe_avatar(c,text(&item["face"]))?;
 self.data["alert"]=json!({"title":item["title"],"detail":item["detail"],"id":item["id"],"avatar":avatar});}
 }
 if let Some(items)=self.data["items"].as_array_mut(){items.retain(|r|r["kind"]!=k);items.splice(0..0,rows);}
 self.ledger["raw"][k]=json!(amount);self.ledger["read"][k]=json!(read);
 self.data["counts"][k]=json!(unread);changed=true;
 }
 }
 if changed{self.commit()?}
 if num(&self.limit["resume"])>0{self.limit["resume"]=json!(0);self.limit["strikes"]=json!(0);save(&entry(c,"limits")?,&self.limit)?;}
 self.data["status"]=Value::Null;
 Ok(())
 }
 fn mark(&mut self,id:&str,open:bool)->Result<()>{
 let items=self.data["items"].as_array_mut().ok_or("请登录")?;
 if let Some(i)=TYPES.iter().position(|k|*k==id){
 if open&&has(&self.c.prefs,id)&&native::open(&page(i)){return Ok(())}
 return Err("无法打开消息页")
 }
 let pos=items.iter().position(|r|r["id"]==id).ok_or("消息已更新")?;
 if open&&!native::open(text(&items[pos]["url"])){return Err("无法打开消息页")}
 let row=items.remove(pos);let k=text(&row["kind"]);
 let n=num(&self.data["counts"][k]).saturating_sub(1);
 self.data["counts"][k]=json!(n);
 self.ledger["read"][k]=json!(num(&self.ledger["raw"][k]).saturating_sub(n));
 if !self.ledger["seen"].is_array(){self.ledger["seen"]=json!([])}
 if let Some(seen)=self.ledger["seen"].as_array_mut(){seen.insert(0,json!(id));seen.truncate(50)}
 self.commit()
 }
 fn command(&mut self,r:&Request)->Result<Value>{
 let cc=r.role=="cc";
 let c=self.c;
 match r.action.as_str(){
 "open"|"read"=>self.mark(text(&r.data),r.action=="open")?,
 "logout" if cc=>{entry(c,"session")?.delete()?;self.load()?;}
 _ if now()<num(&self.limit["resume"])=>return Err(RISK),
 "sign" if self.data["login"]==true=>self.sign()?,
 "qr" if cc&&self.data["login"]!=true=>{
 if num(&self.limit["qr"])>now(){return Err("请稍后重新生成二维码")}
 self.limit["qr"]=json!(now()+15000);save(&entry(c,"limits")?,&self.limit)?;
 let (ticket,reply)=qr(c)?;self.ticket=Some(ticket);return Ok(reply)
 }
 "scan" if cc=>{
 let t=self.ticket.as_mut().ok_or("请重新扫码")?;
 match scan(c,t)?{
  Scan::Done=>{self.load()?;return Ok(json!({"ok":true,"done":true}))}
  Scan::Confirm=>return Ok(json!({"ok":true,"scanned":true})),
  Scan::Waiting=>{}
 }
 }
 "cancelQr" if cc=>self.ticket=None,
 _=>return Err("请先扫码登录"),
 }
 Ok(json!({"ok":true}))
 }
 fn fail(&mut self,msg:&str){
 self.data["status"]=json!(msg);
 if msg==RISK&&now()>=num(&self.limit["resume"]){
 let n=num(&self.limit["strikes"]);
 let resume=now()+backoff(n);self.limit["resume"]=json!(resume);
 self.limit["strikes"]=json!(n+1);self.ticket=None;
 self.next=self.next.max(resume);
 if entry(self.c,"limits").and_then(|e|save(&e,&self.limit)).is_err(){self.next=u64::MAX;}
 }
 if msg==EXPIRED{expire_session(&mut self.data);self.next=u64::MAX;}
 }
}
pub fn run(ctx:Context){
 let Ok(_guard)=SERIAL.lock() else{return};
 if ctx.stop.stopped(){return}
 let Ok(mut w)=Worker::new(&ctx) else{ctx.publish(json!({"error":"凭据库不可用"}));return};
 if num(&w.limit["resume"])>now(){w.fail(RISK)}
 w.publish();
 while !ctx.stop.stopped(){
 if now()>=w.next{
 if let Err(e)=w.poll(){w.fail(e)}
 w.publish();continue;
 }
 let r=if w.next==u64::MAX{match ctx.rx.recv(){Ok(r)=>r,Err(_)=>break}}
 else{match ctx.rx.recv_timeout(Duration::from_millis(w.next.saturating_sub(now()))){
 Ok(r)=>r,Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break}};
 if ctx.stop.stopped(){break}
 let result=w.command(&r).unwrap_or_else(|e|{w.fail(e);json!({"ok":false,"error":e})});
 if r.action!="scan"||result["done"]==true||result["ok"]!=true{w.publish()}
 ctx.reply(&r,result);
 }
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn prefs_filter_secrets_and_require_increased_scope(){
 let p=normalize(&json!({"SESSDATA":"secret","autoSign":false,"pollSeconds":1,"categories":["private","bogus","private"]}));
 assert_eq!(p["categories"],json!(["private"]));assert_eq!(p["pollSeconds"],60);
 assert!(p.get("SESSDATA").is_none());
 assert_eq!(normalize(&Value::Null)["pollSeconds"],120);
 assert_eq!(normalize(&json!({"pollSeconds":900}))["pollSeconds"],600);
 assert!(sensitive(&p,&json!({"autoSign":true})));
 assert!(sensitive(&p,&json!({"categories":["reply"]})));
 assert!(!sensitive(&p,&p));
 }
 #[test]
 fn qr_hosts_and_confirmation_states(){
 for h in ["passport.bilibili.com","account.bilibili.com"]{assert!(qr_target(&format!("https://{h}/h5/login?key=example")))}
 for url in ["http://account.bilibili.com/login","https://account.bilibili.com.evil.invalid/login",
             "https://account.bilibili.com@evil.invalid/login","https://account.bilibili.com:8080/login",
             "https://account.bilibili.com//evil.invalid","https://passport.bilibili.com/","file:///test"]{assert!(!qr_target(url))}
 assert_eq!(scan_state(86101),Ok(Scan::Waiting));assert_eq!(scan_state(86090),Ok(Scan::Confirm));
 assert_eq!(scan_state(0),Ok(Scan::Done));assert!(scan_state(86038).is_err());
 assert_eq!(scan_state(-412),Err(RISK));
 }
 #[test]
 fn session_uses_only_three_fields(){
 let mut h=vec!["bili_jct=abc; Path=/".into(),"DedeUserID=77; Secure".into(),"other=blocked".into()];
 assert!(cookie(&h).is_err());
 h.push("SESSDATA=a%2Cb=; HttpOnly".into());
 let Ok(result)=cookie(&h)else{panic!("valid session")};
 assert_eq!(result.0,b"SESSDATA=a%2Cb=; bili_jct=abc; DedeUserID=77");
 h[3]="SESSDATA=foo\r\ninjected".into();assert!(cookie(&h).is_err());
 }
 #[test]
 fn daily_clock_and_risk_pause(){
 assert_eq!(day(57_599_999),0);assert_eq!(day(57_600_000),1);
 assert_eq!(validate(412,0),Err(RISK));assert_eq!(validate(200,-352),Err(RISK));
 assert_eq!(validate(429,0),Err(RISK));assert_eq!(validate(200,-101),Err(EXPIRED));
 assert_eq!(backoff(1),backoff(0)*2);assert_eq!(backoff(1000),21600000);
 }
 #[test]
 fn read_offset_and_safe_deep_link(){
 assert_eq!(offsets(4,5,2),2);assert_eq!(offsets(4,3,2),1);assert_eq!(offsets(4,0,2),0);
 let mut row=json!({"item":{"uri":"https://www.bilibili.com/video/BV19x?a=a","source_id":9},"user":{"nickname":"小明"}});
 assert_eq!(describe(0,&row)["url"],"https://www.bilibili.com/video/BV19x#reply9");
 row["item"]["uri"]=json!("file:///C:/foo");assert_eq!(describe(0,&row)["url"],page(0));
 let pm=describe(2,&json!({"talker_id":3,"last_msg":{"content":"{\"content\":\"消息\"}"}}));
 assert_eq!(pm["detail"],"消息");assert_eq!(pm["url"],"https://message.bilibili.com/#/whisper/3");
 }
}
