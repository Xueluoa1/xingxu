//! Only numeric usage summaries leave this worker. Never load CLI auth or session files.
mod codex;
mod workbuddy;
mod client;
mod claude;
mod usage;
mod agy;
mod google;
mod page;
use super::{http, Context};
use crate::{config::{list,now,string},vault::{Entry,Secret}};
use serde_json::{json,Value};
use std::{path::Path,time::{Duration,Instant},sync::mpsc::RecvTimeoutError};
use url::Url;

fn endpoint(provider:&str, custom:&str)->Option<String>{
    match provider{
        "DeepSeek"=>Some("https://api.deepseek.com/user/balance".into()),
        "OpenRouter"=>Some("https://openrouter.ai/api/v1/credits".into()),
        "OpenAI"|"Anthropic"|"SiliconFlow"|"Devin"|"兼容接口"=>{
            let url=Url::parse(custom).ok()?;
            if !custom.is_ascii() || custom.len()>240 || !custom.starts_with("https://") ||
                !http::allowed_host(url.host_str()?) || url.port().is_some() ||
                custom.contains(['@','?','#','\\','%'])||url.as_str()!=custom ||
                !url.path().bytes().all(|b|b.is_ascii_alphanumeric()||b"/._-".contains(&b)) ||
                url.path().split('/').any(|s|s.len()>24||s.starts_with("sk-")){return None}
            Some(custom.into())
        }
        _=>None
    }
}
fn num(v:&Value)->Option<f64>{
    v.as_f64().or_else(||string(v).parse().ok()).filter(|n|n.abs()<=1e12)
}
pub fn normalize(p:&Value)->Value{
    let mut cards=Vec::<Value>::new();
    let mut pins=0;
    for c in list(&p["cards"]).iter().take(12){
        let id=string(&c["id"]);
        if !(1..=40).contains(&id.len())||!id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-')||cards.iter().any(|v|v["id"]==id){continue}
        let provider=string(&c["provider"]);
        let Some(url)=endpoint(provider,string(&c["endpoint"])) else{continue};
        let pinned=c["pinned"]==true&&pins<2;
        pins+=usize::from(pinned);
        let percent=c["percent"]==true;
        cards.push(json!({"id":id,"provider":provider,"endpoint":url,"pinned":pinned,
            "limit":num(&c["limit"]).unwrap_or(0.).max(0.),"percent":percent,
            "threshold":num(&c["threshold"]).unwrap_or(0.).clamp(0.,if percent{100.}else{1e12})}));
    }
    let minutes=p["refreshMinutes"].as_u64().unwrap_or_default();
    let mut out=json!({"enabled":p["enabled"]==true,"consented":p["consented"]==true,"localProbe":p["localProbe"]==true,
        "codexAccount":p["enabled"]==true&&p["codexAccount"]==true,
        "claudeAccount":p["enabled"]==true&&p["claudeAccount"]==true,
        "agyAccount":p["enabled"]==true&&p["agyAccount"]==true,"pages":page::normalize(p),
        "refreshMinutes":if minutes==0{0}else{minutes.clamp(15,60)},"cards":cards});
    let group=string(&p["agyIslandGroup"]);
    if (1..=35).contains(&group.len())&&group.bytes().all(|b|b.is_ascii_alphanumeric()||b" .-()+/".contains(&b)){
        out["agyIslandGroup"]=json!(group);
    }
    if p["enabled"]==true&&p["workbuddyAccount"]==true{out["workbuddyAccount"]=json!(true);}
    out
}
fn retained(p:&Value,c:&Value)->bool{
    list(&p["cards"]).iter().any(|x|x["id"]==c["id"]&&x["provider"]==c["provider"]&&x["endpoint"]==c["endpoint"])
}
pub fn sensitive(old:&Value,new:&Value)->bool{
    (new["workbuddyAccount"]==true&&old["workbuddyAccount"]!=true)||
    (new["codexAccount"]==true&&old["codexAccount"]!=true)||
    (new["claudeAccount"]==true&&old["claudeAccount"]!=true)||
    (new["agyAccount"]==true&&old["agyAccount"]!=true)||
    list(&new["pages"]).iter().any(|meter|!list(&old["pages"]).contains(meter))||
    (new["localProbe"]==true&&old["localProbe"]!=true)||
    (new["refreshMinutes"]!=0&&new["refreshMinutes"]!=old["refreshMinutes"])||
    list(&new["cards"]).iter().any(|c|!retained(old,c))
}
pub fn cleanup(profile:&Path,old:&Value,new:&Value){
    for c in list(&old["cards"]).iter().filter(|c|!retained(new,c)){
        if let Ok(e)=Entry::new(profile,"ai_quota",string(&c["id"])){let _=e.delete();}
    }
}
fn seal(e:&Entry,url:&str,key:&str,low:bool)->Result<(),&'static str>{
    if !(1..=4096).contains(&key.len())||!key.bytes().all(|b|b.is_ascii_graphic()){return Err("密钥格式无效")}
    e.write(Secret(format!("{url}\n{}\n{key}",u8::from(low)).into_bytes()))
}
fn unlock<'a>(blob:&'a [u8],url:&str)->Option<(bool,&'a str)>{
    let (saved,rest)=std::str::from_utf8(blob).ok()?.split_once('\n')?;
    let (flag,key)=rest.split_once('\n')?;
    (saved==url).then_some((flag=="1",key))
}
fn balance(c:&Value,v:&Value)->Option<(f64,Option<f64>,&'static str)>{
    let data=&v["data"];
    let (left,total,unit)=match string(&c["provider"]){
        "DeepSeek"=>{
            let row=&v["balance_infos"][0];
            (num(&row["total_balance"])?,None,if row["currency"]=="CNY"{"¥"}else{"$"})
        },
        "OpenRouter"=>{
            let total=num(&data["total_credits"])?;
            (total-num(&data["total_usage"])?,Some(total),"$")
        },
        _=>{
            if v.get("error").is_some_and(|e|!e.is_null())||v["success"]==false{return None}
            let obj=if data.is_object(){data}else{v};
            let left=["balance","totalBalance","remaining","total_available"].iter().find_map(|&k|num(&obj[k]))?;
            (left,num(&obj["total"]),match string(&obj["currency"]){"CNY"=>"¥","USD"=>"$",_=>""})
        }
    };
    let budget=num(&c["limit"]).filter(|n|*n>0.).or(total.filter(|n|*n>0.));
    Some((left,budget.map(|n|(100.*left/n).clamp(0.,100.)),unit))
}
fn low(c:&Value,left:f64,pct:Option<f64>)->bool{
    let threshold=num(&c["threshold"]).unwrap_or(0.);
    threshold>0. && (if c["percent"]==true{pct}else{Some(left)}).is_some_and(|v|v<threshold)
}
fn query(ctx:&Context,c:&Value,row:&mut Value)->Result<bool,&'static str>{
    let endpoint=string(&c["endpoint"]);
    let url=Url::parse(endpoint).map_err(|_|"接口地址无效")?;
    let e=Entry::new(&ctx.profile,"ai_quota",string(&c["id"]))?;
    let secret=e.read()?;
    let (was,key)=unlock(&secret.0,endpoint).ok_or("接口已变化，请重新绑定")?;
    let auth=Secret(format!("Bearer {key}"));
    let bytes=Secret(http::request(ctx,"GET",url.host_str().ok_or("域名无效")?,url.path(),&[("Authorization",&auth.0)],&[]).map_err(|_|"查询失败，请检查权限、网络或限流")?);
    let v:Value=serde_json::from_slice(&bytes.0).map_err(|_|"余额响应格式错误")?;
    let (left,pct,unit)=balance(c,&v).ok_or("接口未返回有效余额")?;
    row["summary"]=json!(format!("{unit}{left:.2}"));
    row["updated"]=json!(now());
    row["used"]=json!(pct.map(|p|100.-p));
    row["error"]=if pct.is_none()&&c["percent"]==true&&c["threshold"]!=0{json!("请填写总额度以启用百分比提醒")}else{Value::Null};
    let is_low=low(c,left,pct);
    if was!=is_low&&!ctx.stop.stopped(){seal(&e,endpoint,key,is_low)?}
    Ok(!was&&is_low)
}

