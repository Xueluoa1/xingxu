//! Read-only Windows notification aggregation. The UI owns permission requests;
//! an MTA worker owns the subscription and releases it before uninitializing.
use super::Context;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashSet}, ptr::null, sync::{Arc, Mutex}};
use windows::{
    ApplicationModel::Package, Foundation::TypedEventHandler,
    UI::Notifications::{
        Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access},
        KnownNotificationBindings, NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};
use windows_sys::Win32::{
    Foundation::{CloseHandle,HANDLE,WAIT_OBJECT_0,WAIT_TIMEOUT},
    System::Threading::{CreateEventW,SetEvent,WaitForMultipleObjects,INFINITE},
};

const PACKAGE: &str = "通知监听需要带通知访问能力的星叙 MSIX 安装包，当前程序缺少应用包身份。";
const DENIED: &str = "未获得系统通知访问权限。请在 Windows 通知隐私设置中允许星叙访问后重新开启。";
const UNAVAILABLE: &str = "当前系统无法启动通知监听，请检查系统版本与应用包权限。";
static REQUEST: Mutex<Option<IAsyncOperation<Access>>> = Mutex::new(None);

// Local diagnostics expose capability flags only. No sender, title, body or
// message count is written to disk or exported through the window property.
pub(super) fn status(hwnd:windows_sys::Win32::Foundation::HWND,v:&Value){
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetPropW,RemovePropW};
    let key=windows_sys::w!("XingXu.NotificationStatus");
    let flags=usize::from(v["connected"]==true) | (usize::from(v["events"]==true)<<1)
        | (usize::from(v["error"].is_string())<<3);
    unsafe{if flags==0{RemovePropW(hwnd,key);}else{SetPropW(hwnd,key,flags as HANDLE);}}
}

fn packaged() -> bool {
    // A process started by a packaged development tool can inherit its identity.
    // Never request permission under another app's name.
    Package::Current().and_then(|p|p.Id()).and_then(|id|id.Name()).is_ok_and(|name|{
        let s=name.to_string_lossy().to_ascii_lowercase();
        s == "xingxu.rust"
    })
}

/// Call once from the UI thread after explicit consent, before starting run().
pub fn request_access() {
    if !packaged() {return}
    let Ok(listener)=Listener::Current() else{return};
    if listener.GetAccessStatus().ok()!=Some(Access::Unspecified){return}
    if let Ok(mut pending)=REQUEST.lock(){
        if pending.is_none(){*pending=listener.RequestAccessAsync().ok();}
    }
}

// Auto-reset event. A callback holds its own Arc so a late callback cannot
// signal a handle that has already been recycled by Windows.
struct Signal(usize);
impl Signal {
    fn new()->Result<Arc<Self>, &'static str>{
        let h=unsafe{CreateEventW(null(),0,0,null())};
        if h.is_null(){return Err(UNAVAILABLE)}
        Ok(Arc::new(Self(h as usize)))
    }
    fn set(&self){unsafe{SetEvent(self.0 as HANDLE);}}
    fn wait(&self,ctx:&Context)->bool{
        let handles=[ctx.stop.raw(),self.0 as HANDLE];
        unsafe{WaitForMultipleObjects(2,handles.as_ptr(),0,INFINITE)==WAIT_OBJECT_0+1}
    }
}
impl Drop for Signal {fn drop(&mut self){unsafe{CloseHandle(self.0 as HANDLE);}}}

fn complete<T:windows::core::RuntimeType+'static>(ctx:&Context, op:IAsyncOperation<T>)->Result<T,&'static str>{
    let done=Signal::new()?;
    let event=done.clone();
    op.SetCompleted(&AsyncOperationCompletedHandler::<T>::new(move |_,_|{event.set();Ok(())})).map_err(|_|UNAVAILABLE)?;
    if !done.wait(ctx){
        let _=op.Cancel();
        return Err(UNAVAILABLE)
    }
    op.GetResults().map_err(|_|DENIED)
}

fn valid(id:&str)->bool{
    !id.is_empty() && id.len()<=256 && id.trim()==id && !id.starts_with('.')
        && id.chars().all(|c| c.is_alphanumeric() || ".-_! {}".contains(c))
}

