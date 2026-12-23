//! A separate, short-lived WebView for a user-picked numeric meter. It has no
//! XingXu bridge, file protocol, IPC handler or access to any existing browser profile.
use super::{num,usage};
use crate::{config::{list,now,string},native::{wide,Window},widgets::Stop};
use serde_json::{json,Value};
use std::{path::Path,ptr::{null,null_mut},sync::mpsc,time::{Duration,Instant}};
use url::Url;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use wry::{WebContext,WebViewBuilder,WebViewBuilderExtWindows};

type Result<T>=std::result::Result<T,&'static str>;
const FAILED:&str="无法打开独立用量窗口";
const LOST:&str="未找到原额度数字，请重新登录或选取";
const CANCEL:&str="已取消选取";
const METER:&str=include_str!("meter.js");
fn start(site:&str)->Option<&'static str>{
    Some(match site{
        "Claude"=>"https://claude.ai/settings/usage",
        "Cursor"=>"https://cursor.com/dashboard",
        "Devin"=>"https://app.devin.ai/settings/plans",
        "WorkBuddy"=>"https://www.workbuddy.ai/",
        "WorkBuddy 国内版"=>"https://www.workbuddy.cn/",
        "CodeBuddy"=>"https://www.codebuddy.cn/",
        "Grok"=>"https://grok.com/dashboard",
        "Kiro"=>"https://kiro.dev/",
        _=>return None,
    })
}
fn safe_host(site:&str,u:&Url)->bool{
    if u.scheme()!="https"||u.port().is_some()||!u.username().is_empty()||u.password().is_some(){return false}
    let Some(home)=start(site) else{return false};
    let base=home[8..].split('/').next().unwrap().trim_start_matches("www.");
    let host=u.host_str().unwrap_or("");
    host==base||host==format!("www.{base}")||
        (matches!(site,"WorkBuddy"|"WorkBuddy 国内版"|"CodeBuddy"|"Kiro")&&
          ["app","console","account","user","profile","dashboard"].iter().any(|p|host==format!("{p}.{base}")))
}
fn navigable(site:&str,raw:&str,pick:bool)->bool{
    let Ok(u)=Url::parse(raw) else{return false};
    safe_host(site,&u)||(pick&&u.scheme()=="https"&&u.port().is_none()&&u.username().is_empty()&&u.password().is_none()&&
        matches!(u.host_str(),Some("accounts.google.com"|"github.com"|"login.microsoftonline.com"|"appleid.apple.com"|
        "auth.anthropic.com"|"auth.cursor.com"|"accounts.x.ai"|"account.x.ai"|"auth.devin.ai"|"auth.kiro.dev"|
        "id.aws.amazon.com"|"signin.aws"|"open.weixin.qq.com"|"graph.qq.com"|"x.com")))
}
// Never persist a login URL, OAuth response, arbitrary query or private account path.
fn meter_url(site:&str,raw:&str)->bool{
    let Ok(u)=Url::parse(raw) else{return false};
    if !safe_host(site,&u)||u.as_str()!=raw||raw.len()>200{return false}
    let public=|path:&str|path.split('/').all(|s|s.len()<=26&&s.bytes().all(|b|b.is_ascii_alphabetic()||b"-_".contains(&b))
        && !matches!(s.to_ascii_lowercase().as_str(),"oauth"|"login"|"auth"|"signin"|"callback"|"session"|"token"|"chat"|"chats"|"conversation"|"projects"));
    if !public(u.path())||!public(u.fragment().unwrap_or("")){return false}
    if let Some(query)=u.query(){
        let Some((k,v))=query.split_once('=') else{return false};
        if !matches!(k,"tab"|"section"|"page")||!matches!(v,"usage"|"billing"|"plans"|"plan"|"credits"|"subscription"|"account"|"overview"|"quota"){return false}
    }
    let page=raw[8..].split_once('/').map(|v|v.1).unwrap_or("").to_ascii_lowercase();
    ["usage","billing","plan","credit","quota","subscription","dashboard","profile","account","member","personal","setting","user","console","benefit","overview","resource","package"].iter().any(|s|page.contains(s))
}
fn mode(s:&str)->bool{matches!(s,"left"|"used"|"credits")}
fn clean(v:&Value)->Option<Value>{
    let site=string(&v["site"]);let url=string(&v["url"]);let trail=list(&v["trail"]);
    if !mode(string(&v["mode"]))||!meter_url(site,url)||trail.is_empty()||trail.len()>48||
       trail.iter().any(|n|!n.as_u64().is_some_and(|n|n<4096))||v["sig"].as_u64()?>u32::MAX as u64{return None}
    let label=match string(&v["label"]){
        s@("5 小时"|"每周"|"每日"|"每月"|"当前会话"|"订阅额度"|"可用积分"|"每周 · Sonnet")=>s,
        _=>"订阅额度",
    };
    Some(json!({"site":site,"url":url,"mode":v["mode"],"label":label,"trail":trail,"sig":v["sig"]}))
}
pub(super) fn normalize(p:&Value)->Vec<Value>{
    let mut rows=vec![];
    for x in list(&p["pages"]).iter().take(16).filter_map(clean){
        if !rows.iter().any(|v:&Value|v["site"]==x["site"]&&v["label"]==x["label"]){rows.push(x)}
    }
    rows
}
fn row(spec:&Value,n:f64)->Option<Value>{
    let site=string(&spec["site"]);let label=string(&spec["label"]);
    if !(0.0..=1e10).contains(&n){return None}
    if spec["mode"]=="credits"{
        return Some(json!({"agent":site,"label":label,"name":format!("{site} · {label}"),"source":"官网",
            "summary":format!("{n} 积分"),"updated":now()}))
    }
    if n>100.{return None}
    Some(usage::row(site,label,if spec["mode"]=="used"{n}else{100.-n},now(),Value::Null,"官网"))
}
pub(super) fn bind(profile:&Path,stop:&Stop,data:&Value)->Result<Value>{
    let site=string(&data["site"]);
    if !mode(string(&data["mode"]))||start(site).is_none(){return Err("请选择额度类型和平台")}
    let (spec,n)=visit(profile,stop,std::slice::from_ref(data),true)?.pop().flatten().ok_or(LOST)?;
    let card=row(&spec,n).ok_or(LOST)?;
    Ok(json!({"ok":true,"spec":spec,"card":card}))
}
fn groups(specs:&[Value])->Vec<Vec<usize>> {
    let mut result:Vec<Vec<usize>>=vec![];
    for (i,s) in specs.iter().enumerate(){
        if let Some(g)=result.iter_mut().find(|g| {
            let other=&specs[g[0]];
            s["site"]==other["site"] && s["url"]==other["url"]
        }){ g.push(i); } else { result.push(vec![i]); }
    }
    result
}