use usage::local;
pub(crate) use usage::claude_statusline;
fn detected()->Vec<&'static str>{
    let Some(root)=std::env::var_os("LOCALAPPDATA")else{return vec![]};
    let root=Path::new(&root);
    [("Antigravity","Programs/antigravity/Antigravity.exe"),
        ("CodeBuddy 扩展","CodeBuddyExtension"),("Cursor","Programs/cursor/Cursor.exe"),
        ("Kiro","Programs/Kiro/Kiro.exe"),
        ("Devin","Programs/Devin/Devin.exe")].into_iter().filter_map(|(name,path)|root.join(path).exists().then_some(name)).chain(workbuddy::installed().then_some("WorkBuddy")).collect()
}
fn exports(p:&Value)->Vec<Value>{
    if p["localProbe"]==true{
        if let Some(root)=std::env::var_os("USERPROFILE"){return local(Path::new(&root))}
    }
    vec![]
}
fn local_cards(p:&Value)->Vec<Value>{
    let mut rows=exports(p);
    if p["codexAccount"]==true{
        rows.retain(|r|r["agent"]!="Codex");
    }else if p["localProbe"]==true && codex::installed().is_some() && !rows.iter().any(|r|r["agent"]=="Codex"){
        rows.push(json!({"name":"Codex","summary":"已安装 · 在设置中开启联网查询"}));
    }
    rows
}
// A settings-only check is explicit and short-lived even when neither a
// desktop widget nor island alerts are active.
pub(super) fn preview(req:super::Request,stop:super::Stop,prefs:Value,profile:&Path){
    let result=if req.action=="pagePick"{
        page::bind(profile,&stop,&req.data).unwrap_or_else(|e|json!({"ok":false,"error":e}))
    }else if req.action=="clientStatus"{
        let signed=if req.data["client"]=="claude"{claude::signed_in(&||stop.stopped())}
            else if req.data["client"]=="agy"{agy::signed_in(profile,&||stop.stopped())}else{Err("未知客户端")};
        match signed{Ok(on)=>json!({"ok":true,"loggedIn":on}),Err(e)=>json!({"ok":false,"error":e})}
    }else if req.action=="agyPlan"{
        google::plan(profile,&||stop.stopped()).unwrap_or_else(|e|json!({"ok":false,"error":e}))
    }else if matches!(req.action.as_str(),"agyPrepare"|"agyLogin"){
        let result=if req.action=="agyPrepare"{google::prepare(profile,&||stop.stopped(),&req.data["plan"])}
            else{agy::login(profile,&||stop.stopped())};
        match result{
            Ok(())=>json!({"ok":true}),
            Err(msg)=>json!({"ok":false,"error":msg}),
        }
    }else if matches!(req.action.as_str(),"codexRead"|"agyRead"|"claudeRead"|"workbuddyRead"){
        let query=match req.action.as_str(){
            "workbuddyRead"=>workbuddy::query(),
            "codexRead"=>codex::query(&||stop.stopped()),"claudeRead"=>claude::query(&||stop.stopped()),
            _=>agy::query(profile,&||stop.stopped()),
        };
        match query{
            Ok(cards)=>json!({"ok":true,"cards":cards}),
            Err(msg)=>json!({"ok":false,"error":msg}),
        }
    }else{
        json!({"ok":true,"cards":exports(&prefs),"installed":codex::installed().is_some(),
            "tools":detected(),"claude":claude::installed().is_some(),"agy":agy::installed(profile).is_some(),"exe":std::env::current_exe().ok()})
    };
    if !stop.stopped(){req.finish(result)}
}
// One item per subscription and model group. Never pair two different
// sources or infer a window from a balance, token count or daily limit.
fn capsules(cards:&[Value],rows:&[Value],local:&[Value])->Vec<Value>{
    let mut out:Vec<_>=cards.iter().zip(rows)
        .filter(|(c,r)|c["pinned"]==true&&r["summary"].is_string()&&r["error"].is_null())
        .take(2).map(|(_,r)|Value::String(format!("{} {}",string(&r["name"]),string(&r["summary"])))).collect();
    for (agent,icon) in [("Codex","codex"),("Claude Code","claude"),("Antigravity","antigravity")] {
        let mut groups:Vec<(&str,&str,Value)>=Vec::new();
        for r in local.iter().filter(|r|r["agent"]==agent&&r["error"].is_null()) {
            let Some(used)=r["used"].as_f64().filter(|v|(0.0..=100.0).contains(v)) else{continue};
            let label=string(&r["label"]);
            let (model,period)=label.rsplit_once(" · ").unwrap_or(("",label));
            let key=match period{"5 小时"=>"five","每周"=>"week",_=>continue};
            let source=string(&r["source"]);
            let pos=groups.iter().position(|(m,_,_)|*m==model).unwrap_or_else(||{
                let name=match (icon,model){
                    (_,"")=>agent.to_owned(),
                    ("antigravity",group)=>{
                        let short=if group.eq_ignore_ascii_case("Gemini Models"){"Gemini"}
                            else if group.eq_ignore_ascii_case("Claude and GPT models"){"Claude / GPT"}
                            else{group};
                        format!("反重力 · {short}")
                    }
                    _=>format!("{agent} · {model}"),
                };
                let mut item=json!({"name":name,"icon":icon});
                if icon=="antigravity"{item["group"]=json!(model);}
                groups.push((model,source,item));
                groups.len()-1
            });
            let (_,origin,item)=&mut groups[pos];
            if *origin==source && item[key].is_null(){
                item[key]=json!(((100.-used)*10.).round()/10.);
            }
        }
        out.extend(groups.into_iter().map(|(_,_,v)|v));
    }
    out
}

