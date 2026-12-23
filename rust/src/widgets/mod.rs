mod privacy;
pub(crate) mod translate;
mod ai_quota;
pub(crate) use ai_quota::claude_statusline;
mod bilibili;
mod http;
use std::{path::PathBuf,sync::mpsc::{sync_channel,Receiver,SyncSender}};
pub fn normalized(k:&str,p:&Value)->Value{
 match k{"translate"=>translate::normalize(p),"ai_quota"=>ai_quota::normalize(p),"bilibili"=>bilibili::normalize(p),_=>Value::Null}
}
pub fn wipe_data(v:&mut Value){
 use crate::vault::Wipe;
 match v{Value::String(s)=>s.erase(),Value::Array(a)=>a.iter_mut().for_each(wipe_data),Value::Object(o)=>o.values_mut().for_each(wipe_data),_=>{}}
}
pub struct Request{
 pub role:String,pub action:String,pub data:Value,owner:u64,id:u64,bus:Bus,done:std::sync::atomic::AtomicBool
}
impl Request{
 fn finish(&self,v:Value){
 if self.id!=0&&!self.done.swap(true,std::sync::atomic::Ordering::AcqRel){self.bus.send(Event::Reply(self.role.clone(),self.owner,self.id,v));}
 }
}
impl Drop for Request{fn drop(&mut self){wipe_data(&mut self.data);self.finish(json!({"ok":false,"error":"请求已取消或组件忙"}));}}
mod notify;
use crate::{config::{self,list,string},host::{App,Bus,Event,widget_on},native};
use serde_json::{json,Value};
use std::{collections::HashMap,sync::Arc};
use windows_sys::Win32::{Foundation::{CloseHandle,HANDLE,WAIT_OBJECT_0},System::Threading::{CreateEventW,SetEvent,WaitForSingleObject}};

