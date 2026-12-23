//! Query Claude Code's built-in /usage. Do not inspect its settings, auth or transcripts.
use super::{client::{run,Action},codex::ordinary,usage};
use crate::config::{now,string};
use serde_json::Value;
use std::{path::{Path,PathBuf},sync::Mutex,time::{Duration,Instant}};
use regex::Regex;

const MISSING:&str="未找到官方 Claude Code 客户端";
const NO_LIMITS:&str="Claude Code 已登录，但未返回订阅额度。可接入状态栏或选取官网用量。";
const FAILED:&str="客户端未提供内置 /usage 结果，请检查 Claude Code 版本";
type Result<T>=std::result::Result<T,&'static str>;
static GATE:Mutex<Option<(Instant,Result<Vec<Value>>)>>=Mutex::new(None);

fn bundled(base:&Path)->Option<PathBuf>{
    if !ordinary(base,true){return None}
    let mut candidates=vec![];
    for version in std::fs::read_dir(base).ok()?.flatten(){
        let name=version.file_name();
        let Some(ver)=name.to_str().and_then(|s|s.split('.').map(str::parse::<u32>).collect::<std::result::Result<Vec<_>,_>>().ok()) else{continue};
        if ver.len()!=3||!ordinary(&version.path(),true){continue}
        let Ok(dirs)=std::fs::read_dir(version.path())else{continue};
        for sub in dirs.flatten(){
            let id=sub.file_name();
            let Some(id)=id.to_str() else{continue};
            if !(8..=64).contains(&id.len())||!id.bytes().all(|b|b.is_ascii_hexdigit())||!ordinary(&sub.path(),true){continue}
            let exe=sub.path().join("claude.exe");
            if ordinary(&exe,false){candidates.push((ver.clone(),exe))}
        }
    }
    candidates.into_iter().max_by(|a,b|a.0.cmp(&b.0)).map(|v|v.1)
}
pub(super) fn installed()->Option<PathBuf>{
    if let Some(home)=std::env::var_os("USERPROFILE"){
        let dir=Path::new(&home).join(".local/bin");
        let bin=dir.join("claude.exe");
        if ordinary(&dir,true)&&ordinary(&bin,false){return Some(bin)}
    }
    let root=PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    for name in ["Claude-3p","Claude"]{
        let app=root.join(name);
        if ordinary(&app,true){
            if let Some(exe)=bundled(&app.join("claude-code")){return Some(exe)}
        }
    }
    None
}
fn status(path:&Path,stop:&dyn Fn()->bool)->Result<bool>{
    let (code,bytes)=run(path,Action::ClaudeStatus,stop)?;
    let mut v:Value=serde_json::from_slice(&bytes.0).map_err(|_|"无法确认 Claude Code 登录状态")?;
    let signed=v["loggedIn"].as_bool();
    super::super::wipe_data(&mut v);
    match (code,signed){
        (0,Some(true))=>Ok(true),(1,Some(false))|(0,Some(false))=>Ok(false),
        _=>Err("无法确认 Claude Code 登录状态"),
    }
}
pub(super) fn signed_in(stop:&dyn Fn()->bool)->Result<bool>{
    status(&installed().ok_or(MISSING)?,stop)
}
// The client is started in UTC. Only decode explicitly UTC timestamps.
fn reset_time(text:&str,stamp:u64)->Option<u64>{
    let re=Regex::new(r"(?i)^resets? (?:(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) (\d{1,2}),? )?(\d{1,2})(?::(\d{2}))? ?(am|pm)? \((?:Etc/)?(?:UTC|GMT)\)$").ok()?;
    let c=re.captures(text.trim())?;
    let mut hour=c[3].parse::<u64>().ok()?;
    let minute=c.get(4).map_or("0",|v|v.as_str()).parse::<u64>().ok()?;
    if let Some(meridiem)=c.get(5){
        if !(1..=12).contains(&hour){return None}
        hour=hour%12+if meridiem.as_str().eq_ignore_ascii_case("pm"){12}else{0};
    }
    if hour>=24||minute>=60{return None}
    let time=(hour*60+minute)*60000;
    let day=86400000;
    if let Some(mon)=c.get(1){
        let date=c[2].parse::<u32>().ok()?;
        if !(1..=31).contains(&date){return None}
        let year=1970+stamp/31556952000;
        return (year-1..=year+2).filter_map(|y|{
            let s=format!("{date} {} {y} 00:00:00 +0000",mon.as_str());
            let t=mailparse::dateparse(&s).ok()? as u64*1000+time;
            (t>stamp&&t<=stamp+8*day).then_some(t)
        }).next()
    }
    let t=stamp/day*day+time;
    let t=if t<=stamp{t+day}else{t};
    (t<=stamp+5*3600000+60000).then_some(t)
}
fn parse(v:&Value,stamp:u64)->Result<Vec<Value>>{
    if v["local_command"]!="usage"||v["is_error"]!=false||v["num_turns"]!=0{return Err(FAILED)}
    let re=Regex::new(r"(?i)^(Current session|Current week(?: \((?:all models|sonnet only|opus only|sonnet|opus)\))?)\s*:\s*(\d{1,3}(?:\.\d+)?)%\s+(used|remaining|left)(?:\s*[·,;—-]\s*(resets? .+))?$").unwrap();
    let mut rows=vec![];
    for line in string(&v["result"]).lines().take(64){
        let Some(c)=re.captures(line.trim())else{continue};
        let Some(n)=c[2].parse::<f64>().ok().filter(|n|(0.0..=100.).contains(n))else{continue};
        let title=c[1].to_ascii_lowercase();
        let label=if title=="current session"{"5 小时"}else if title.contains("sonnet"){"Sonnet 每周"}else if title.contains("opus"){"Opus 每周"}else{"每周"};
        let used=if c[3].eq_ignore_ascii_case("used"){n}else{100.-n};
        if rows.iter().any(|r:&Value|r["label"]==label){continue}
        let stamp_reset=c.get(4).and_then(|m|reset_time(m.as_str(),stamp));
        rows.push(usage::row("Claude Code",label,used,stamp,serde_json::json!(stamp_reset),"客户端"));
    }
    if rows.is_empty(){Err(NO_LIMITS)}else{Ok(rows)}
}
pub(super) fn query(stop:&dyn Fn()->bool)->Result<Vec<Value>>{
    let mut gate=GATE.try_lock().map_err(|_|"正在查询 Claude Code")?;
    if let Some((t,result))=&*gate{
        if t.elapsed()<Duration::from_secs(15){return result.clone()}
    }
    let path=installed().ok_or(MISSING)?;
    if !status(&path,stop)?{return Err("Claude Code 尚未登录，请先在客户端登录")}
    let (code,bytes)=run(&path,Action::ClaudeUsage,stop)?;
    if code!=0{return Err(FAILED)}
    let mut v=serde_json::from_slice::<Value>(&bytes.0).map_err(|_|FAILED)?;
    let result=parse(&v,now());
    super::super::wipe_data(&mut v);
    *gate=Some((Instant::now(),result.clone()));
    result
}
#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    #[test]
    fn requires_actual_quota_windows(){
        let mut v=json!({"local_command":"usage","is_error":false,"num_turns":0,"result":"Estimated cost: $0\nUsage: 0 input, 0 output, 0 cache read"});
        assert_eq!(parse(&v,0),Err(NO_LIMITS));
        v["result"]=json!("Current session: 0% used · resets 1:05pm (UTC)\nCurrent week (all models): 65.5% used · resets Dec 25, 1:05pm (UTC)\nCurrent week (Sonnet only): 100% used\nCurrent week (Opus): 108% used\nignored private");
        let stamp=mailparse::dateparse("21 Dec 2026 10:00:00 +0000").unwrap() as u64*1000;
        let rows=parse(&v,stamp).unwrap();
        assert_eq!(rows.len(),3);assert_eq!(rows[0]["used"],0.);assert_eq!(rows[1]["used"],65.5);assert_eq!(rows[2]["used"],100.);
        assert_eq!(rows[0]["reset"],stamp+185*60000);assert_eq!(rows[1]["reset"],stamp+185*60000+4*86400000);
        assert!(!json!(rows).to_string().contains("private"));
        v["local_command"]=Value::Null;
        assert_eq!(parse(&v,stamp),Err(FAILED));
    }
    #[test]
    #[ignore="requires a signed-in Claude Code client"]
    fn live_claude_status_and_limits(){
        assert_eq!(signed_in(&||false),Ok(true));
        match query(&||false){
            Ok(rows)=>println!("signed in, windows={}",rows.len()),
            Err(NO_LIMITS)=>println!("signed in, no subscription limits supplied"),
            Err(e)=>panic!("{e}"),
        }
    }
}
