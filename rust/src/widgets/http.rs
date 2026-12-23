//! Synchronous WinHTTP only on the owning, consented component's worker.
use super::Context;
use crate::{config::{string,list},vault::{Secret,Wipe}};
use std::{ffi::c_void,ptr::{null,null_mut},time::Instant};
use windows_sys::Win32::Networking::WinHttp::*;
use serde_json::Value;
pub fn allowed_host(s:&str)->bool{
 s.len()<=253&&s.contains('.')&&s.split('.').all(|l|!l.is_empty()&&l.len()<=63&&!l.starts_with('-')&&!l.ends_with('-')&&l.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-'))&&
 s.rsplit('.').next().is_some_and(|t|t.len()>=2&&t.bytes().all(|b|b.is_ascii_lowercase())&&!matches!(t,"localhost"|"local"|"internal"|"home"|"lan"|"invalid"))
}
fn authorized(kind:&str,p:&Value,h:&str)->bool{
 let configured=|v:&Value|string(v).strip_prefix("https://").is_some_and(|s|s.split('/').next()==Some(h));
 allowed_host(h)&&match kind{
 "bilibili"=>matches!(h,"passport.bilibili.com"|"api.bilibili.com"|"api.vc.bilibili.com"|"i0.hdslb.com"|"i1.hdslb.com"|"i2.hdslb.com"),
 "translate"=>match string(&p["engine"]){
 "google"=>h=="translate.googleapis.com","deepl"=>h=="api-free.deepl.com","deepl-pro"=>h=="api.deepl.com","openai"=>configured(&p["baseUrl"]),_=>false},
 "ai_quota"=>list(&p["cards"]).iter().any(|c|configured(&c["endpoint"])||matches!((string(&c["provider"]),h),("deepseek","api.deepseek.com")|("openrouter","openrouter.ai"))),
 _=>false}
}
type H=*mut c_void;
struct Handle(H);
impl Handle{fn new(h:H)->Result<Self,String>{if h.is_null(){Err(ERR.into())}else{Ok(Self(h))}}}
impl Drop for Handle{fn drop(&mut self){unsafe{WinHttpCloseHandle(self.0);}}}
const ERR:&str="HTTPS 请求失败或超时";
// Opt-in preparation only. No user URL, account headers, redirects or cookies.
pub(super) enum GoogleTool<'a>{Manifest,Size(&'a str),Download(&'a str,u32)}
pub(super) fn google_tool(op:GoogleTool<'_>,stop:&dyn Fn()->bool,mut sink:impl FnMut(&[u8])->Result<(),&'static str>)->Result<u32,&'static str>{
 let (host,path,max)=match op{
    GoogleTool::Manifest=>("antigravity-cli-auto-updater-974169037036.us-central1.run.app","/manifests/windows_amd64.json",64*1024usize),
    GoogleTool::Size(p)|GoogleTool::Download(p,_) if p.starts_with("/antigravity-public/antigravity-cli/")&&p.ends_with("/windows-x64/cli_windows_x64.exe")&&
        p.len()<200&&!p.contains("..")&&p.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_./".contains(&c))=>("storage.googleapis.com",p,512*1024*1024),
    _=>return Err("Google 发布地址无法验证"),
 };
 let method=if matches!(op,GoogleTool::Size(_)){"HEAD"}else{"GET"};
 let start=Instant::now();
 let valid=|ok:i32|if ok==0{Err(ERR)}else{Ok(())};
 if stop(){return Err("已取消")}
 unsafe{
    let session=Handle::new(WinHttpOpen(Wide::new("XingXu/1.6").ptr(),WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,null(),null(),0)).map_err(|_|ERR)?;
    valid(WinHttpSetTimeouts(session.0,4000,6000,10000,10000))?;
    let conn=Handle::new(WinHttpConnect(session.0,Wide::new(host).ptr(),443,0)).map_err(|_|ERR)?;
    let req=Handle::new(WinHttpOpenRequest(conn.0,Wide::new(method).ptr(),Wide::new(path).ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE)).map_err(|_|ERR)?;
    let disable=WINHTTP_DISABLE_COOKIES|WINHTTP_DISABLE_REDIRECTS|WINHTTP_DISABLE_AUTHENTICATION;
    valid(WinHttpSetOption(req.0,WINHTTP_OPTION_DISABLE_FEATURE,(&disable as *const u32).cast(),4))?;
    valid(WinHttpSendRequest(req.0,null(),0,null(),0,0,0))?;
    valid(WinHttpReceiveResponse(req.0,null_mut()))?;
    let mut status=0u32;
    valid(WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut status as *mut u32).cast(),&mut 4,null_mut()))?;
    if status!=200{return Err("Google 下载请求失败，请检查网络")}
    if !matches!(op,GoogleTool::Manifest){
        let mut length=0u32;
        if WinHttpQueryHeaders(req.0,WINHTTP_QUERY_CONTENT_LENGTH|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut length as *mut u32).cast(),&mut 4,null_mut())==0
          ||length==0||length as usize>max{return Err("无法确认工具大小，已取消下载")}
        if matches!(op,GoogleTool::Size(_)){return Ok(length)}
        if !matches!(op,GoogleTool::Download(_,n) if n==length){return Err("下载大小已变化，请重新确认")}
    }
    let mut chunk=vec![0u8;65536];
    let mut size=0;
    loop{
        if stop(){return Err("已取消")}
        if start.elapsed().as_secs()>=180{return Err("下载超时")}
        let mut n=0;
        valid(WinHttpReadData(req.0,chunk.as_mut_ptr().cast(),chunk.len() as u32,&mut n))?;
        if n==0{break}
        size+=n as usize;
        if size>max||matches!(op,GoogleTool::Download(_,n) if size>n as usize){return Err("下载超出大小限制")}
        sink(&chunk[..n as usize])?;
    }
    if matches!(op,GoogleTool::Download(_,n) if size!=n as usize){return Err("下载不完整，未保存")}
    Ok(size as u32)
 }
}
fn check(ok:i32)->Result<(),String>{if ok==0{Err(ERR.into())}else{Ok(())}}
struct Wide(Vec<u16>);
impl Wide{fn new(s:&str)->Self{Self(s.encode_utf16().chain([0]).collect())}fn ptr(&self)->*const u16{self.0.as_ptr()}}
impl Drop for Wide{fn drop(&mut self){for c in &mut self.0{unsafe{std::ptr::write_volatile(c,0)}}}}
pub struct Response{pub status:u32,pub cookies:Vec<String>,pub body:Vec<u8>}
impl Drop for Response{fn drop(&mut self){self.body.erase();for c in &mut self.cookies{c.erase()}}}
pub fn request(ctx:&Context,method:&str,host:&str,path:&str,headers:&[(&str,&str)],body:&[u8])->Result<Vec<u8>,String>{
 let mut r=raw(ctx,method,host,path,headers,body)?;
 if !(200..300).contains(&r.status){return Err(format!("HTTP {}",r.status))}
 Ok(std::mem::take(&mut r.body))
}
pub fn raw(ctx:&Context,method:&str,host:&str,path:&str,headers:&[(&str,&str)],body:&[u8])->Result<Response,String>{
 if !authorized(ctx.kind,&ctx.prefs,host)||!matches!(method,"GET"|"POST")||!path.starts_with('/')||path.starts_with("//")||path.contains('\\')||path.len()>8192||path.chars().any(char::is_control)||body.len()>512*1024{return Err("地址或请求超出允许范围".into())}
 let start=Instant::now();
 let guard=||if ctx.stop.stopped()||start.elapsed().as_secs()>=12{Err(ERR.to_owned())}else{Ok(())};
 guard()?;
 let mut hs=Secret(String::with_capacity(32768));
 for &(k,v) in headers{
 if !matches!(k.to_ascii_lowercase().as_str(),"content-type"|"accept"|"authorization"|"referer"|"cookie"|"user-agent"|"origin"|"x-api-key"|"anthropic-version")||v.chars().any(char::is_control)||hs.0.len()+k.len()+v.len()+4>32000{return Err("无效请求头".into())}
 hs.0.push_str(k);hs.0.push_str(": ");hs.0.push_str(v);hs.0.push_str("\r\n");
 }
 let hs=Wide::new(&hs.0);
 unsafe{
 let session=Handle::new(WinHttpOpen(Wide::new("XingXu/1.6").ptr(),WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,null(),null(),0))?;
 check(WinHttpSetTimeouts(session.0,3000,4000,4000,7000))?;
 let conn=Handle::new(WinHttpConnect(session.0,Wide::new(host).ptr(),443,0))?;
 let req=Handle::new(WinHttpOpenRequest(conn.0,Wide::new(method).ptr(),Wide::new(path).ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE))?;
 let disable=WINHTTP_DISABLE_COOKIES|WINHTTP_DISABLE_REDIRECTS|WINHTTP_DISABLE_AUTHENTICATION;
 check(WinHttpSetOption(req.0,WINHTTP_OPTION_DISABLE_FEATURE,(&disable as *const u32).cast(),4))?;
 guard()?;
 check(WinHttpSendRequest(req.0,hs.ptr(),(hs.0.len()-1)as u32,if body.is_empty(){null()}else{body.as_ptr().cast()},body.len()as u32,body.len()as u32,0))?;
 guard()?;
 check(WinHttpReceiveResponse(req.0,null_mut()))?;
 guard()?;
 let mut r=Response{status:0,cookies:vec![],body:vec![]};
 check(WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut r.status as *mut u32).cast(),&mut 4,null_mut()))?;
 if host=="passport.bilibili.com"{
 let mut i=0;
 for _ in 0..24{
 let mut cookie=Wide(vec![0u16;8192]);let mut size=16384;
 if WinHttpQueryHeaders(req.0,WINHTTP_QUERY_SET_COOKIE,null(),cookie.0.as_mut_ptr().cast(),&mut size,&mut i)==0{break}
 r.cookies.push(String::from_utf16(&cookie.0[..size as usize/2]).map_err(|_|ERR)?);
 }}
 let mut buf=Secret(vec![0;16384]);
 let mut chunks=vec![];
 let mut size=0;
 loop{
 guard()?;
 let mut n=0;
 check(WinHttpReadData(req.0,buf.0.as_mut_ptr().cast(),16384,&mut n))?;
 if n==0{break}
 size+=n as usize;
 if size>1024*1024||chunks.len()>=4096{return Err("响应过大".into())}
 chunks.push(Secret(buf.0[..n as usize].to_vec()));
 }
 guard()?;
 r.body.reserve_exact(size);
 for x in chunks{r.body.extend_from_slice(&x.0)}
 Ok(r)
 }
}
#[cfg(test)]mod tests{
 use super::*;use serde_json::json;
 #[test]fn boundaries(){
 for x in ["localhost","127.0.0.1","[::1]","a.local","a..com","a:443","a.com@b.com","a.com/","a.com\r\n"]{assert!(!allowed_host(x))}
 let p=json!({"engine":"openai","baseUrl":"https://example.com/v1"});
 assert!(authorized("translate",&p,"example.com"));
 assert!(!authorized("translate",&p,"example.com.evil.com"));
 assert!(!authorized("bilibili",&p,"api.bilibili.com.evil.com"));
 assert!(authorized("bilibili",&p,"api.vc.bilibili.com"));
 }}