/// The caller further requires membership in the current visible snapshot.
pub fn open(id:&str)->bool{
    valid(id) && crate::native::open(&format!(r"shell:AppsFolder\{id}"))
}


fn preset(id:&str)->Option<&'static str>{
    let lower=id.to_ascii_lowercase();
    let name=lower.split('!').next()?;
    match name {
        "microsoft.outlook"|"outlook.exe"|"microsoft.outlookforwindows_8wekyb3d8bbwe"|
        "microsoft.windowscommunicationsapps_8wekyb3d8bbwe" =>Some("Outlook"),
        "telegram.exe"|"telegramdesktop"|"telegrammessengerllp.telegramdesktop_t4vj0pshhgkwm"=>Some("Telegram"),
        "feishu"|"feishu.exe"|"bytedance.feishu"|"lark.exe"=>Some("Feishu"),
        _=>None
    }
}
fn allowed(id:&str, prefs:&Value)->bool{
    valid(id) && crate::config::list(&prefs["apps"]).iter().filter_map(Value::as_str)
        .any(|app| app.eq_ignore_ascii_case(id)||preset(id).is_some_and(|p|p.eq_ignore_ascii_case(app)))
}

fn short(raw:&str)->String{
    raw.chars().filter(|c|!c.is_control()).take(150).collect()
}
fn unix_millis(ticks:i64)->u64{
    ticks.saturating_sub(116444736000000000).max(0) as u64/10_000
}
fn item(n:&UserNotification,prefs:&Value)->Option<Value>{
    let app=n.AppInfo().ok()?;
    let aumid=app.AppUserModelId().ok()?.to_string_lossy();
    // Filter on identity and creation time before touching the message body.
    if !allowed(&aumid,prefs){return None}
    let ticks=n.CreationTime().ok()?.UniversalTime;
    let at=unix_millis(ticks);
    if at<=prefs["clearedAt"].as_u64().unwrap_or_default(){return None}
    let id=format!("{}-{ticks}",n.Id().ok()?);
    let name=app.DisplayInfo().and_then(|d|d.DisplayName()).map(|s|short(&s.to_string_lossy())).unwrap_or_else(|_|aumid.clone());
    let mut parts=Vec::new();
    if let Ok(texts)=n.Notification().and_then(|v|v.Visual())
        .and_then(|v|v.GetBinding(&KnownNotificationBindings::ToastGeneric()?)).and_then(|b|b.GetTextElements()){
        for i in 0..texts.Size().unwrap_or(0).min(4){
            if let Ok(text)=texts.GetAt(i).and_then(|t|t.Text()){
                parts.push(short(&text.to_string_lossy()));
            }
        }
    }
    let title=parts.first().unwrap_or(&name);
    let detail=short(&parts.get(1..).unwrap_or_default().join(" "));
    let category=if preset(&aumid)==Some("Outlook"){"邮件"}else{"消息"};
    Some(json!({"id":id,"at":at,"app":name,"aumid":aumid,"category":category,"title":title,"detail":detail}))
}

fn snapshot(mut items:Vec<Value>,seen:&mut Option<HashSet<String>>,dnd:bool)->Value{
    items.sort_by_key(|x|std::cmp::Reverse(x["at"].as_u64().unwrap_or_default()));
    let mut counts=BTreeMap::<String,usize>::new();
    let mut keys=HashSet::new();
    let mut alert=None;
    for item in &items{
        let key=crate::config::string(&item["id"]);
        if !keys.insert(key.to_owned()){continue}
        *counts.entry(crate::config::string(&item["app"]).to_owned()).or_default()+=1;
        if !dnd && alert.is_none() && seen.as_ref().is_some_and(|old|!old.contains(key)){
            alert=Some(json!({"title":item["title"],"detail":item["detail"],"aumid":item["aumid"]}));
        }
    }
    *seen=Some(keys);
    items.truncate(64);
    let mut data=json!({"items":items,"groups":counts});
    if let Some(a)=alert{data["alert"]=a;}
    data
}

struct Subscription(Listener,i64);
impl Drop for Subscription{
    fn drop(&mut self){let _=self.0.RemoveNotificationChanged(self.1);}
}

