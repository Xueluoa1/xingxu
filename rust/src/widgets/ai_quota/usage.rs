//! Public numeric exports only. Claude supplies the status line on stdin.
use super::{codex::ordinary, num};
use crate::config::{atomic,now};
use serde_json::{json,Value};
use std::{io::Read,path::Path};

pub(super) fn reset(v:&Value)->Value{
    if let Some(n)=v.as_u64(){
        let ms=if n<10_000_000_000{n*1000}else{n};
        if (946684800000..4102444800000).contains(&ms){return json!(ms)}
    }
    if let Some(s)=v.as_str(){
        if (19..=35).contains(&s.len())&&s.as_bytes().get(10)==Some(&b'T')&&
           s.bytes().all(|b|b.is_ascii_digit()||b"-T:Z+.".contains(&b)){return json!(s)}
    }
    Value::Null
}
pub(super) fn row(agent:&str,label:&str,used:f64,stamp:u64,reset:Value,source:&str)->Value{
    json!({"name":format!("{agent} · {label}"),"agent":agent,"label":label,"source":source,
        "summary":format!("剩余 {:.1}%",100.-used),"used":used,"updated":stamp,"reset":reset})
}
fn pct(v:&Value)->Option<f64>{num(v).filter(|n|(0.0..=100.).contains(n))}
fn windows(agent:&str,v:&Value,stamp:u64)->Vec<Value>{
    let mut out=vec![];
    for (key,label) in [("five_hour","5 小时"),("seven_day","每周"),("seven_day_sonnet","Sonnet 每周"),("spend_limit","消费上限"),
                        ("primary","主窗口"),("secondary","次窗口")]{
        let w=&v["rate_limits"][key];
        let Some(used)=pct(&w["used_percentage"]).or_else(||pct(&w["used_percent"])) else{continue};
        let at=w.get("resets_at").unwrap_or(&w["reset_at"]);
        out.push(row(agent,label,used,stamp,reset(at),"本机摘要"));
    }
    if out.is_empty(){
        if let Some(used)=pct(&v["used_percent"]){out.push(row(agent,"额度",used,stamp,reset(&v["resets_at"]),"本机摘要"));}
    }
    out
}
fn read(path:&Path)->Option<(Value,u64)>{
    if !ordinary(path.parent()?,true){return None}
    let bytes=crate::vault::read_sealed(path,512*1024).ok()?;
    let v=serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()?;
    let stamp=path.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
    Some((v,stamp))
}
pub(super) fn local(root:&Path)->Vec<Value>{
    let mut out=vec![];
    for (dir,name) in [(".codex","Codex"),(".claude","Claude Code")]{
        let mut found=vec![];
        let mut latest=0;
        for path in [root.join(dir).join("usage.json"),root.join(".xingxu-quota").join("claude.json")]{
            if dir==".codex"&&!path.ends_with("usage.json"){continue}
            if let Some((v,t))=read(&path){
                let rows=windows(name,&v,t);
                if !rows.is_empty()&&t>latest{found=rows;latest=t;}
            }
        }
        out.extend(found);
    }
    if let Some((v,stamp))=read(&root.join(".claude/stats-cache.json")){
        if let Some(total)=v["totalSessions"].as_u64(){
            out.push(json!({"name":"Claude Code 累计","agent":"Claude Code","label":"历史统计",
                "source":"本机摘要","summary":format!("{total} 次会话"),"updated":stamp}));
        }
    }
    out
}

fn sanitize(v:&Value)->Value{
    let mut result=json!({"rate_limits":{}});
    for key in ["five_hour","seven_day","seven_day_sonnet","spend_limit"]{
        let w=&v["rate_limits"][key];
        if let Some(n)=pct(&w["used_percentage"]){
            result["rate_limits"][key]=json!({"used_percentage":n,"resets_at":reset(&w["resets_at"])});
        }
    }
    result
}
pub(crate) fn claude_statusline(){
    let mut buf=crate::vault::Secret(Vec::new());
    if std::io::stdin().take(524289).read_to_end(&mut buf.0).is_err()||buf.0.len()>524288{return}
    let Ok(mut v)=serde_json::from_slice::<Value>(&buf.0) else{return};
    let summary=sanitize(&v);
    super::super::wipe_data(&mut v);
    let rows=windows("Claude Code",&summary,now());
    if rows.is_empty(){return}
    let Some(root)=std::env::var_os("USERPROFILE") else{return};
    let dir=Path::new(&root).join(".xingxu-quota");
    if std::fs::create_dir(&dir).is_err()&&!ordinary(&dir,true){return}
    let _=atomic(&dir.join("claude.json"),summary.to_string().as_bytes());
    let text=rows.iter().map(|r|format!("{} {}",r["label"].as_str().unwrap(),r["summary"].as_str().unwrap())).collect::<Vec<_>>().join("  |  ");
    let _=std::io::Write::write_all(&mut std::io::stdout(),text.as_bytes());
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn claude_status_is_numeric_and_preserves_zero(){
        let v=json!({"session_id":"private","rate_limits":{"five_hour":{"used_percentage":0,"resets_at":1800000000u64,"other":"private"},
            "seven_day":{"used_percentage":91.2},"spend_limit":{"used_percentage":101}}});
        let safe=sanitize(&v);
        assert!(!safe.to_string().contains("private"));
        let rows=windows("Claude Code",&safe,123);
        assert_eq!(rows.len(),2);assert_eq!(rows[0]["used"],0.0);
        assert_eq!(rows[0]["reset"],1800000000000u64);assert_eq!(rows[1]["used"],91.2);
        assert!(windows("Claude Code",&json!({"rate_limits":{}}),0).is_empty());
    }
}