pub(super) fn refresh(profile:&Path,stop:&Stop,p:&Value,mut progress:impl FnMut(&[Value]))->Vec<Value>{
    let specs=normalize(p);
    let mut result:Vec<_>=specs.iter().map(|s|json!({"name":s["site"],"label":s["label"],"summary":"正在查询…"})).collect();
    for group in groups(&specs){
        if stop.stopped(){break}
        let inputs:Vec<_>=group.iter().map(|i|specs[*i].clone()).collect();
        let values=visit(profile,stop,&inputs,false);
        for (index,&slot) in group.iter().enumerate(){
            let spec=&specs[slot];
            let r=values.as_ref().map_err(|e|*e).and_then(|items|items[index].as_ref()
                .and_then(|(_,n)|row(spec,*n)).ok_or(LOST));
            result[slot]=r.unwrap_or_else(|msg|json!({"name":spec["site"],"agent":spec["site"],"label":spec["label"],
                "source":"官网","summary":"暂不可用","error":msg}));
        }
        progress(&result);
    }
    result
}

// Each group belongs to exactly one site, URL and isolated profile.
fn visit(profile:&Path,stop:&Stop,inputs:&[Value],pick:bool)->Result<Vec<Option<(Value,f64)>>>{
 let input=&inputs[0];
 let site=string(&input["site"]);
    let url=if pick{start(site).ok_or(FAILED)?}else{string(&input["url"])};
    if stop.stopped(){return Err(CANCEL)}
    let base=profile.join("QuotaWeb");
    let dir=base.join(site);
    if pick{
        for path in [&base,&dir]{
            if !super::codex::ordinary(path,true){std::fs::create_dir(path).map_err(|_|FAILED)?;}
        }
    }
    if !super::codex::ordinary(&base,true)||!super::codex::ordinary(&dir,true){return Err("请先在星叙登录并选取额度")}
    let title=|s:&str|wide(format!("星叙 · {site}　{s}"));
    let hwnd=unsafe{CreateWindowExW(0,wide("STATIC").as_ptr(),title("正在打开官网").as_ptr(),
        WS_OVERLAPPEDWINDOW|WS_CLIPCHILDREN,CW_USEDEFAULT,CW_USEDEFAULT,1050,760,null_mut(),null_mut(),null_mut(),null())};
    if hwnd.is_null(){return Err(FAILED)}
    let win=Window(hwnd);
    let mut ctx=WebContext::new(Some(dir));
    let key=site.to_string();
    let builder=WebViewBuilder::new_with_web_context(&mut ctx)
        .with_devtools(false).with_clipboard(false).with_autoplay(false).with_focused(pick)
        .with_browser_accelerator_keys(false).with_download_started_handler(|_,_|false)
        .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
        .with_navigation_handler(move|url|navigable(&key,&url,pick)).with_url(url);
    let web=builder.build(&win).map_err(|_|FAILED)?;
    if pick{unsafe{ShowWindow(hwnd,SW_SHOWNORMAL);SetForegroundWindow(hwnd);}}
    let deadline=Instant::now()+Duration::from_secs(if pick{300}else{16});
    let mut next=Instant::now();
    let mut last_url=String::new();
    let mut last=vec![None;inputs.len()];
 let mut found=vec![None;inputs.len()];
    let (tx,rx)=mpsc::channel::<(String,String)>();
    let mut waiting=false;
    while Instant::now()<deadline&&!stop.stopped(){
        unsafe{
            let mut msg=std::mem::zeroed();
            while PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{
                if msg.message==WM_QUIT||msg.hwnd==hwnd&&msg.message==WM_CLOSE{return Err(CANCEL)}
                TranslateMessage(&msg);DispatchMessageW(&msg);
            }
            if IsWindow(hwnd)==0{return Err(CANCEL)}
        }
        let current=web.url().unwrap_or_default();
        if last_url!=current{
            last_url=current.clone();last.fill(None);found.fill(None);waiting=false;
            if pick{
                let host=Url::parse(&current).ok().and_then(|u|u.host_str().map(str::to_owned)).unwrap_or_default();
                let hint=if meter_url(site,&current){"按住 Alt 并单击额度数字"}else{"登录后进入套餐或用量页"};
                unsafe{SetWindowTextW(hwnd,title(&format!("{host}　{hint}")).as_ptr());}
            }
        }
        if let Ok((origin,raw))=rx.try_recv(){
            waiting=false;
            if origin==current&&meter_url(site,&current)&&raw.len()<=1024*inputs.len()+32{
    let values:Vec<Value>=serde_json::from_str(&raw).unwrap_or_default();
    if values.len()!=inputs.len(){continue}
    for (index,(input,value)) in inputs.iter().zip(&values).enumerate(){
     if pick&&value["mismatch"]==true{unsafe{SetWindowTextW(hwnd,title("数字或类型不匹配，请按 Alt 再次选择百分比或积分").as_ptr());}}
     let Some(n)=num(&value["n"]) else{last[index]=None;continue};
     let spec=clean(&json!({"site":site,"url":current,"label":input["label"],"mode":input["mode"],"trail":value["trail"],"sig":value["sig"]}));
     if let Some(spec)=spec.filter(|s|pick || s==input){
        if pick||last[index]==Some(n){found[index]=Some((spec,n));}
        last[index]=Some(n);
     }else{last[index]=None}
    }
    if found.iter().all(Option::is_some){return Ok(found)}
   }
  }
  if !waiting&&Instant::now()>=next&&meter_url(site,&current)&& (pick||current==url){
            let spec=if pick{json!([{"mode":input["mode"],"url":current}])}else{json!(inputs)};
            let reply=tx.clone();
            web.evaluate_script_with_callback(&format!("({spec}).map(\n{METER}\n)"),move|raw|{let _=reply.send((current.clone(),raw));}).map_err(|_|FAILED)?;
            waiting=true;
            next=Instant::now()+Duration::from_millis(if pick{350}else{650});
        }
        unsafe{MsgWaitForMultipleObjectsEx(1,&stop.raw(),160,QS_ALLINPUT,MWMO_INPUTAVAILABLE);}
    }
    if stop.stopped(){Err(CANCEL)}else if pick{Err("选取已超时")}else{Ok(found)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn same_url_reuses_only_one_window_within_one_site(){
  let v=json!([{"site":"x","url":"a"},{"site":"x","url":"b"},{"site":"x","url":"a"},{"site":"y","url":"a"}]);
  assert_eq!(groups(list(&v)),vec![vec![0,2],vec![1],vec![3]]);
 }
 #[test]
 #[ignore="requires WebView2 and a Windows desktop, no network"]
    fn private_meter_window(){
        let dir=std::env::temp_dir().join(format!("xingxu-quota-page-{}-{}",std::process::id(),now()));
        std::fs::create_dir(&dir).unwrap();
        let hwnd=unsafe{CreateWindowExW(0,wide("STATIC").as_ptr(),wide("quota test").as_ptr(),
            WS_OVERLAPPEDWINDOW|WS_CLIPCHILDREN,CW_USEDEFAULT,CW_USEDEFAULT,1050,760,null_mut(),null_mut(),null_mut(),null())};
        assert!(!hwnd.is_null());
        let win=Window(hwnd);
        let mut ctx=WebContext::new(Some(dir));
        let web=WebViewBuilder::new_with_web_context(&mut ctx).with_html("<html><body><span>33.2% used</span></body></html>").with_focused(false).build(&win).unwrap();
        let (tx,rx)=mpsc::channel();
        let deadline=Instant::now()+Duration::from_secs(10);
        let script=format!(r#"(()=>{{
            if(!document.querySelector('span'))return null;
            const meter={};
            const spec={{url:location.href,mode:'used'}};
            meter(spec);
            document.querySelector('span').dispatchEvent(new MouseEvent('click',{{bubbles:true,altKey:true}}));
            Object.assign(spec,meter(spec));
            return meter(spec);
        }})()"#,METER.replace("!event.isTrusted||",""));
        loop{
            assert!(Instant::now()<deadline,"WebView did not return fixture");
            let reply=tx.clone();
            web.evaluate_script_with_callback(&script,move|result|{let _=reply.send(result);}).unwrap();
            unsafe{
                let mut msg=std::mem::zeroed();
                while PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{TranslateMessage(&msg);DispatchMessageW(&msg);}
                MsgWaitForMultipleObjectsEx(0,null(),100,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
            }
            if let Ok(raw)=rx.try_recv(){
                let data:Value=serde_json::from_str(&raw).unwrap();
                if data.is_null(){continue}
                assert_eq!(data["n"],33.2);
                break
            }
        }
    }
    #[test]
    fn allow_only_official_meters(){
        for bad in ["https://claude.ai.evil.org/settings/usage","https://claude.ai/settings/usage?token=x",
          "https://claude.ai/chat/usage","file:///usage","https://claude.ai/settings#access_token=oops","https://x@claude.ai/settings/usage"]{
            assert!(!meter_url("Claude",bad));
        }
        assert!(meter_url("Cursor","https://cursor.com/dashboard?tab=usage"));
        let v=json!({"site":"Claude","mode":"used","label":"5 小时","trail":[1,2],"sig":12,
          "url":"https://claude.ai/settings/usage","private":"do not save"});
        let s=clean(&v).unwrap();assert!(s.get("private").is_none());
        assert_eq!(row(&s,80.).unwrap()["used"],80.);assert!(row(&s,110.).is_none());
        assert_eq!(row(&json!({"site":"Cursor","mode":"left"}),80.).unwrap()["used"],20.);
        assert!(row(&json!({"site":"Kiro","mode":"credits"}),0.).unwrap()["used"].is_null());
    }
}