const KINDS:[(&str,&str);5]=[("privacy","privacyAlerts"),("notify","notifyAlerts"),("translate","translateAlerts"),("bilibili","bilibiliAlerts"),("ai_quota","aiQuotaAlerts")];
pub fn known(k:&str)->bool{KINDS.iter().any(|p|p.0==k)}
pub fn alert_key(k:&str)->bool{KINDS.iter().any(|p|p.1==k)}
pub fn alerts(s:&Value,k:&str)->bool{
    KINDS.iter().any(|&(name,key)|name==k&&s["island"][key]==true&&enabled(s,k))
}
fn enabled(s:&Value,k:&str)->bool{
    let p=&s["extensions"][k];
    p["enabled"]==true&&p["consented"]==true
}
pub fn reset_consent(s:&mut Value){
    for (k,a) in KINDS{
        s["island"][a]=json!(false);
        let p=&mut s["extensions"][k];
        p["enabled"]=json!(false);
        if k=="ai_quota"{if let Some(obj)=p.as_object_mut(){obj.remove("workbuddyAccount");}p["pages"]=json!([]);p["agyAccount"]=json!(false);p["claudeAccount"]=json!(false);}
        if let Some(obj)=p.as_object_mut(){
            for key in ["consented","autoSign","localProbe","codexAccount","selection","clipboardFallback"]{
                if obj.contains_key(key){obj.insert(key.into(),json!(false));}
            }
        }
    }
}
struct Signal(usize);
impl Drop for Signal{fn drop(&mut self){unsafe{CloseHandle(self.0 as HANDLE);}}}
#[derive(Clone)]
pub struct Stop(Arc<Signal>);
impl Stop{
    fn new()->Option<Self>{
        let h=unsafe{CreateEventW(std::ptr::null(),1,0,std::ptr::null())};
        (!h.is_null()).then(||Self(Arc::new(Signal(h as usize))))
    }
    pub fn raw(&self)->HANDLE{self.0.0 as HANDLE}
    pub fn stopped(&self)->bool{unsafe{WaitForSingleObject(self.raw(),0)==WAIT_OBJECT_0}}
    fn cancel(&self){unsafe{SetEvent(self.raw());}}
}
use std::time::{Instant,Duration};
pub struct Context{
 resume: Option<(Instant, Value)>,
    pub profile:PathBuf,pub rx:Receiver<Request>,
    pub prefs:Value,pub stop:Stop,bus:Bus,kind:&'static str,generation:u64,
}
impl Context{
 pub fn reply(&self,req:&Request,value:Value){if !self.stop.stopped(){req.finish(value)}}
    pub fn publish(&self,value:Value){
        if !self.stop.stopped(){
            self.bus.send(Event::Service("extensions".into(),json!([self.kind,self.generation,value])));
        }
    }
}
struct Job{tx:SyncSender<Request>,stop:Stop,generation:u64,prefs:Value,data:Value}
impl Drop for Job{fn drop(&mut self){self.stop.cancel()}}
#[derive(Default)]
pub struct Runtime{
    jobs:HashMap<&'static str,Job>,generation:u64,cleared:u64,
    quota_preview:Option<(u64,Stop)>,
 quota_saved:Option<Box<(Value,Instant,Value)>>,
 quota_finished:Option<Instant>,
 quota_request:Option<Instant>,
}
impl Runtime{
    fn cancel_preview(&mut self){if let Some((_,stop))=self.quota_preview.take(){stop.cancel();}}
 pub(crate) fn close_preview(&mut self,owner:u64){
    if self.quota_preview.as_ref().is_some_and(|(id,_)|*id==owner){self.cancel_preview();}
 }
    pub fn suspend(&mut self){translate::clear();self.jobs.clear();self.quota_saved=None;self.quota_finished=None;self.cancel_preview();}
    pub fn snapshot(&self,role:&str,s:&Value)->Value{
        let mut out=json!({});
        for (&k,j) in &self.jobs{
            if role=="cc" || (matches!(role,"desk"|"deskTop") && list(&s["widgets"]).iter().any(|w|w["type"]==k&&widget_on(s,w,role=="deskTop"))){
                out[k]=j.data.clone();
            }
        }
        out
    }
    pub fn capsules(&self,s:&Value)->&Value{
    if alerts(s,"ai_quota"){if let Some(j)=self.jobs.get("ai_quota"){return &j.data["capsules"]}}
    &Value::Null
 }
 pub fn translation(&self,s:&Value)->Value{
    if alerts(s,"translate"){if let Some(j)=self.jobs.get("translate"){
      let d=&j.data;
      if d["selectionTriggered"]==true{return json!({"source":d["source"],"text":d["text"],"busy":d["busy"],"warning":d["warning"]})}
    }}
    Value::Null
 }
 pub fn dots(&self,s:&Value)->u8{
        let mut dots=0;
        if alerts(s,"privacy"){
            if let Some(j)=self.jobs.get("privacy"){
                for row in list(&j.data["sensors"]){
                    if row["active"]==true{dots|=match string(&row["kind"]){"webcam"=>1,"microphone"=>2,"location"=>4,_=>0};}
                }
            }
        }
        dots
    }
}
#[test]
fn closing_one_control_window_only_cancels_its_own_preview(){
    let mut runtime=Runtime::default();
    let stop=Stop::new().unwrap();
    runtime.quota_preview=Some((17,stop.clone()));
    runtime.close_preview(16);
    assert!(!stop.stopped());
    runtime.close_preview(17);
    assert!(stop.stopped() && runtime.quota_preview.is_none());
}

