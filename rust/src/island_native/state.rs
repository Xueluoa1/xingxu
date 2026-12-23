//! Window lifecycle, service snapshots, compact rotation and displayed content.
use super::{
    cards, spectrum, window, Clock, Compositor, Geometry, Hit, Island, Motion, Music,
    Renderer, Result, Spring,
};
use crate::config::{self, list, string, ValueExt};
use serde_json::Value;
use std::time::{Duration,Instant};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{SetPropW, ShowWindow, SW_HIDE},
};

// SMTC also reports browser videos as tracks. Their artist is frequently
// blank. Keep media in the main capsule even when the artist is available.
fn media_label(m:&Value)->String{
    let (title,artist)=(string(&m["title"]).trim(),string(&m["artist"]).trim());
    if title.is_empty(){"暂无播放".into()}
    else if artist.is_empty()||artist==title{title.into()}
    else{format!("{title}   ·   {artist}")}
}

fn notice_detail(card:&Value)->&str{
    if card["kind"]=="track"{return ""}
    ["artist","source","detail","value"].into_iter()
        .map(|k|string(&card[k]).trim())
        .chain(std::iter::once(string(&card["device"]["name"]).trim()))
        .find(|s|!s.is_empty()).unwrap_or("")
}

impl Island {
    pub fn new(input:HWND,r:RECT,dpi:f64,hz:u32,s:&Value)->Result<Self>{
        let scale=(dpi*s["scale"].num(100.)/100.) as f32;
        let motion=Motion::system(s["liquidFusion"].as_u64().unwrap_or(100));
        let notch=s["form"]=="notch";
        let geom=Geometry{cx:(r.right-r.left) as f32/2.,scale,top:if notch{0.}else{s["gap"].num(8.) as f32},
            notch,fusion:motion.fusion as f32,tint:[0.009,0.011,0.021,0.991]};
        let visual=window::render_window(r)?;
        let gpu=Renderer::new(windows::Win32::Foundation::HWND(visual.0),(r.right-r.left) as u32,(r.bottom-r.top) as u32,scale)?;
        let mask=window::Mask::new(input,r.right-r.left,r.bottom-r.top)?;
        let now=Instant::now();
        let mut island=Self{music:Music::default(),gpu:Some(gpu),visual,input,mask,rect:r,geom,motion,start:now,
            batteries:Default::default(),
            expand:Spring::new(0.,motion),notify:Spring::new(0.,motion),
            clock:Clock::new(hz,s["fpsCap"].as_u64()),source:Compositor::new(),opened:false,
            hot:Hit::None,held_closed:false,hovered:false,changed:now,manual:false,last_click:None,moving:false,dirty:true,shape_dirty:true,visible:false,
            settings:s.clone(),live:Value::Null,media:Value::Null,sys:Value::Null,fps:Value::Null,
            weather:Value::Null,city:String::new(),cache:std::path::PathBuf::new(),lyrics:vec![],previous_view:"week",progress:0.,hz,tab:0,rotation:0,rotated:now,lines:vec![],scroll:Default::default(),presented:0,#[cfg(test)] stages:[0;4],#[cfg(test)] detail:[0;4],probe:std::env::var_os("XINGXU_NATIVE_PROBE").is_some(),compact:1,mode:0,transitions:0};
        island.refresh();
        island.paint()?;
        Ok(island)
    }
    pub fn needs_resize(&self,r:RECT,dpi:f64,s:&Value)->bool{
        r.right-r.left!=self.rect.right-self.rect.left||r.bottom-r.top!=self.rect.bottom-self.rect.top
          ||self.geom.scale!=(dpi*s["scale"].num(100.)/100.) as f32||self.settings["form"]!=s["form"]
          ||self.settings["gap"]!=s["gap"]||self.settings["edge"]!=s["edge"]
    }
    pub fn place(&mut self,r:RECT){
        self.rect=r;
        self.visual.fit(r,"island-render");
    }
    pub fn show(&mut self,value:bool){
        if self.visible!=value{self.transitions+=1;}
        self.visible=value;
        self.sync_spectrum();
        if value {self.visual.show(false)}else{
            unsafe{ShowWindow(self.visual.0,SW_HIDE);}
            self.open(false);
            if let Some(gpu)=&mut self.gpu {gpu.discard_alternate();}
            self.hovered=false;
            self.held_closed=false;
            self.hot=Hit::None;
        }
    }

    pub fn cycle(&mut self){
        let choices=list(&self.settings["contents"]);
        let count=choices.len()+list(&self.live["quotas"]).len();
        if count<2{return}
        let current=match self.compact{2=>"music",3=>"weather",4=>"battery",5=>"fps",_=>"system"};
        if (self.manual||self.settings["autoCycle"]==true)&&self.rotation<count{
            self.rotation=(self.rotation+1)%count;
        }else{self.rotation=(choices.iter().position(|item|item==current).unwrap_or(0)+1)%count;}
        self.manual=true;
        self.rotated=Instant::now();
        self.refresh();
    }

    pub fn event(&mut self,ch:&str,v:Value){
        match ch {
            "state"=>{
                if self.settings["contents"]!=v["island"]["contents"]||self.settings["compact"]!=v["island"]["compact"]{self.manual=false;self.rotation=0;}
                self.dirty=true;
                self.settings=v["island"].clone();
                self.city=string(&v["settings"]["city"]).trim().to_owned();
                self.motion=Motion::system(self.settings["liquidFusion"].as_u64().unwrap_or(100));
                self.geom.fusion=self.motion.fusion as f32;
                self.shape_dirty=true;
                self.expand.retarget(self.start.elapsed(),if self.opened{1.}else{0.},self.motion);
            }
            "env"=>{
                self.hz=v["hz"].as_u64().unwrap_or(60) as u32;
                self.lyrics=cards::lyrics(string(&v["lyrics"]["lrc"]));
                self.media=v["media"].clone();self.weather=v["weathers"].clone();
            }
            "native:translation"=>{self.detail();return}
            "island:live"=>{
                if v["quotas"]!=self.live["quotas"]{
                    self.dirty=true;
                    self.scroll.set(0.);
                    if self.opened&&self.tab==7&&!list(&v["quotas"]).iter().any(|q|!list(&q["agents"]).is_empty()){self.open(false);}
                }
                if self.opened&&self.tab==6 {
                    if self.live["notice"]["id"]!=v["notice"]["id"] ||
                        (v["notice"].is_null()&&v["translation"].is_null()) {self.open(false);}
                    else if v["translation"]!=self.live["translation"]{self.scroll.set(0.);self.dirty=true;}
                }
                if v["privacyDots"]!=self.live["privacyDots"]{self.dirty=true;}
                let card=&v["notice"];
                let previous=&self.live["notice"];
                // On a side dock the same spring widens the main panel.
                // Re-evaluate replacements too (e.g. volume -> track).
                let expanded=|n:&Value|!n.is_null() && (self.side()||!notice_detail(n).is_empty());
                let (was,now)=(expanded(previous),expanded(card));
                if !card.is_null()&&previous.is_null(){self.open(false);}
                if was!=now{
                    self.notify.retarget(self.start.elapsed(),if now{1.}else{0.},self.motion);
                    self.moving=true;
                }
                self.live=v;
            }
            "sys"=>self.sys=v,
            "fps"=>{if v["game"].is_null()!=self.fps["game"].is_null(){self.manual=false;}self.fps=v},
            "media"=>{
                if v["playing"]!=self.media["playing"]{self.manual=false;}
                if v["thumbUrl"]!=self.media["thumbUrl"]&&(self.opened||self.compact==2){self.dirty=true;}
                self.media=v;
            }
            "lyrics"=>self.lyrics=cards::lyrics(string(&v["lrc"])),
            "weather:drop"=>{
                if let Some(map)=self.weather.as_object_mut(){
                    for city in list(&v).iter().filter_map(Value::as_str){map.remove(city);}
                }
                return
            }
            "weather"=>{if v["q"]==self.city&&!self.city.is_empty(){
                self.weather[self.city.as_str()]=v;
                if self.opened&&self.tab==3{self.dirty=true;}
            }},
            "relay:focusTodos"=>{self.tab=4;self.open(true);}
            _=>return,
        }
        self.clock.configure(self.hz,self.settings["fpsCap"].as_u64());
        self.refresh();
    }
    // Keep rotation, timers and lyric position advancing even when no system card is visible.
    pub(crate) fn second(&mut self, sample: bool) -> bool {
        if self.changed.elapsed()>=Duration::from_secs(2) && !self.moving {
            if let Some(gpu)=&mut self.gpu {gpu.discard_alternate();}
        }
        let system=|s:&Self|s.live["notice"].is_null() &&
            if s.opened{s.tab==1}else{s.compact==1};
        if (!sample || !system(self)) && (self.settings["autoCycle"]==true || (self.opened && matches!(self.tab,0|4))) {
            self.refresh();
        }
        system(self)
    }

    fn sync_spectrum(&mut self){
        let wanted=self.visible && self.media["playing"]==true && self.live["notice"].is_null()
            && if self.opened {self.tab==0&&!self.music.lyrics} else {self.compact==2};
        if wanted!=self.music.capture.is_some(){
            self.music.capture=if wanted{spectrum::Spectrum::start()}else{None};
            self.music.bars=0;
            self.dirty=true;
        }
    }

    pub(super) fn has_quota(&self)->bool{list(&self.live["quotas"]).iter().any(|q|!list(&q["agents"]).is_empty())}
    pub(super) fn refresh(&mut self){
        let s=&self.settings;
        let choices=list(&s["contents"]);
        let quotas=list(&self.live["quotas"]);
        let count=choices.len()+quotas.len();
        if self.rotation>=count {self.rotation=0;}
        let m=&self.media;
        let game=&self.fps["game"];
        let notice=&self.live["notice"];
        let cycle=s["autoCycle"]==true&&count>1;
        if cycle&&!(self.compact==9&&self.hovered)&&!self.opened&&notice.is_null()&&self.visible&&self.rotated.elapsed().as_secs()>=s["cycleSeconds"].as_u64().unwrap_or(8){
            self.rotation=(self.rotation+1)%count;self.rotated=Instant::now();
        }
        let mini=self.live["full"]==true&&s["fullscreen"]=="mini";
        let quota=if !mini&&(cycle||self.manual||choices.is_empty()){
            self.rotation.checked_sub(choices.len()).and_then(|i|quotas.get(i))
        }else{None};
        let mode=if mini{"fps"}
            else if cycle||self.manual{choices.get(self.rotation).and_then(Value::as_str).unwrap_or("system")}
            else if s["autoFps"]==true&&!game.is_null()&&choices.iter().any(|k|k=="fps"){"fps"}
            else if s["autoMusic"]==true&&m["playing"]==true&&choices.iter().any(|k|k=="music"){"music"}
            else if choices.contains(&s["compact"]){string(&s["compact"])}
            else if choices.iter().any(|k|k=="system"){"system"}
            else{choices.first().and_then(Value::as_str).unwrap_or("system")};
        let compact=if quota.is_some(){9}else{match mode{"music"=>2,"weather"=>3,"battery"=>4,"fps"=>5,_=>1}};
        if self.compact!=compact{self.compact=compact;self.dirty=true;}
        let new_mode=if self.opened{6}else if !notice.is_null(){7}else if m["playing"]==true{8}else{compact};
        if self.mode!=new_mode{self.transitions+=1;self.mode=new_mode;self.dirty=true;}
        if self.probe{unsafe{
            SetPropW(self.input,windows_sys::w!("XingXu.Mode"),new_mode as usize as _);
            SetPropW(self.input,windows_sys::w!("XingXu.Changes"),self.transitions as _);
        }}
        if compact==4 && !self.opened && notice.is_null() {
            let levels=cards::battery_strip(&self.live["peripherals"]);
            if self.batteries!=levels || !self.lines.is_empty() {
                self.batteries=levels;
                self.lines.clear();
                self.dirty=true;
            }
            self.sync_spectrum();
            return
        }
        let weather=&self.weather[self.city.as_str()];
        let rate=|key:&str| {
            let kb=self.sys[key].num(0.)/1024.;
            if kb>=1024.{format!("{:.1} MB/s",kb/1024.)}else{format!("{kb:.0} KB/s")}
        };
        let percent=|key:&str|self.sys[key].as_f64().map_or_else(||"—".into(),|v|format!("{:.0}%",v.clamp(0.,100.)));
        let fps=||if game.is_null(){format!("{} Hz   ·   当前显示器",self.hz)}else{format!("{:.0} FPS   {}",game["fps"].num(0.),string(&game["name"]))};
        let track=||media_label(m);
        let wx=||if weather["temp"].is_number(){format!("{}   {}°   {}",self.city,weather["temp"],string(&weather["text"]))}else{format!("{}  暂无天气数据",self.city)};
        let devices=&self.live["peripherals"]["devices"];
        let pos=m["pos"].num(0.)+if m["playing"]==true{config::now().saturating_sub(m["at"].as_u64().unwrap_or_else(config::now)) as f64/1000.}else{0.};
        let dur=m["dur"].num(0.);
        if self.opened&&self.tab==0&&!self.music.lyrics&&dur>0.{
            let next=(pos/dur).clamp(0.,1.) as f32;
            if (self.progress-next).abs()>0.001{self.progress=next;self.dirty=true;}
        }
        let mut lines=Vec::with_capacity(8);
        if self.opened&&self.tab==6 {
            if notice.is_null(){
                let t=&self.live["translation"];
                lines.push("划词翻译".into());
                lines.push(if t["busy"]==true{"正在翻译…"}else{t["text"].as_str().unwrap_or(string(&t["warning"]))}.into());
                lines.push(if t["text"].is_string(){"复制"}else{""}.into());
            }else{
                lines.extend([string(&notice["title"]).into(),string(&notice["detail"]).into(),"打开".into()]);
            }
        }else if !notice.is_null(){
            lines.push(if notice["kind"]=="track"{media_label(notice)}else{match string(&notice["kind"]){
                k if crate::widgets::known(k)=>string(&notice["title"]),
                "otp"=>"邮箱验证码 · 点击复制","timer"=>"专注完成",
                "low"=>"外设电量低","connected"=>"已连接","woke"=>"已唤醒",
                "clipboard"=>"剪贴板","osd"=>string(&notice["label"]),_=>"星叙提醒"
            }.into()});
            lines.push(notice_detail(notice).into());
            if notice["kind"]=="bilibili"{lines.push("已读".into());}else if notice["kind"]=="otp"{lines.push("复制".into());}
        }else if self.opened&&self.tab!=7{
            let title=match self.tab{0=>track(),1=>"系统监测".into(),2=>fps(),3=>wx(),5=>"外设电量".into(),_=>"专注计时".into()};
            let footer=if self.tab==5{"返回系统监测".into()}else{cards::battery_summary(devices)};
            lines.extend([title,footer]);
            match self.tab{
                0=>{
                    if self.music.lyrics{
                        let next=self.lyrics.partition_point(|(t,_)|*t<=pos);
                        for row in 0..5{
                            let line=(next+row).checked_sub(3).and_then(|i|self.lyrics.get(i));
                            lines.push(line.map(|(_,s)|s.clone()).unwrap_or_else(||if row==2 && next==0{"暂无同步歌词 · 点击返回".into()}else{String::new()}));
                        }
                    }else{
                    let lyric=self.lyrics.iter().rev().find(|(t,_)|*t<=pos).map(|(_,s)|s.clone());
                    lines.push(lyric.unwrap_or_else(||if dur>0.{string(&m["artist"]).into()}else{"打开音乐应用播放歌曲".into()}));
                    lines.push(if m["playing"]==true{"暂停"}else{"播放"}.into());
                    }
                }
                1=>lines.extend([percent("cpu"),percent("mem"),rate("down"),rate("up")]),
                2=>lines.extend([if game.is_null(){"—".into()}else{format!("{:.0}",game["fps"].num(0.))},self.hz.to_string()]),
                3=>cards::weather(weather,string(&s["weatherView"]),&mut lines),
                5=>cards::battery_cards(devices,&mut lines),
                _=>{
                    let timer=&s["timer"];
                    let sec=timer["end"].as_u64().map(|t|t.saturating_sub(config::now()).div_ceil(1000)).or(timer["left"].as_u64()).unwrap_or(1500);
                    lines.extend([format!("{:02}:{:02}",sec/60,sec%60),if timer.is_null(){"开始"}else if timer["left"].is_number(){"继续"}else{"暂停"}.into()]);
                }
            }
        }else if self.opened||quota.is_some(){
            let q=if self.opened{quotas.iter().find(|q|q["agents"].is_array())}else{quota}.unwrap_or(&Value::Null);
            if let Some(text)=q.as_str(){lines.push(text.to_owned());}
            for q in list(&q["agents"]){
                if !self.opened&&q["collapsed"]==false{continue}
                lines.extend([string(&q["name"]).to_owned(),string(&q["icon"]).to_owned()]);
                if let Some(summary)=q["value"].as_str(){lines.extend([summary.into(),String::new()]);continue}
                for key in ["five","week"] {
                    lines.push(q[key].as_f64().map(|v|v.to_string()).unwrap_or_default());
                }
            }
        }else{
            match mode{
                "music"=>lines.push(track()),"weather"=>lines.push(wx()),"fps"=>lines.push(fps()),
                _=>lines.extend([rate("down"),percent("cpu"),percent("mem")]),
            }
        }
        if self.lines!=lines{self.lines=lines;self.dirty=true;}
        self.sync_spectrum();
    }
}