#[test]
fn island_pairs_only_matching_quota_windows(){
    let row=|agent:&str,label:&str,used:f64|usage::row(agent,label,used,0,Value::Null,"客户端");
    let items=capsules(&[],&[],&[
        row("Codex","每周",100.),row("Codex","5 小时",12.5),
        row("Claude Code","每周",0.),row("Claude Code","Sonnet 每周",90.),
        row("Antigravity","A · 5 小时",20.),row("Antigravity","B · 每周",40.),
        row("Antigravity","A · 每周",50.),row("Antigravity","B · 每天",90.),
    ]);
    assert_eq!(items.len(),4);
    assert_eq!(items[0],json!({"name":"Codex","icon":"codex","five":87.5,"week":0.0}));
    assert_eq!(items[1]["week"],100.0);
    assert!(items[1]["five"].is_null());
    assert_eq!(items[2]["five"],80.0);
    assert_eq!(items[2]["week"],50.0);
    assert_eq!(items[3]["week"],60.0);
    assert!(items[3]["five"].is_null());
}

#[test]
fn island_keeps_pins_and_skips_invalid_or_mixed_data(){
    let items=capsules(&[json!({"pinned":true})],&[json!({"name":"API","summary":"42"})],&[
        json!({"agent":"Codex","label":"5 小时","used":23,"source":"客户端"}),
        json!({"agent":"Codex","label":"每周","used":45,"source":"本机摘要"}),
        json!({"agent":"Claude Code","label":"5 小时","used":110}),
        json!({"agent":"Claude Code","label":"每周","used":12,"error":"failed"}),
    ]);
    assert_eq!(items.len(),2);
    assert_eq!(items[0],"API 42");
    assert_eq!(items[1]["five"],77.0);
    assert!(items[1]["week"].is_null());
}
fn island_capsules(prefs:&Value,rows:&[Value],local:&[Value])->Vec<Value>{
    let mut items=capsules(list(&prefs["cards"]),rows,local);
    let start=items.iter().position(Value::is_object).unwrap_or(items.len());
    let readings=items.split_off(start);
    let mut agents=Vec::new();
    for (key,icon,name) in [("codexAccount","codex","Codex"),("claudeAccount","claude","Claude Code"),("agyAccount","antigravity","Antigravity")]{
        if prefs[key]!=true{continue}
        let n=agents.len();
        agents.extend(readings.iter().filter(|v|v["icon"]==icon).cloned());
        if n==agents.len(){agents.push(json!({"name":name,"icon":icon}));}
    }
    let preferred=string(&prefs["agyIslandGroup"]);
    if !preferred.is_empty()&&agents.iter().any(|a|a["group"]==preferred){
        for row in agents.iter_mut().filter(|a|a["icon"]=="antigravity"){
            row["collapsed"]=json!(row["group"]==preferred);
        }
    }
    // Keep source-specific windows and balances in their original units.
    for r in local{
        let agent=string(&r["agent"]);
        let key=match agent{"Codex"=>"codexAccount","Claude Code"=>"claudeAccount","Antigravity"=>"agyAccount",_=>continue};
        let label=string(&r["label"]);
        if prefs[key]!=true||r["source"]=="官网"||!r["used"].is_number()||matches!(label.rsplit(" · ").next(),Some("5 小时"|"每周")){continue}
        agents.push(json!({"name":format!("{agent} · {label}"),"icon":"summary","value":r["summary"]}));
    }
    if prefs["workbuddyAccount"]==true{
        let value=local.iter().find(|r|r["source"]=="本机设置"&&r["agent"]=="WorkBuddy").and_then(|r|r["summary"].as_str()).unwrap_or("—");
        agents.push(json!({"name":"WorkBuddy","icon":"workbuddy","value":value}));
    }
    for page in list(&prefs["pages"]){
        let row=local.iter().find(|r|r["source"]=="官网"&&r["agent"]==page["site"]&&r["label"]==page["label"]);
        let value=row.and_then(|r|r["summary"].as_str()).unwrap_or("—");
        agents.push(json!({"name":format!("{} · {}",string(&page["site"]),string(&page["label"])),"icon":"summary","value":value}));
    }
    for (c,r) in list(&prefs["cards"]).iter().zip(rows){
        if r["bound"]!=true{continue}
        let mut value=if !r["error"].is_null(){"暂不可用"}else{r["summary"].as_str().unwrap_or("—")}.to_owned();
        if r["error"].is_null(){
            if let Some(used)=r["used"].as_f64(){value.push_str(&format!(" · {:.1}%",100.-used));}
        }
        agents.push(json!({"name":format!("{} · API",string(&c["provider"])),"icon":"api","value":value}));
    }
    if !agents.is_empty(){items.push(json!({"agents":agents}));}
    items
}