fn demand(s:&Value,k:&str,desk:bool,top:bool,island:bool)->bool{
    enabled(s,k)&&((island&&alerts(s,k))||list(&s["widgets"]).iter().any(|w|w["type"]==k&&
        ((desk&&widget_on(s,w,false))||(top&&widget_on(s,w,true)))))
}
fn needs_consent(old:&Value,new:&Value,k:&str)->bool{
    let p=&new["extensions"][k];let prev=&old["extensions"][k];
    p["enabled"]==true&&( !enabled(old,k) ||
        KINDS.iter().any(|&(name,a)|k==name&&new["island"][a]==true&&old["island"][a]!=true) ||
        (k=="privacy"&&(["webcam","microphone","location"].iter().any(|&a|p[a]==true&&prev[a]!=true)||(p["hideAppNames"]==false&&prev["hideAppNames"]!=false)))||
        (k=="notify"&&list(&p["apps"]).iter().any(|app|!list(&prev["apps"]).contains(app)))||
        match k{"translate"=>translate::sensitive(prev,p),"ai_quota"=>ai_quota::sensitive(prev,p),"bilibili"=>bilibili::sensitive(prev,p),_=>false})
}
impl App{
    fn deliver_extensions(&mut self){
        for role in ["cc","desk","deskTop"]{
            if self.panes.contains_key(role){
                let snapshot=self.services.extensions.snapshot(role,&self.state);
                self.send(role,"relay:extensions",snapshot);
            }
        }
        self.send("island","island:live",self.live());
    }
    pub fn sync_extensions(&mut self){
        if !self.panes.contains_key("cc")||!enabled(&self.state,"ai_quota")||self.pause_reasons!=0{
            self.services.extensions.cancel_preview();
        }
        let visible=|r:&str|self.panes.get(r).is_some_and(|p|p.is_shown());
        let (desk,top,island)=(visible("desk"),visible("deskTop"),visible("island")||self.island_detail.is_some()&&self.island_access==crate::native::IslandAccess::Normal);
        let mut changed=false;
        for (k,_) in KINDS{
            let rt=&mut self.services.extensions;
            let active=!self.smoke&&self.pause_reasons==0&&demand(&self.state,k,desk,top,island);
            let prefs=&self.state["extensions"][k];
        let quota=k=="ai_quota";
        let temporary=quota && !self.smoke && self.pause_reasons==0 && demand(&self.state,k,true,true,true);
        if quota && (!temporary || rt.quota_saved.as_ref().is_some_and(|v|v.0!=*prefs || v.1.elapsed()>=Duration::from_secs(900))) {
            rt.quota_saved=None;
        }
        if !active && !rt.jobs.contains_key(k){continue}
        if active&&rt.jobs.get(k).is_some_and(|j|j.prefs==*prefs){continue}
        if let Some(mut j)=rt.jobs.remove(k){
            if quota {
                rt.quota_request=None;
                if let Some(at)=rt.quota_finished.take().filter(|t|!active && temporary && j.prefs==*prefs && t.elapsed()<Duration::from_secs(900)){
                    rt.quota_saved=Some(Box::new((j.prefs.take(),at,j.data.take())));
                }
            }
        }
            if k=="notify" { notify::status(self.controller.0,&Value::Null); }
            changed=true;
            self.services.discard_extension(k);
            if !active{if k=="translate"{translate::clear();}continue}
            let run:fn(Context)=match k{
                "translate"=>translate::run,"ai_quota"=>ai_quota::run,"bilibili"=>bilibili::run,
                "privacy"=>privacy::run,
                "notify"=>notify::run,
                _=>continue,
            };
            let Some(stop)=Stop::new() else{continue};
            let rt=&mut self.services.extensions;
            rt.generation+=1;
            let generation=rt.generation;
            let (tx,rx)=sync_channel(8);
            let resume=if k=="ai_quota"{rt.quota_saved.take().map(|v|{
            let (_,at,data)=*v;
            rt.quota_finished=Some(at);
            (at,data)
        })}else{None};
        let mut ctx=Context{rx,resume,profile:self.profile.clone(),bus:self.bus.clone(),kind:k,generation,stop:stop.clone(),prefs:prefs.clone()};
            if k=="notify"{
                ctx.prefs["clearedAt"]=json!(rt.cleared);
                notify::request_access();
            }
            let data=if let Err(error)=if k=="translate"{translate::bind(prefs)}else{Ok(())}{
               json!({"error":error})
            }else if std::thread::Builder::new().name(format!("widget-{k}")).spawn(move||run(ctx)).is_ok(){
                json!({})
            }else{json!({"error":"无法启动组件"})};
            rt.jobs.insert(k,Job{tx,generation,stop,prefs:prefs.clone(),data});
        }
        if changed{self.deliver_extensions();}
    }
    pub fn extension_event(&mut self,mut event:Value){
        let Some(k)=event[0].as_str().map(str::to_owned) else{return};
        let rt=&mut self.services.extensions;
    let Some(j)=rt.jobs.get_mut(k.as_str()) else{return};
        if event[1]!=j.generation{return}
        let mut data=event[2].take();
    if k=="ai_quota" {
        match data.as_object_mut().and_then(|m|m.remove("_complete")) {
            Some(Value::Bool(true))=>rt.quota_finished=Some(Instant::now()),
            Some(Value::Bool(false))=>rt.quota_finished=None,
            _=>{}
        }
    }
        let alert=data.as_object_mut().and_then(|o|o.remove("alert"));
        if k=="notify" {
            notify::status(self.controller.0,&data);
            if j.data==data && alert.is_none(){return}
        }
        let show=k=="translate"&&data["selectionTriggered"]==true&&(data["busy"]==true||j.data["busy"]!=true)&&alerts(&self.state,&k);
        j.data=data;
        if show&&self.island_access==crate::native::IslandAccess::Normal&&self.panes.get("island").is_some_and(|p|p.is_shown())&&
           (self.state["island"]["fullscreen"]=="show"||!self.services.is_full(self.disp_rect("island"))){
           if self.panes.get("island").is_some_and(|p|p.island.is_some()){
             self.send("island","native:translation",Value::Null);
           }else{self.send("island","relay:nativeDetail",json!("translate"));}
        }
        if let Some(mut card)=alert.filter(Value::is_object){
            let p=&self.state["extensions"][&k];
            if alerts(&self.state,&k)&&p["dnd"]!=true&&!(p["muteFullscreen"]==true&&self.services.is_full(self.disp_rect("island"))){
                if k=="bilibili"{card["messageId"]=card["id"].take();}
                card["kind"]=json!(k);
                self.push_notice(card,4000);
            }
        }
        self.deliver_extensions();
    }
    pub fn queue_extension(&mut self,role:&str,owner:u64,id:u64,k:&str,action:&str,data:&Value)->bool{
     if !matches!(k,"translate"|"bilibili"|"ai_quota")||action=="configure"||!matches!(role,"cc"|"desk"|"deskTop"|"island"){return false}
     if k=="ai_quota" && matches!(action,"localStatus"|"workbuddyRead"|"codexRead"|"claudeRead"|"clientStatus"|"agyRead"|"agyPlan"|"agyPrepare"|"agyLogin"|"pagePick"){
        let p=&self.state["extensions"][k];
        if role!="cc" || !enabled(&self.state,k) || self.smoke || self.pause_reasons!=0 ||
           (action=="localStatus" && p["localProbe"]!=true) ||
           (action!="localStatus" && data["confirmed"]!=true){return false}
        let Some(stop)=Stop::new() else{return false};
        self.services.extensions.cancel_preview();
        self.services.extensions.quota_preview=Some((owner,stop.clone()));
        let req=Request{role:role.into(),owner,id,action:action.into(),data:data.clone(),bus:self.bus.clone(),done:false.into()};
        let prefs=p.clone();
        let profile=self.profile.clone();
        let _=std::thread::Builder::new().name("quota-preview".into()).spawn(move||ai_quota::preview(req,stop,prefs,&profile));
        return true
     }
     let rt=&mut self.services.extensions;
    let Some(j)=rt.jobs.get(k)else{return false};
    if k=="ai_quota" && action=="refresh" {
        if rt.quota_request.is_some_and(|at|at.elapsed()<Duration::from_secs(15)){
            self.reply(role,owner,id,json!({"ok":false,"error":"请间隔 15 秒再查询"}));
            return true
        }
        rt.quota_request=Some(Instant::now());
    }
     let req=Request{role:role.into(),owner,id,action:action.into(),data:data.clone(),bus:self.bus.clone(),done:false.into()};
     if j.tx.try_send(req).is_ok()&&k=="translate"{translate::wake();}
     true
    }
    pub fn extension_command(&mut self,role:&str,k:&str,action:&str,data:&Value)->Value{
        if k=="ai_quota"&&role=="cc"&&action=="endPreview"{
            self.services.extensions.cancel_preview();
            return json!({"ok":true})
        }
        let denied=||json!({"ok":false,"error":"请先在控制中心确认开启该功能"});
        let Some(&(_,a))=KINDS.iter().find(|p|p.0==k) else{return denied()};
        if role=="cc"&&action=="configure"{
            let mut next=self.state.clone();
            if !data["prefs"].is_object(){return denied()}
            next["extensions"][k]=data["prefs"].clone();
            let on=data["prefs"]["enabled"]==true;
            next["island"][a]=json!(on&&data["alerts"]==true);
            if needs_consent(&self.state,&next,k)&&data["confirmed"]!=true{return denied()}
            next["extensions"][k]["consented"]=json!(on);
            if data["widget"].is_object(){
                let w=&data["widget"];
                if !on||w["type"]!=k||data["confirmed"]!=true{return denied()}
                if let Some(ws)=next["widgets"].as_array_mut(){ws.push(w.clone());}
                next["on"]["widgets"]=json!(true);
            }
            let Ok(next)=config::migrate(next,self.width())else{return json!({"ok":false,"error":"组件配置无效"})};
            if k=="translate"{
                let visible=|r:&str|self.panes.get(r).is_some_and(|p| p.is_shown());
                if self.pause_reasons==0&&!self.smoke&&demand(&next,k,visible("desk"),visible("deskTop"),visible("island")){
                    if let Err(error)=translate::bind(&next["extensions"][k]){return json!({"ok":false,"error":error})}
                }
            }
            let prev=self.state["extensions"][k].clone();
            let old=std::mem::replace(&mut self.state,next);
            let ok=self.update(old,"");
            if ok&&k=="ai_quota"{ai_quota::cleanup(&self.profile,&prev,&self.state["extensions"][k]);}
            if !ok{self.sync_extensions();}
            return json!({"ok":ok})
        }
        if !matches!(role,"cc"|"desk"|"deskTop"|"island")||!enabled(&self.state,k){return denied()}
        let ok=match (k,action){
            ("notify","settings")=>native::open("ms-settings:privacy-notifications"),
            ("notify","open")=>self.services.extensions.jobs.get(k).is_some_and(|j|
                list(&j.data["items"]).iter().any(|r|r["aumid"]==*data))&&notify::open(string(data)),
            ("notify","clear")=>{
                let rt=&mut self.services.extensions;
                rt.cleared=config::now();
                if let Some(j)=rt.jobs.get_mut(k){j.prefs=Value::Null;}
                self.sync_extensions();true
            }
            _=>false
        };
        json!({"ok":ok})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn additional_notification_sources_require_confirmation(){
        let mut s=config::defaults(1920);
        s["extensions"]["notify"]=json!({"apps":["Outlook"],"enabled":true,"consented":true});
        let old=s.clone();
        s["extensions"]["notify"]["apps"]=json!(["Outlook","Telegram"]);
        assert!(needs_consent(&old,&s,"notify"));
        assert!(!needs_consent(&s,&old,"notify"));
    }
    #[test]
    fn demand_requires_local_consent_and_actual_visibility(){
        let mut s=config::defaults(1920);
        for (k,a) in KINDS{
            s["widgets"]=json!([{"type":k,"vis":true}]);s["on"]["widgets"]=json!(true);
            let old=s.clone();
            s["extensions"][k]["enabled"]=json!(true);
            assert!(needs_consent(&old,&s,k));
            assert!(!demand(&s,k,true,true,true));
            s["extensions"][k]["consented"]=json!(true);
            assert!(demand(&s,k,true,false,false));
            assert!(!demand(&s,k,false,true,true));
            s["widgets"][0]["vis"]=json!(false);
            assert!(!demand(&s,k,true,true,true));
            s["island"][a]=json!(true);
            assert!(demand(&s,k,false,false,true));
            reset_consent(&mut s);
            assert!(!demand(&s,k,true,true,true));
        }
    }
}
