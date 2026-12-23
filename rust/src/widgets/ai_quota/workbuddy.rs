//! Local WorkBuddy integration. Only consume labelled numeric credit controls.
use serde_json::{json,Value};
use std::path::{Path,PathBuf};
use windows::Win32::{System::Com::*,UI::Accessibility::*};
use windows_sys::Win32::{Foundation::HWND,System::Registry::*,UI::WindowsAndMessaging::*};

pub(super) fn installed()->bool{
    let key=crate::native::wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BFD312E9-1019-4F57-9F44-F86246833B50");
    let mut buf=[0u16;1024];
    for root in [HKEY_CURRENT_USER,HKEY_LOCAL_MACHINE]{
        let mut size=std::mem::size_of_val(&buf) as u32;
        if unsafe{RegGetValueW(root,key.as_ptr(),windows_sys::w!("DisplayIcon"),RRF_RT_REG_SZ,
            std::ptr::null_mut(),buf.as_mut_ptr().cast(),&mut size)}!=0{continue}
        let value=String::from_utf16_lossy(&buf[..buf.iter().position(|x|*x==0).unwrap_or(buf.len())]);
        let path=Path::new(value.trim_end_matches(",0").trim_matches('"'));
        if path.is_absolute()&&!value.starts_with(r"\\")&&path.file_name().is_some_and(|n|n.eq_ignore_ascii_case("WorkBuddy.exe"))&&path.is_file(){return true}
    }
    std::env::var_os("LOCALAPPDATA").is_some_and(|d|PathBuf::from(d).join("Programs/WorkBuddy/WorkBuddy.exe").is_file())
}

fn number(text:&str)->Option<String>{
    let raw=text.trim().trim_end_matches("积分").trim();
    if raw.is_empty()||raw.len()>20{return None}
    let (integer,fraction)=raw.split_once('.').unwrap_or((raw,"0"));
    if fraction.is_empty()||fraction.len()>4||!fraction.bytes().all(|b|b.is_ascii_digit()){return None}
    let parts:Vec<_>=integer.split(',').collect();
    if parts.len()>1&&(parts[0].len()>3||parts[1..].iter().any(|v|v.len()!=3)){return None}
    if parts.iter().any(|v|v.is_empty()||!v.bytes().all(|b|b.is_ascii_digit())){return None}
    Some(raw.replace(',',""))
}
fn credits(labels:&[String])->Option<String>{
    let mut found=None;
    for (i,text) in labels.iter().enumerate(){
        for prefix in ["可用积分","剩余积分","积分余额","当前可用积分","总可用积分","Available credits","Remaining credits"]{
            let Some(s)=text.trim().strip_prefix(prefix) else{continue};
            let s=s.trim().trim_start_matches([':','：']).trim();
            let value=if s.is_empty(){labels.get(i+1).and_then(|n|number(n))}else{number(s)};
            if let Some(n)=value{
                if found.as_ref().is_some_and(|old|old!=&n){return None}
                found=Some(n);
            }
        }
    }
    found
}

unsafe extern "system" fn settings_window(hwnd:HWND,param:isize)->i32{
    if IsWindowVisible(hwnd)==0{return 1}
    let mut title=[0u16;96];
    let len=GetWindowTextW(hwnd,title.as_mut_ptr(),96);
    if len<=0{return 1}
    let name=String::from_utf16_lossy(&title[..len as usize]);
    if !matches!(name.as_str(),"设置"|"WorkBuddy 设置"|"设置 - WorkBuddy"|"WorkBuddy - 设置"|"Settings"|"WorkBuddy Settings"|"Settings - WorkBuddy"|"WorkBuddy - Settings"){return 1}
    let mut pid=0;
    GetWindowThreadProcessId(hwnd,&mut pid);
    if let Some(path)=crate::taskbar::process_path(pid){
        if path.file_name().is_some_and(|n|n.eq_ignore_ascii_case("WorkBuddy-app.exe")||n.eq_ignore_ascii_case("WorkBuddy.exe")){
            *(param as *mut Option<(HWND,PathBuf)>)=Some((hwnd,path));
            return 0
        }
    }
    1
}
struct Apartment;
impl Drop for Apartment{fn drop(&mut self){unsafe{CoUninitialize()}}}
unsafe fn read(hwnd:HWND)->Option<String>{
    CoInitializeEx(None,COINIT_MULTITHREADED).ok().ok()?;
    let _apt=Apartment;
    let api:IUIAutomation=CoCreateInstance(&CUIAutomation,None,CLSCTX_INPROC_SERVER).ok()?;
    let root=api.ElementFromHandle(windows::Win32::Foundation::HWND(hwnd)).ok()?;
    let cond=api.CreatePropertyCondition(UIA_ControlTypePropertyId,&windows::Win32::System::Variant::VARIANT::from(UIA_TextControlTypeId.0)).ok()?;
    let controls=root.FindAll(TreeScope_Descendants,&cond).ok()?;
    let mut labels=Vec::new();
    for i in 0..controls.Length().ok()?.min(250){
        let item=controls.GetElement(i).ok()?;
        if item.CurrentIsOffscreen().ok()?.as_bool(){continue}
        let text=item.CurrentName().ok()?.to_string();
        labels.push(if text.len()<=120{text}else{String::new()});
    }
    credits(&labels)
}
pub(super) fn query()->Result<Vec<Value>,&'static str>{
    let mut target:Option<(HWND,PathBuf)>=None;
    unsafe{EnumWindows(Some(settings_window),(&mut target as *mut Option<(HWND,PathBuf)>) as isize);}
    let (hwnd,path)=target.ok_or("请打开 WorkBuddy 设置中的套餐与用量页，再查询")?;
    let _image=super::codex::verified(&path,&["Tencent Technology (Shenzhen) Company Limited"]).ok_or("不能验证 WorkBuddy 签名")?;
    let n=unsafe{read(hwnd)}.ok_or("当前页面未提供可识别的可用积分")?;
    Ok(vec![json!({"name":"WorkBuddy · 可用积分","agent":"WorkBuddy","source":"本机设置","label":"可用积分","summary":format!("{n} 积分"),"updated":crate::config::now()})])
}
#[test]
fn explicit_balance_only(){
    if std::env::var_os("XINGXU_TEST_WORKBUDDY_INSTALL").is_some(){assert!(installed());}
    let parse=|s:&[&str]|credits(&s.iter().map(|v|v.to_string()).collect::<Vec<_>>());
    assert_eq!(parse(&["可用积分","1,234.5"]),Some("1234.5".into()));
    assert_eq!(parse(&["剩余积分：0 积分"]),Some("0".into()));
    for a in [&["本月消耗","500"],&["积分余额","500/1000"],&["剩余积分","60%"],&["可用积分","1,2"],&["剩余积分 4","可用积分 7"]]{assert!(parse(a).is_none());}
}