#[test]
fn island_follows_monitor_switches_even_with_cached_local_readings(){
    let local=[json!({"agent":"Codex","label":"5 小时","used":5}),json!({"agent":"Claude Code","label":"每周","used":12})];
    let mut prefs=json!({"localProbe":true});
    assert!(island_capsules(&prefs,&[],&local).is_empty());
    prefs["codexAccount"]=json!(true);
    assert_eq!(island_capsules(&prefs,&[],&local)[0]["agents"],json!([{"name":"Codex","icon":"codex","five":95.0}]));
    prefs["agyAccount"]=json!(true);
    let pair=island_capsules(&prefs,&[],&local);
    assert_eq!(list(&pair[0]["agents"]).len(),2);
    assert_eq!(pair[0]["agents"][1]["icon"],"antigravity");
    prefs["claudeAccount"]=json!(true);
    assert_eq!(list(&island_capsules(&prefs,&[],&local)[0]["agents"]).len(),3);
}

#[test]
fn island_lists_all_bound_sources_and_preserves_units(){
    let prefs=json!({"pages":[{"site":"Kiro","label":"可用积分"},{"site":"Cursor","label":"每月"}],
        "cards":[{"provider":"DeepSeek"},{"provider":"OpenRouter"},{"provider":"Devin"}]});
    let local=[json!({"source":"官网","agent":"Kiro","label":"可用积分","summary":"30 积分"})];
    let rows=[json!({"bound":true,"summary":"¥8.00","used":20}),json!({"bound":false}),json!({"bound":true,"error":"failed"})];
    let result=island_capsules(&prefs,&rows,&local);
    let agents=list(&result[0]["agents"]);
    assert_eq!(agents.len(),4);
    assert_eq!(agents[0]["value"],"30 积分");
    assert_eq!(agents[1]["value"],"—");
    assert_eq!(agents[2]["value"],"¥8.00 · 80.0%");
    assert_eq!(agents[3]["value"],"暂不可用");
}

