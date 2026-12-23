//! Signed desktop client only. This module never opens auth files or session logs.
use crate::config::now;
use serde_json::{json, Value};
use std::{
    fs::{File,OpenOptions}, io::{Read,Write}, mem::{size_of,zeroed},
    os::windows::{ffi::OsStrExt,fs::{MetadataExt,OpenOptionsExt},io::AsRawHandle,process::CommandExt},
    path::{Path,PathBuf}, process::{Child,Command,Stdio}, ptr::{null,null_mut},
    sync::Mutex, time::{Duration,Instant},
};
use windows_sys::Win32::{
    Security::{Cryptography::{CertGetNameStringW,CERT_NAME_SIMPLE_DISPLAY_TYPE},WinTrust::*},
    System::{Pipes::PeekNamedPipe,Threading::WaitForSingleObject},
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT,FILE_SHARE_READ},
};

type Result<T>=std::result::Result<T,&'static str>;
const MISSING:&str="未找到本机 Codex 桌面客户端";
const FAILED:&str="Codex 未返回额度，请检查客户端登录和网络";
const CANCELLED:&str="查询已取消";
static GATE:Mutex<Option<(Instant,Vec<Value>)>>=Mutex::new(None);

pub(super) fn ordinary(path:&Path,dir:bool)->bool{
    path.symlink_metadata().is_ok_and(|m|m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT==0 &&
        if dir{m.is_dir()}else{m.is_file()})
}
pub(super) fn installed()->Option<PathBuf>{
    let mut bin=PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    for part in ["OpenAI","Codex","bin"]{
        bin.push(part);
        if !ordinary(&bin,true){return None}
    }
    std::fs::read_dir(bin).ok()?.flatten().filter_map(|entry|{
        let name=entry.file_name();
        let name=name.to_str()?;
        if name.len()!=16||!name.bytes().all(|b|b.is_ascii_hexdigit())||!ordinary(&entry.path(),true){return None}
        let exe=entry.path().join("codex.exe");
        if !ordinary(&exe,false){return None}
        Some((exe.metadata().ok()?.modified().ok()?,exe))
    }).max_by_key(|v|v.0).map(|v|v.1)
}

// Keep the verified image open without write/delete sharing through CreateProcess.
pub(super) fn verified(path:&Path,publishers:&[&str])->Option<File>{
    let file=OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let wide:Vec<_>=path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe{
        let mut info=WINTRUST_FILE_INFO{cbStruct:size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath:wide.as_ptr(),hFile:file.as_raw_handle(),pgKnownSubject:null_mut()};
        let mut data:WINTRUST_DATA=zeroed();
        data.cbStruct=size_of::<WINTRUST_DATA>() as u32;
        data.dwUnionChoice=WTD_CHOICE_FILE;
        data.Anonymous.pFile=&mut info;
        data.dwUIChoice=WTD_UI_NONE;
        data.dwProvFlags=WTD_CACHE_ONLY_URL_RETRIEVAL;
        data.dwStateAction=WTD_STATEACTION_VERIFY;
        let mut action=WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let trusted=WinVerifyTrustEx(null_mut(),&mut action,&mut data)==0;
        let publisher=||->Option<String>{
            let provider=WTHelperProvDataFromStateData(data.hWVTStateData);
            if provider.is_null(){return None}
            let signer=WTHelperGetProvSignerFromChain(provider,0,0,0);
            if signer.is_null(){return None}
            let leaf=WTHelperGetProvCertFromChain(signer,0).as_ref()?;
            if leaf.pCert.is_null(){return None}
            let mut name=[0u16;128];
            let n=CertGetNameStringW(leaf.pCert,CERT_NAME_SIMPLE_DISPLAY_TYPE,0,null(),name.as_mut_ptr(),128);
            if n<=1||n>128{return None}
            String::from_utf16(&name[..n as usize-1]).ok()
        };
        let valid=trusted && publisher().as_deref().is_some_and(|name|publishers.contains(&name));
        data.dwStateAction=WTD_STATEACTION_CLOSE;
        WinVerifyTrustEx(null_mut(),&mut action,&mut data);
        valid.then_some(file)
    }
}

fn rows(result:&Value,stamp:u64)->Result<Vec<Value>>{
    let bucket=result["rateLimitsByLimitId"].get("codex").unwrap_or(&result["rateLimits"]);
    if bucket["limitId"].as_str().is_some_and(|id|id!="codex"){return Err(FAILED)}
    let mut out=vec![];
    for key in ["primary","secondary"]{
        let w=&bucket[key];
        let Some(used)=w["usedPercent"].as_f64().filter(|n|(0.0..=100.).contains(n)) else{continue};
        let Some(minutes)=w["windowDurationMins"].as_u64().filter(|m|*m>0) else{continue};
        let period=match minutes{
            10080=>"每周".to_string(),
            m if m%1440==0=>format!("{} 天",m/1440),
            m if m%60==0=>format!("{} 小时",m/60),
            m=>format!("{m} 分钟"),
        };
        let reset=w["resetsAt"].as_u64().and_then(|v|v.checked_mul(1000)).filter(|r|*r>stamp);
        out.push(json!({"name":format!("Codex · {period}"),"agent":"Codex","label":period,"source":"客户端","summary":format!("剩余 {:.1}%",100.-used),
            "used":used,"updated":stamp,"reset":reset,"codex":true}));
    }
    if out.is_empty(){Err("当前 Codex 登录方式未提供订阅额度")}else{Ok(out)}
}