fn listen(ctx:&Context)->Result<(),&'static str>{
    if !packaged(){return Err(PACKAGE)}
    let listener=Listener::Current().map_err(|_|UNAVAILABLE)?;
    let op=REQUEST.lock().ok().and_then(|mut slot|slot.take());
    if let Some(op)=op{complete(ctx,op)?;}
    if listener.GetAccessStatus().ok()!=Some(Access::Allowed){return Err(DENIED)}
    let changed=Signal::new()?;
    let event=changed.clone();
    let handler=TypedEventHandler::<Listener,UserNotificationChangedEventArgs>::new(move |_,_|{event.set();Ok(())});
    // Some Windows builds allow snapshots but reject event registration.
    // Only fall back to timed reads when access is actually granted.
    let subscription=listener.NotificationChanged(&handler).ok().map(|t|Subscription(listener.clone(),t));
    let mut seen=None;
    loop{
        if ctx.stop.stopped(){return Ok(())}
        if listener.GetAccessStatus().ok()!=Some(Access::Allowed){return Err(DENIED)}
        let all=complete(ctx,listener.GetNotificationsAsync(NotificationKinds::Toast).map_err(|_|UNAVAILABLE)?)?;
        if listener.GetAccessStatus().ok()!=Some(Access::Allowed){return Err(DENIED)}
        let mut items=Vec::new();
        for i in 0..all.Size().map_err(|_|UNAVAILABLE)?{
            if ctx.stop.stopped(){return Ok(())}
            if let Some(row)=all.GetAt(i).ok().and_then(|n|item(&n,&ctx.prefs)){
                items.push(row);
            }
        }
        if listener.GetAccessStatus().ok()!=Some(Access::Allowed){return Err(DENIED)}
        let mut data=snapshot(items,&mut seen,ctx.prefs["dnd"]==true);
        data["connected"]=json!(true);
        data["events"]=json!(subscription.is_some());
        ctx.publish(data);
        let handles=[ctx.stop.raw(),changed.0 as HANDLE];
        let timeout=if subscription.is_some(){INFINITE}else{3000};
        let status=unsafe{WaitForMultipleObjects(2,handles.as_ptr(),0,timeout)};
        if status!=WAIT_OBJECT_0+1 && status!=WAIT_TIMEOUT{return Ok(())}
    }
}

pub fn run(ctx:Context){
    if ctx.stop.stopped(){return}
    let initialized=unsafe{RoInitialize(RO_INIT_MULTITHREADED)}.is_ok();
    let result=if initialized{listen(&ctx)}else{Err(UNAVAILABLE)};
    if let Err(error)=result{
        if !ctx.stop.stopped(){ctx.publish(json!({"items":[],"error":error}));}
    }
    if initialized{unsafe{RoUninitialize()};}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn allowlist_is_identity_based(){
        let p=json!({"apps":["Feishu","Outlook","Custom.App_01!Chat"]});
        for id in ["Feishu.exe","Lark.exe","Microsoft.OutlookForWindows_8wekyb3d8bbwe!Outlook","Custom.App_01!Chat"]{
            assert!(allowed(id,&p));
        }
        for id in ["Feishu.exe.helper","Feishu.exe/other","..","Feishu.exe:foo","Feishu.exe\0","Telegram"]{
            assert!(!allowed(id,&p));
        }
        assert!(!allowed("Feishu.exe",&json!({"apps":[]})));
    }
    #[test]
    fn initial_history_removal_and_dnd_are_quiet(){
        let mut seen=None;
        let a=json!({"id":"1","app":"Feishu","title":"a","at":1});
        let b=json!({"id":"2","app":"Feishu","title":"b","at":2});
        assert!(snapshot(vec![a.clone()],&mut seen,false)["alert"].is_null());
        let data=snapshot(vec![a.clone(),b.clone()],&mut seen,false);
        assert_eq!(data["alert"]["title"],"b");
        assert_eq!(data["groups"]["Feishu"],2);
        assert!(snapshot(vec![b.clone()],&mut seen,false)["alert"].is_null());
        assert!(snapshot(vec![a,b],&mut seen,true)["alert"].is_null());
        assert_eq!(unix_millis(116444736000010000),1);
    }
}