#[test]
fn claude_disabled_keeps_only_google_model_groups(){
    let row=|agent:&str,label:&str|usage::row(agent,label,12.,0,Value::Null,"官方 CLI");
    let rows=[row("Claude Code","每周"),row("Antigravity","Gemini Models · 每周"),
        row("Antigravity","Claude and GPT models · 5 小时"),row("Antigravity","Claude and GPT models · 每周")];
    let prefs=json!({"claudeAccount":false,"agyAccount":true});
    let result=island_capsules(&prefs,&[],&rows);
    let agents=list(&result[0]["agents"]);
    assert_eq!(agents.len(),2);
    assert!(agents.iter().all(|a|a["icon"]=="antigravity"));
    assert_eq!(agents[0]["name"],"反重力 · Gemini");
    assert_eq!(agents[1]["name"],"反重力 · Claude / GPT");
    assert_eq!(agents[1]["five"],88.);
    assert_eq!(agents[1]["week"],88.);
}

#[test]
fn agy_compact_selection_does_not_reorder_details_or_mix_periods(){
    let row=|label:&str,n:f64|usage::row("Antigravity",label,n,0,Value::Null,"官方 CLI");
    let rows=[row("Gemini Models · 5 小时",15.),row("Gemini Models · 每周",50.),row("Claude and GPT models · 每周",0.)];
    let mut p=json!({"enabled":true,"agyAccount":true});
    let get=|p:&Value|island_capsules(&normalize(p),&[],&rows)[0]["agents"].clone();
    assert_eq!(get(&p)[0]["five"],85.);
    p["agyIslandGroup"]=json!("Claude and GPT models");
    let agents=get(&p);
    assert_eq!(agents[0]["name"],"反重力 · Gemini");
    assert_eq!(agents[0]["collapsed"],false);
    assert_eq!(agents[1]["collapsed"],true);
    assert!(agents[1]["five"].is_null());
    assert_eq!(agents[1]["week"],100.);
    p["agyIslandGroup"]=json!("Unavailable");
    assert!(get(&p)[0]["collapsed"].is_null());
    p["agyIslandGroup"]=json!("");
    assert!(normalize(&p).get("agyIslandGroup").is_none());
}