// stdio is private to this invocation. Only initialize and read limits.
// Never forward the raw response, diagnostics or unrelated notifications.
fn read_limits(child:&mut Child,stop:&dyn Fn()->bool)->Result<Vec<Value>>{
    let input=child.stdin.as_mut().ok_or(FAILED)?;
    let output=child.stdout.as_mut().ok_or(FAILED)?;
    writeln!(input,"{}",json!({"method":"initialize","id":1,"params":{"clientInfo":{
        "name":"xingxu","title":"XingXu","version":env!("CARGO_PKG_VERSION")}}})).map_err(|_|FAILED)?;
    let deadline=Instant::now()+Duration::from_secs(15);
    let mut buf=Vec::new();
    let mut chunk=[0u8;4096];
    let mut requested=false;
    while Instant::now()<deadline{
        if stop(){return Err(CANCELLED)}
        let mut available=0;
        if unsafe{PeekNamedPipe(output.as_raw_handle(),null_mut(),0,null_mut(),&mut available,null_mut())}==0{return Err(FAILED)}
        if available==0{std::thread::sleep(Duration::from_millis(50));continue}
        let count=output.read(&mut chunk[..(available as usize).min(4096)]).map_err(|_|FAILED)?;
        if count==0||buf.len()+count>256*1024{return Err(FAILED)}
        buf.extend_from_slice(&chunk[..count]);
        while let Some(end)=buf.iter().position(|&b|b==b'\n'){
            let msg=serde_json::from_slice::<Value>(&buf[..end]);
            buf.drain(..=end);
            let Ok(v)=msg else{continue};
            if v["id"]==1 && !requested{
                if !v["result"].is_object(){return Err(FAILED)}
                input.write_all(b"{\"method\":\"initialized\",\"params\":{}}\n{\"method\":\"account/rateLimits/read\",\"id\":2}\n").map_err(|_|FAILED)?;
                requested=true;
            }else if v["id"]==2 && requested{
                if !v["result"].is_object(){return Err(FAILED)}
                return rows(&v["result"],now())
            }
        }
    }
    Err("查询 Codex 额度超时")
}
pub(super) fn query(stop:&dyn Fn()->bool)->Result<Vec<Value>>{
    let mut gate=GATE.try_lock().map_err(|_|"正在查询 Codex 额度")?;
    if let Some((t,cards))=gate.as_ref(){
        if t.elapsed()<Duration::from_secs(15){
            return if cards.is_empty(){Err("请间隔 15 秒再查询 Codex 额度")}else{Ok(cards.clone())}
        }
    }
    let path=installed().ok_or(MISSING)?;
    if stop(){return Err(CANCELLED)}
    let image=verified(&path,&["OpenAI OpCo, LLC","OpenAI, L.L.C."]).ok_or("无法验证 Codex 客户端签名，请更新官方桌面版")?;
    if stop(){return Err(CANCELLED)}
    *gate=Some((Instant::now(),vec![]));
    let mut child=Command::new(&path).args(["app-server","--listen","stdio://"])
        .current_dir(path.parent().ok_or(MISSING)?).creation_flags(0x08000000)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_|"无法启动 Codex 客户端")?;
    drop(image);
    let result=read_limits(&mut child,stop);
    drop(child.stdin.take());
    if unsafe{WaitForSingleObject(child.as_raw_handle(),1000)}!=0{let _=child.kill();}
    let _=child.wait();
    if let Ok(cards)=&result{*gate=Some((Instant::now(),cards.clone()));}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn windows_remain_separate_and_only_counters_leave(){
        let v=json!({"rateLimits":{"primary":{"usedPercent":99,"windowDurationMins":60}},
            "rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":0,"windowDurationMins":300,"resetsAt":20},
            "secondary":{"usedPercent":50.5,"windowDurationMins":10080},"other":"not-public"}}});
        let r=rows(&v,5000).unwrap();
        assert_eq!(r.len(),2);assert_eq!(r[0]["summary"],"剩余 100.0%");assert_eq!(r[0]["reset"],20000);
        assert_eq!(r[1]["summary"],"剩余 49.5%");assert!(r[1]["reset"].is_null());
        assert!(!json!(r).to_string().contains("not-public"));
        assert!(rows(&json!({"rateLimits":{"primary":{"usedPercent":null,"windowDurationMins":300}}}),0).is_err());
        assert!(rows(&json!({"rateLimits":{"primary":{"usedPercent":101,"windowDurationMins":300}}}),0).is_err());
        assert!(rows(&v["rateLimitsByLimitId"],0).is_err());
    }
    #[test]
    #[ignore="requires signed desktop client and a signed-in Codex account"]
    fn live_codex_limits(){
        let data=query(&||false).expect("signed Codex usage query");
        assert!(!data.is_empty());
        for w in data{println!("{} {} reset={}",w["name"],w["summary"],w["reset"]);}
    }
}
