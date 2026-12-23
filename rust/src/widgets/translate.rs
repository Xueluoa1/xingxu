use super::{http,Context};
use crate::{native::wide,vault::{Entry,Secret}};
use serde_json::{json,Value};
use std::{ptr::null_mut, sync::atomic::{AtomicU32,Ordering::SeqCst}};
use windows_sys::Win32::{Foundation::*,System::{Threading::GetCurrentThreadId,SystemInformation::GetTickCount},UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};
mod capture;
pub use capture::temporary_copy;

fn field<'a>(p:&'a Value,k:&str)->&'a str {p[k].as_str().unwrap_or_default()}
fn base(s:&str)->Option<(&str,&str)>{
 let s=s.trim_end_matches('/').strip_prefix("https://")?;
 let (host,path)=s.split_at(s.find('/').unwrap_or(s.len()));
 (http::allowed_host(host)&&s.len()<256&&!path.contains("..")&&path.bytes().all(|b|b.is_ascii_alphanumeric()||b"/._-".contains(&b))).then_some((host,path))
}
pub fn normalize(p:&Value)->Value{
 let engine=match field(p,"engine"){e@("deepl"|"deepl-pro"|"openai")=>e,_=>"google"};
 let target=match field(p,"target"){s@("zh"|"en"|"ja"|"ko")=>s,_=>"auto"};
 let hotkey=p["hotkey"].as_str().unwrap_or("Alt+Q");
 let url=p["baseUrl"].as_str().unwrap_or("https://api.openai.com/v1");
 let model=p["model"].as_str().unwrap_or("gpt-4o-mini");
 json!({"enabled":p["enabled"]==true,"consented":p["consented"]==true,
 "selection":p["selection"]==true,"clipboardFallback":p["clipboardFallback"]==true,
 "engine":engine,"target":target,"hotkey":if parse(hotkey).is_some(){hotkey}else{""},
 "baseUrl":if base(url).is_some(){url.trim_end_matches('/')}else{""},
 "model":if model.len()<=96&&model.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-:/".contains(&b)){model}else{""}})
}
pub fn sensitive(old:&Value,new:&Value)->bool{
 ["selection","clipboardFallback"].iter().any(|&k|new[k]==true&&old[k]!=true)||new["engine"]!=old["engine"]||new["baseUrl"]!=old["baseUrl"]
}

fn parse(key:&str)->Option<(u32,u32)>{
 if key.len()>64{return None}
 let mut it=key.rsplit('+');
 let code=match it.next()?{
 k if k.len()==1&&k.as_bytes()[0].is_ascii_alphanumeric()=>k.as_bytes()[0].to_ascii_uppercase() as u32,
 k if k.starts_with('F')=>111+k[1..].parse::<u32>().ok().filter(|v|(1..=24).contains(v))?,
 "Space"=>32,"Enter"=>13,"Tab"=>9,"Backspace"=>8,"Escape"=>27,"Insert"=>45,"Delete"=>46,"Home"=>36,"End"=>35,"PageUp"=>33,"PageDown"=>34,"ArrowLeft"=>37,"ArrowRight"=>39,"ArrowUp"=>38,"ArrowDown"=>40,
 "Comma"=>188,"Period"=>190,"Minus"=>189,"Equal"=>187,"Slash"=>191,"Semicolon"=>186,"Quote"=>222,"BracketLeft"=>219,"BracketRight"=>221,"Backslash"=>220,"Backquote"=>192,
 k if k.starts_with("Numpad")=>96+k[6..].parse::<u32>().ok().filter(|v|*v<10)?,
 _=>return None};
 let mut mods=0;
 for m in it{let bit=match m{"Ctrl"=>MOD_CONTROL,"Alt"=>MOD_ALT,"Shift"=>MOD_SHIFT,"Win"=>MOD_WIN,_=>return None};if mods&bit!=0{return None}mods|=bit;}
 (mods!=0 || (112..=135).contains(&code)).then_some((mods,code))
}
thread_local!{static KEY:std::cell::Cell<Option<(i32,u32,u32)>>=const{std::cell::Cell::new(None)};}
pub fn clear(){if let Some((id,..))=KEY.take(){unsafe{UnregisterHotKey(null_mut(),id);}}}
pub fn bind(p:&Value)->Result<(),String>{
 let key=field(p,"hotkey");
 if key.is_empty(){clear();return Ok(())}
 let (m,c)=parse(key).ok_or("快捷键格式错误")?;
 if KEY.get().is_some_and(|(_,mods,code)|(m,c)==(mods,code)){return Ok(())}
 let id=if KEY.get().is_some_and(|(id,..)|id==0x4567){0x4568}else{0x4567};
 if unsafe{RegisterHotKey(null_mut(),id,m|MOD_NOREPEAT,c)}==0{return Err("快捷键已被占用或由系统保留，请换一个组合。原绑定未更改。".into())}
 clear(); KEY.set(Some((id,m,c))); Ok(())
}
const HOT:u32=WM_APP+601;
const WAKE:u32=WM_APP+602;
const SELECT:u32=WM_APP+603;
static THREAD:AtomicU32=AtomicU32::new(0);
static START:std::sync::Mutex<()>=std::sync::Mutex::new(());
static PENDING:AtomicU32=AtomicU32::new(0);
fn post(msg:u32){
 let id=THREAD.load(SeqCst);
 if id!=0{unsafe{
 if msg==HOT{PENDING.store(id,SeqCst)}
 if PostThreadMessageW(id,msg,0,GetForegroundWindow() as isize)==0&&msg==HOT{PENDING.store(0,SeqCst)}
 }}
}
pub fn wake(){post(WAKE)}
pub fn trigger(id:i32)->bool{
 if KEY.get().is_some_and(|(active,..)|active==id){post(HOT);true}else{false}
}

fn endpoint(p:&Value)->Result<(&str,String),String>{
 Ok(match field(p,"engine"){
 "deepl"=>("api-free.deepl.com","/v2/translate".into()),
 "deepl-pro"=>("api.deepl.com","/v2/translate".into()),
 "openai"=>{let(h,path)=base(field(p,"baseUrl")).ok_or("请检查 HTTPS 地址")?;(h,format!("{path}/chat/completions"))},
 _=>("translate.googleapis.com","/translate_a/single".into())})
}
fn entry(ctx:&Context)->Result<Entry,String>{
 Entry::new(&ctx.profile,"translate",field(&ctx.prefs,"engine")).map_err(String::from)
}
fn binding(p:&Value)->Result<String,String>{
 let (host,path)=endpoint(p)?;
 Ok(format!("{host}{path}\n"))
}
fn save(ctx:&Context,key:&str)->Result<(),String>{
 if !(1..=4096).contains(&key.len())||!key.bytes().all(|b|b.is_ascii_graphic()){return Err("请检查密钥格式".into())}
 let prefix=binding(&ctx.prefs)?;
 let mut bytes=Secret(Vec::with_capacity(prefix.len()+key.len()));
 bytes.0.extend(prefix.bytes()); bytes.0.extend(key.bytes());
 Ok(entry(ctx)?.write(bytes)?)
}
fn language(p:&Value,text:&str)->&'static str{
 match field(p,"target"){
 "zh"=>"zh-CN","en"=>"en","ja"=>"ja","ko"=>"ko",
 _ if text.chars().any(|c|matches!(c,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{2fa1f}'))=>"en",
 _=>"zh-CN"}
}
fn translate(ctx:&Context,text:&str)->Result<String,String>{
 let p=&ctx.prefs;
 let lang=language(p,text);
 let (host,path)=endpoint(p)?;
 let (bytes,kind)=if host=="translate.googleapis.com"&&p["engine"]=="google"{
 let q=url::form_urlencoded::Serializer::new(String::new()).append_pair("q",text).finish();
 (http::request(ctx,"POST",host,&format!("{path}?client=gtx&sl=auto&tl={lang}&dt=t"),&[("Content-Type","application/x-www-form-urlencoded")],q.as_bytes())?,0)
 }else{
 let bytes=entry(ctx)?.read().map_err(|_|"请先在控制中心保存密钥")?;
 let key=std::str::from_utf8(&bytes.0).ok().and_then(|s|s.strip_prefix(&binding(p).ok()?)).ok_or("接口已更改，请重新绑定密钥")?;
 let ai=p["engine"]=="openai";
 let auth=Secret(if ai{format!("Bearer {key}")}else{format!("DeepL-Auth-Key {key}")});
 let body=if ai{json!({"model":p["model"],"messages":[{"role":"system","content":format!("Translate user text into {lang}. Output translation only.")},{"role":"user","content":text}]})}
 else{json!({"text":[text],"target_lang":match lang{"en"=>"EN-US","zh-CN"=>"ZH-HANS","ja"=>"JA",_=>"KO"}})};
 (http::request(ctx,"POST",host,&path,&[("Content-Type","application/json"),("Authorization",&auth.0)],body.to_string().as_bytes())?,if ai{1}else{2})
 };
 let data:Value=serde_json::from_slice(&bytes).map_err(|_|"翻译服务响应无效")?;
 let result=match kind{
 0=>data[0].as_array().into_iter().flatten().filter_map(|a|a[0].as_str()).collect::<String>(),
 1=>field(&data["choices"][0]["message"],"content").into(),
 _=>field(&data["translations"][0],"text").into()};
 if result.trim().is_empty()||result.len()>32768{return Err("未收到有效译文，请检查引擎、配额或密钥".into())}
 Ok(result)
}

#[derive(Default)]
struct Session {history:Vec<Value>}
impl Session {
 fn execute(&mut self,ctx:&Context,s:&str,selection:bool)->Result<(),String>{
 if s.trim().is_empty()||s.chars().count()>4000{return Err("请输入 1–4000 个字符".into())}
 ctx.publish(json!({"history":self.history,"source":s,"busy":true,"selectionTriggered":selection}));
 match translate(ctx,s){
 Ok(text)=>{
 self.history.insert(0,json!({"source":s,"text":text}));
 self.history.truncate(10);
 ctx.publish(json!({"history":self.history,"source":s,"text":text,"selectionTriggered":selection})); Ok(())},
 Err(error)=>{self.warn(ctx,&error,selection);Err(error)}}
 }
 fn warn(&self,ctx:&Context,error:&str,selection:bool){ctx.publish(json!({"history":self.history,"warning":error,"selectionTriggered":selection}))}
 fn drain(&mut self,ctx:&Context){
 while !ctx.stop.stopped(){
 let Ok(req)=ctx.rx.try_recv() else{break};
 let result=match req.action.as_str(){
 "setKey" if req.role=="cc"=>save(ctx,req.data.as_str().unwrap_or_default()),
 "deleteKey" if req.role=="cc"=>entry(ctx).and_then(|e|e.delete().map_err(String::from)),
 "translate"=>self.execute(ctx,req.data.as_str().unwrap_or_default(),false),
 _=>Err("不支持的操作".into())};
 ctx.reply(&req,match result{Ok(())=>json!({"ok":true}),Err(e)=>json!({"ok":false,"error":e})});
 }
 }
}
pub fn run(ctx:Context){
 unsafe{
 let mut msg:MSG=std::mem::zeroed();
 PeekMessageW(&mut msg,null_mut(),0,0,PM_NOREMOVE);
 let id=GetCurrentThreadId();
 {
 let Ok(_guard)=START.lock() else{return};
 if ctx.stop.stopped(){return}
 PENDING.store(0,SeqCst);
 THREAD.store(id,SeqCst);
 }
 let mut session=Session::default();
 if ctx.prefs["selection"]==true{capture::hook(&ctx)}
 session.drain(&ctx);
 let mut bubble=capture::Bubble::default();
 while !ctx.stop.stopped(){
 if MsgWaitForMultipleObjectsEx(1,&ctx.stop.raw(),u32::MAX,QS_ALLINPUT,MWMO_INPUTAVAILABLE)!=WAIT_OBJECT_0+1{break}
 while !ctx.stop.stopped()&&PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{
 match msg.message{
 HOT|SELECT=>{
 bubble.hide();
 let hot=msg.message==HOT;
 if hot&&PENDING.compare_exchange(id,0,SeqCst,SeqCst).is_err(){continue}
 if msg.lParam==0||msg.lParam!=GetForegroundWindow() as isize||GetTickCount().wrapping_sub(msg.time)>1200{continue}
 if let Some(text)=capture::selection(&ctx,hot,msg.lParam as HWND){
 if ctx.stop.stopped()||msg.lParam!=GetForegroundWindow() as isize{continue}
 if hot{let _=session.execute(&ctx,&text,true);}else{bubble.show(text)}
 }else if hot{session.warn(&ctx,"未读取到选中文字，请复制后粘贴至桌面翻译。",true)}
 },
 WAKE=>session.drain(&ctx),
 WM_LBUTTONDOWN if bubble.owns(msg.hwnd)=>{let text=bubble.hide();let _=session.execute(&ctx,&text,true);},
 WM_TIMER if bubble.owns(msg.hwnd)=>{bubble.hide();},
 _=>{TranslateMessage(&msg);DispatchMessageW(&msg);}
 }
 }
 }
 let _=THREAD.compare_exchange(id,0,SeqCst,SeqCst);
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn safe_preferences(){
 let p=normalize(&json!({"key":"private","hotkey":"","baseUrl":"https://user:x@evil.net/v1"}));
 assert_eq!(p["hotkey"],"");assert_eq!(p["baseUrl"],"");assert!(p.get("key").is_none());
 assert_eq!(language(&p,"中文"),"en");assert_eq!(language(&p,"Hello"),"zh-CN");
 assert!(sensitive(&p,&json!({"selection":true})));
 }
 #[test]fn reserved_key_conflict_preserves_previous(){
 assert!(parse("Ctrl+Win+Alt+Shift+F5").is_some());assert!(parse("Alt+Alt+Q").is_none());
 let old="Ctrl+Shift+Alt+F17";let clash="Ctrl+Shift+Alt+F18";
 bind(&json!({"hotkey":old})).unwrap();
 let before=KEY.get();
 let (m,c)=parse(clash).unwrap();
 unsafe{assert_ne!(RegisterHotKey(null_mut(),0x4321,m,c),0);}
 let result=bind(&json!({"hotkey":clash}));
 unsafe{UnregisterHotKey(null_mut(),0x4321);}
 assert!(result.is_err());assert_eq!(before,KEY.get());
 bind(&json!({"hotkey":""})).unwrap();assert!(KEY.get().is_none());
 }
}