fn publish(ctx:&Context,rows:&[Value],local:&[Value],notice:Vec<String>,complete:Option<bool>){
    let capsules=island_capsules(&ctx.prefs,rows,local);
    let mut data=json!({"cards":rows.iter().chain(local).collect::<Vec<_>>(),"capsules":capsules});
    if !notice.is_empty(){data["alert"]=json!({"title":"AI 余额偏低","detail":notice.join(" · ")})}
    if let Some(value)=complete {data["_complete"]=json!(value);}
    ctx.publish(data)
}
pub fn run(mut ctx:Context){
    let cards=list(&ctx.prefs["cards"]);
    let mut rows=cards.iter().map(|c|{
        let bound=Entry::new(&ctx.profile,"ai_quota",string(&c["id"])).and_then(|e|e.read())
            .is_ok_and(|secret|unlock(&secret.0,string(&c["endpoint"])).is_some());
        json!({"id":c["id"],"name":c["provider"],"bound":bound})
    }).collect::<Vec<_>>();
    let mut meta=local_cards(&ctx.prefs);
    let online=ctx.prefs["codexAccount"]==true;
    let buddy=ctx.prefs["workbuddyAccount"]==true;
    let google=ctx.prefs["agyAccount"]==true;
    let anthropic=ctx.prefs["claudeAccount"]==true;
    let pages=!list(&ctx.prefs["pages"]).is_empty();
    if online{meta.push(json!({"name":"Codex","summary":"正在查询…"}));}
    if anthropic{meta.push(json!({"name":"Claude Code","summary":"正在查询…"}));}
    if google{meta.push(json!({"name":"Antigravity","summary":"正在查询…"}));}
    if pages{for p in list(&ctx.prefs["pages"]){meta.push(json!({"name":p["site"],"label":p["label"],"summary":"正在查询…"}));}}
    let resumed=ctx.resume.take().and_then(|(at,data)|{
        let items=list(&data["cards"]);
        if items.len()<rows.len() || !rows.iter().zip(items).all(|(a,b)|a["id"]==b["id"]&&a["bound"]==b["bound"]){return None}
        meta=items[rows.len()..].to_vec();
        let len=rows.len();
        rows.clone_from_slice(&items[..len]);
        Some(at)
    });
    publish(&ctx,&rows,&meta,vec![],None);
    let minutes=ctx.prefs["refreshMinutes"].as_u64().unwrap_or_default();
    let interval=Duration::from_secs(minutes.clamp(15,60)*60);
    let mut deadline=resumed.map(|t|t+interval).unwrap_or_else(Instant::now);
    let mut first=resumed.is_none() && (online||google||anthropic||buddy||pages);
    let mut last_probe=resumed;
    let mut last=vec![None::<Instant>;cards.len()];
    while !ctx.stop.stopped(){
        let first_read=std::mem::take(&mut first);
        let req=if first_read{None}else if minutes==0{
            let Ok(r)=ctx.rx.recv() else{break};
            Some(r)
        }else{
            match ctx.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())){
                Ok(r)=>Some(r),Err(RecvTimeoutError::Timeout)=>None,Err(_)=>break
            }
        };
        if ctx.stop.stopped(){break}
        let mut filter=None;
        if let Some(r)=&req{
            match r.action.as_str(){
                "refresh"=>{},
                "test" if r.role=="cc"=>filter=Some(string(&r.data["id"])),
                "bind"|"forget" if r.role=="cc"=>{
                    let res=(||{
                        let id=string(&r.data["id"]);
                        let idx=cards.iter().position(|c|c["id"]==id&&c["endpoint"]==r.data["endpoint"]).ok_or("请先保存接口设置")?;
                        let e=Entry::new(&ctx.profile,"ai_quota",id)?;
                        if r.action=="bind"{seal(&e,string(&cards[idx]["endpoint"]),string(&r.data["key"]),false)?}
                        else{e.delete()?}
                        rows[idx]=json!({"id":id,"name":cards[idx]["provider"],"bound":r.action=="bind"});
                        Ok::<_,&'static str>(())
                    })();
                    publish(&ctx,&rows,&meta,vec![],Some(false));
                    ctx.reply(r,json!({"ok":res.is_ok(),"error":res.err()}));
                    continue
                }
                _=>{ctx.reply(r,json!({"ok":false,"error":"不支持此操作"}));continue}
            }
        }
        if filter.is_none(){
            if (pages||google||anthropic||buddy)&&last_probe.is_some_and(|t|t.elapsed()<Duration::from_secs(15)){
                if let Some(r)=&req{ctx.reply(r,json!({"ok":false,"error":"请间隔 15 秒再查询"}))}
                continue
            }
            last_probe=Some(Instant::now());
            meta=local_cards(&ctx.prefs);
            if online{
                match codex::query(&||ctx.stop.stopped()){
                    Ok(data)=>{meta.splice(..0,data);},
                    Err(msg)=>meta.push(json!({"name":"Codex","summary":"额度暂不可用","error":msg})),
                }
            }
            if anthropic{
                if online{publish(&ctx,&rows,&meta,vec![],Some(false));}
                match claude::query(&||ctx.stop.stopped()){
                    Ok(data)=>{
                        meta.retain(|r|r["agent"]!="Claude Code"||!r["used"].is_number());
                        meta.extend(data);
                    }
                    Err(msg)=>{
                        if !meta.iter().any(|r|r["agent"]=="Claude Code"&&r["used"].is_number()){
                            meta.push(json!({"name":"Claude Code","source":"客户端","summary":"额度暂不可用","error":msg}));
                        }
                    }
                }
            }
            if google{
                if anthropic||online{publish(&ctx,&rows,&meta,vec![],Some(false));}
                match agy::query(&ctx.profile,&||ctx.stop.stopped()){
                    Ok(data)=>meta.extend(data),
                    Err(msg)=>meta.push(json!({"name":"Antigravity","summary":"额度暂不可用","error":msg})),
                }
            }
            if buddy&&!ctx.stop.stopped(){
                match workbuddy::query(){
                    Ok(data)=>meta.extend(data),
                    Err(msg)=>meta.push(json!({"agent":"WorkBuddy","source":"本机设置","name":"WorkBuddy","summary":"暂不可用","error":msg})),
                }
            }
            if pages{
                let mut pending=meta.clone();
                for p in list(&ctx.prefs["pages"]){pending.push(json!({"name":p["site"],"label":p["label"],"summary":"正在查询…"}));}
                publish(&ctx,&rows,&pending,vec![],Some(false));
                let extra=page::refresh(&ctx.profile,&ctx.stop,&ctx.prefs,|values|{
                    if values.iter().any(|v|v["summary"]=="正在查询…") {
                        let mut partial=meta.clone();
                        partial.extend_from_slice(values);
                        publish(&ctx,&rows,&partial,vec![],Some(false));
                    }
                });
                meta.extend(extra);
            }
            deadline=Instant::now()+interval;
        }
        let mut notices=vec![];
        let mut error=filter.map(|_|"请先保存卡片并绑定密钥");
        for (idx,(c,row)) in cards.iter().zip(&mut rows).enumerate(){
            if first_read&&minutes==0{break}
            if ctx.stop.stopped(){return}
            if row["bound"]!=true || filter.is_some_and(|id|c["id"]!=id){continue}
            if last[idx].is_some_and(|t|t.elapsed()<Duration::from_secs(15)){
                error=Some("请间隔至少 15 秒再查询");continue
            }
            last[idx]=Some(Instant::now());
            match query(&ctx,c,row){
                Ok(low)=>{
                    if filter.is_some(){error=None}
                    if low{notices.push(format!("{} {}",string(&c["provider"]),string(&row["summary"])))}
                },
                Err(e)=>{row["error"]=json!(e);if filter.is_some(){error=Some(e)}}
            }
        }
        publish(&ctx,&rows,&meta,notices,filter.is_none().then_some(true));
        if let Some(r)=&req{ctx.reply(r,json!({"ok":error.is_none(),"error":error}))}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn quota_sanitizes_and_reauthorizes(){
        let p=json!({"refreshMinutes":3,"key":"not-saved","cards":[{"id":"1","provider":"DeepSeek","endpoint":"https://invalid.example","key":"not-saved"},{"id":"2","provider":"兼容接口","endpoint":"https://invalid.example/?token=not-saved"}]});
        let n=normalize(&p);
        assert_eq!(n["refreshMinutes"],15);
        assert!(!n.to_string().contains("not-saved"));
        assert_eq!(list(&n["cards"]).len(),1);
        assert_eq!(normalize(&n),n);
        assert!(sensitive(&json!({}),&n));
        assert!(!sensitive(&n,&n));
        let offline=normalize(&json!({"enabled":true,"localProbe":true}));
        assert_eq!(offline["codexAccount"],false);
        assert!(sensitive(&offline,&json!({"enabled":true,"localProbe":true,"codexAccount":true})));
        let agy=normalize(&json!({"enabled":true,"localProbe":true,"agyAccount":true}));
        assert!(sensitive(&offline,&agy));
        let retired=normalize(&json!({"enabled":true,"antigravityDesktop":true}));
        assert_eq!(retired["agyAccount"],false);
        assert!(retired.get("antigravityDesktop").is_none());
        assert_eq!(normalize(&agy),agy);
        let claude=normalize(&json!({"enabled":true,"localProbe":true,"claudeAccount":true}));
        assert!(sensitive(&offline,&claude));
        assert_eq!(offline["claudeAccount"],false);
        let mut page=offline.clone();
        page["pages"]=json!([{"site":"Claude","mode":"used","label":"5 小时","trail":[0],"sig":123,"url":"https://claude.ai/settings/usage"}]);
        assert_eq!(normalize(&page),page);assert!(sensitive(&offline,&page));
        page["agyAccount"]=json!(true);
        let mut state=json!({"extensions":{"ai_quota":page},"island":{}});
        crate::widgets::reset_consent(&mut state);
        assert_eq!(state["extensions"]["ai_quota"]["pages"],json!([]));
        assert_eq!(state["extensions"]["ai_quota"]["agyAccount"],false);
        assert!(unlock(b"https://a.org/\n1\nfake","https://b.org/").is_none());
    }
    #[test]
    fn quota_no_invented_balance_or_percentage(){
        let c=json!({"provider":"OpenRouter","threshold":25,"percent":true});
        let (left,pct,_)=balance(&c,&json!({"data":{"total_credits":50,"total_usage":40}})).expect("credits");
        assert!(low(&c,left,pct));
        assert!(!low(&c,left,None));
        assert!(!low(&c,left,Some(25.)));
        assert!(balance(&c,&json!({"error":"denied"})).is_none());
        let d=json!({"provider":"DeepSeek"});
        assert_eq!(balance(&d,&json!({"balance_infos":[{"currency":"CNY","total_balance":"9.57"}]})),Some((9.57,None,"¥")));
    }
    #[test]
    fn encrypted_binding_tracks_endpoint_and_alert_across_restarts(){
        let base=std::env::temp_dir().join(format!("xingxu-ai-{}-{}",std::process::id(),now()));
        std::fs::create_dir(&base).expect("fixture dir");
        let e=Entry::new(&base,"ai_quota","fixture").expect("entry");
        let endpoint="https://example.org/balance";
        seal(&e,endpoint,"demo-test-value",true).expect("seal");
        let secret=e.read().expect("read");
        assert_eq!(unlock(&secret.0,endpoint),Some((true,"demo-test-value")));
        assert!(unlock(&secret.0,"https://example.org/other").is_none());
        let p=json!({"cards":[{"id":"fixture","provider":"兼容接口","endpoint":endpoint}]});
        let mut changed=p.clone();
        changed["cards"][0]["endpoint"]=json!("https://example.org/other");
        assert!(sensitive(&p,&changed));
        cleanup(&base,&p,&changed);
        assert!(e.read().is_err());
        std::fs::remove_dir(base).expect("empty fixture");
    }
    #[test]
    fn only_public_numeric_status(){
        let root=std::env::temp_dir().join(format!("xingxu-status-{}-{}",std::process::id(),now()));
        let dir=root.join(".codex");
        std::fs::create_dir_all(&dir).expect("test fixture");
        std::fs::write(dir.join("usage.json"),br#"{"used_percent":12,"ignored":"hidden"}"#).expect("test data");
        let rows=local(&root);
        std::fs::remove_file(dir.join("usage.json")).expect("fixture");
        std::fs::remove_dir(dir).expect("fixture");
        std::fs::remove_dir(root).expect("fixture");
        assert_eq!(rows[0]["used"],12.);
        assert!(!rows[0].to_string().contains("hidden"));
    }
}
