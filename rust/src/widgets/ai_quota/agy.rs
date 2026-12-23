//! Signed Google CLI only. Interactive login is a separate control-center action.
use super::{codex::{ordinary,verified},usage};
use crate::config::{list,now,string};
use serde_json::Value;
use std::{os::windows::process::CommandExt,path::PathBuf,
    process::{Command,Stdio},sync::Mutex,time::{Duration,Instant}};

type Result<T>=std::result::Result<T,&'static str>;
const MISSING:&str="请在 AI 额度设置里准备反重力查询工具";
const FAILED:&str="未取得反重力额度，请检查 agy 登录状态、版本和网络";
static GATE:Mutex<Option<Instant>>=Mutex::new(None);
pub(super) fn installed(profile:&std::path::Path)->Option<PathBuf>{
    let private=profile.join("QuotaTools");
    if ordinary(&private,true)&&ordinary(&private.join("agy.exe"),false){return Some(private.join("agy.exe"))}
    for (root,parts) in [("LOCALAPPDATA","agy/bin"),("USERPROFILE",".local/bin"),("LOCALAPPDATA","Programs/antigravity/resources/bin")]{
        let Some(folder)=std::env::var_os(root)else{continue};
        let mut dir=PathBuf::from(folder);
        if !parts.split('/').all(|part|{dir.push(part);ordinary(&dir,true)}){continue}
        let path=dir.join("agy.exe");
        if ordinary(&path,false){return Some(path)}
    }
    None
}
fn parse(v:&Value,stamp:u64)->Result<Vec<Value>>{
    let cmd=&v["command"];
    if v["status"]!="SUCCESS" || cmd["name"]!="usage"{return Err(FAILED)}
    let mut out=vec![];
    for (i,g) in list(&cmd["data"]["groups"]).iter().take(16).enumerate(){
        let group=string(&g["name"]);
        let label=if (1..=35).contains(&group.len())&&group.bytes().all(|b|b.is_ascii_alphanumeric()||b" .-()+/".contains(&b)){
            group.to_string()
        }else{format!("模型组 {}",i+1)};
        for b in list(&g["buckets"]).iter().take(6){
            if b["disabled"]==true{continue}
            let Some(f)=b["remaining_fraction"].as_f64().filter(|n|(0.0..=1.0).contains(n)) else{continue};
            let window=match string(&b["window"]){"5h"=>"5 小时","weekly"=>"每周","daily"=>"每天",_=>"额度"};
            out.push(usage::row("Antigravity",&format!("{label} · {window}"),100.-f*100.,stamp,usage::reset(&b["reset_time"]),"官方 CLI"));
        }
    }
    if out.is_empty(){Err(FAILED)}else{Ok(out)}
}
pub(super) fn login(profile:&std::path::Path,stop:&dyn Fn()->bool)->Result<()>{
    let mut gate=GATE.try_lock().map_err(|_|"反重力客户端正在使用中")?;
    let path=installed(profile).ok_or(MISSING)?;
    let image=verified(&path,&["Google LLC"]).ok_or("无法验证 agy 的 Google 签名")?;
    if stop(){return Err("已取消")}
    let mut child=Command::new(&path).arg("login").creation_flags(0x08000000)
        .current_dir(path.parent().ok_or(MISSING)?).stdin(Stdio::null()).stdout(Stdio::null())
        .stderr(Stdio::null()).spawn().map_err(|_|FAILED)?;
    drop(image);
    let start=Instant::now();
    while !stop()&&start.elapsed()<Duration::from_secs(240){
        match child.try_wait(){
            Ok(Some(status)) if status.success()=>{*gate=None;return Ok(())}
            Ok(Some(_))=>return Err("Google 登录未完成"),
            Ok(None)=>std::thread::sleep(Duration::from_millis(100)),
            Err(_)=>break,
        }
    }
    let _=child.kill();let _=child.wait();Err("登录已取消或超时")
}
pub(super) fn query(profile:&std::path::Path,stop:&dyn Fn()->bool)->Result<Vec<Value>>{
    let mut gate=GATE.try_lock().map_err(|_|"正在查询反重力额度")?;
    if gate.is_some_and(|last|last.elapsed()<Duration::from_secs(15)){return Err("请间隔 15 秒再查询反重力额度")}
    let path=installed(profile).ok_or(MISSING)?;
    *gate=Some(Instant::now());
    let (code,data)=super::client::run(&path,super::client::Action::GoogleUsage,stop)?;
    if code!=0{return Err(FAILED)}
    parse(&serde_json::from_slice(&data.0).map_err(|_|FAILED)?,now())
}
pub(super) fn signed_in(profile:&std::path::Path,stop:&dyn Fn()->bool)->Result<bool>{
    let path=installed(profile).ok_or(MISSING)?;
    match super::client::run(&path,super::client::Action::GoogleStatus,stop)?.0{
        0=>Ok(true),1=>Ok(false),_=>Err("无法确认反重力登录状态，请检查 agy 版本")
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn windows_distinguish_empty_from_exhausted(){
        let v=serde_json::json!({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini","buckets":[
            {"remaining_fraction":0.72,"window":"5h","reset_time":"2027-01-03T12:00:00Z"},{"remaining_fraction":0,"window":"weekly"},
            {"disabled":true,"remaining_fraction":0},{"remaining_fraction":1.2},{}]}]}}});
        let rows=parse(&v,1).unwrap();assert_eq!(rows.len(),2);assert_eq!(rows[0]["used"],28.);
        assert_eq!(rows[1]["used"],100.);assert!(parse(&Value::Null,0).is_err());
    }
}
