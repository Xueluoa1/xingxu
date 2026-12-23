//! Hit testing, hover, clicks, scrolling and expansion transitions.
use super::{cards, ui, Action, Hit, Island};
use crate::config::{string, ValueExt};
use serde_json::Value;
use std::time::{Duration, Instant};

impl Island {
    pub(super) fn open(&mut self,open:bool){
        if self.opened==open{return}
        if !open&&matches!(self.tab,6|7){self.tab=1;self.scroll.set(0.);}
        self.opened=open;
        if !open{self.music.lyrics=false;}
        self.hot=Hit::None;
        self.dirty=true;
        self.transitions+=1;
        self.changed=Instant::now();
        self.expand.retarget(self.start.elapsed(),if open{1.}else{0.},self.motion);
        self.moving=true;
        self.shape_dirty=true;
        self.refresh();
    }
    fn agent_card(&self)->bool{self.compact==9&&self.lines.len()>=4&&self.live["notice"].is_null()}
    fn hover_opens(&self)->bool{self.agent_card()||self.settings["trigger"]=="hover"}
    pub fn pending_hover(&self)->bool{self.last_click.is_some() || (!self.held_closed && self.hot!=Hit::Cycle && self.hovered!=self.opened && (self.opened||self.hover_opens()))}

    fn hit(&self,u:f32,v:f32)->Hit{
        if self.opened && self.tab==3 && ui::WEATHER_SOURCE.has(u,v)
            && cards::meteo_credit(&self.weather[self.city.as_str()],string(&self.settings["weatherView"])){
            return Hit::WeatherSource
        }
        if self.side()&&!self.opened{
            if ui::Box2(-22.,105.,44.,32.).has(u,v){Hit::Cycle}else{Hit::Body}
        }else{ui::hit(self.opened,self.tab,u,v,self.has_quota())}
    }
    pub fn hover(&mut self,over:bool,x:i32,y:i32){
        let (cx,top)=self.origin();
        let u=(x-self.rect.left) as f32/self.geom.scale-cx;
        let v=(y-self.rect.top) as f32/self.geom.scale-top;
        let hot=if over{self.hit(u,v)}else{Hit::None};
        if self.hot!=hot{
            if self.hot==Hit::Cycle{self.changed=Instant::now();}
            self.hot=hot;
            self.dirty=true;
        }
        if !over{self.held_closed=false;}
        if self.last_click.is_some_and(|at|at.elapsed().as_millis()>=self.live["doubleClickMs"].as_u64().unwrap_or(500) as u128){
            self.last_click=None;
            if !self.opened{self.cycle();}
        }
        if self.hovered!=over{self.hovered=over;self.changed=Instant::now();}
        if self.opened&&self.tab==6{return}
        if !self.visible||!self.live["notice"].is_null(){return}
        if over&&!self.held_closed&&hot!=Hit::Cycle&&!self.opened&&self.hover_opens()&&self.changed.elapsed().as_millis()>=self.settings["delay"].as_u64().unwrap_or(240) as u128{
            self.tab=match self.compact{9 if self.agent_card()=>7,1|9=>1,4=>5,5=>2,3=>3,_=>0};
            self.open(true);
        }
        if !over&&self.opened&&self.changed.elapsed()>=Duration::from_millis(180){self.open(false);}
    }

    pub fn reading(&self)->bool{self.visible&&(self.hovered||self.opened&&self.tab==6)}
    pub(super) fn detail(&mut self){
        self.tab=6;
        self.scroll.set(0.);
        self.dirty=true;
        self.open(true);
        self.refresh();
    }
    pub fn wheel(&mut self,delta:i32){
        if !self.visible||delta==0{return}
        if !self.opened && matches!(string(&self.live["notice"]["kind"]),"notify"|"bilibili"){
            self.detail();return
        }
        if !self.opened{return}
        if self.tab==0{self.music_wheel(delta);}
        if self.tab==7 {
            let last=(self.lines.len()/4).saturating_sub(3) as f32;
            let pos=(self.scroll.get()-delta.signum() as f32).clamp(0.,last);
            if pos!=self.scroll.get(){self.scroll.set(pos);self.dirty=true;}
        }else if self.tab==6 {
            let y=(self.scroll.get()-delta as f32*0.35).max(0.);
            if y!=self.scroll.get(){self.scroll.set(y);self.dirty=true;}
        }
    }
    pub fn click(&mut self,x:i32,y:i32)->Option<Action>{
        let n=&self.live["notice"];
        if self.opened&&self.tab==6 {
            let (cx,top)=self.origin();
            let u=x as f32/self.geom.scale-cx;
            let v=y as f32/self.geom.scale-top;
            if v<44.&&u>=149. {
                self.held_closed=true;
                self.open(false);
                return None
            }
            if v<44.&&u>64. {
                if n.is_null(){
                    if self.live["translation"]["text"].is_string(){return Some(Action::Notice("copy-translation",Value::Null,false))}
                }else{return Some(Action::Notice("extension-open",n["id"].clone(),false))}
            }
            return None
        }
        if !n.is_null(){
            let id=n["id"].clone();
            match string(&n["kind"]){
                "bilibili" if x as f32/self.geom.scale-self.origin().0>68.=>return Some(Action::Notice("extension-read",id,false)),
                "notify"|"bilibili"=>{self.detail();return None}
                kind if crate::widgets::known(kind)=>return Some(Action::Notice("extension-open",id,false)),
                "otp"=>return Some(Action::Notice("copy-code",id,false)),
                "clipboard"=>return Some(Action::Notice("notice-open",id,true)),
                "track"|"osd"=>self.tab=0,
                "timer"=>self.tab=4,
                _=>self.tab=5,
            }
            self.open(true);
            return Some(Action::Notice("notice-open",id,false))
        }
        let (cx,top)=self.origin();
        let u=x as f32/self.geom.scale-cx;
        let v=y as f32/self.geom.scale-top;
        if !self.opened{
            if self.hit(u,v)==Hit::Cycle{self.cycle();return None}
            if !self.agent_card()&&self.settings["trigger"]=="double"&&!self.last_click.take().is_some_and(|at|at.elapsed().as_millis()<=self.live["doubleClickMs"].as_u64().unwrap_or(500) as u128){
                self.last_click=Some(Instant::now());return None
            }
            self.tab=match self.compact{9 if self.agent_card()=>7,1|9=>1,4=>5,5=>2,3=>3,_=>0};
        }
        if self.opened && self.tab==0 && (if self.music.lyrics{ui::Box2(-190.,77.,380.,113.)}else{ui::Box2(-117.,78.,294.,27.)}).has(u,v){
            self.music_wheel(if self.music.lyrics{1}else{-1});
            return None
        }
        match self.hit(u,v){
            Hit::Body=>{self.held_closed=false;self.open(true);}
            Hit::Close=>{self.held_closed=self.hovered;self.open(false);}
            Hit::Tab(tab)=>{self.scroll.set(0.);self.tab=tab;self.dirty=true;}
            Hit::Clips=>return Some(Action::More("clipboard")),
            Hit::More=>return Some(Action::More("focus")),
            Hit::WeatherSource=>return Some(Action::WeatherSource),
            Hit::Devices=>{self.tab=if self.tab==5{1}else{5};self.dirty=true;}
            hit @ (Hit::Weather(_)|Hit::Forecast)=>{
                let active=string(&self.settings["weatherView"]);
                if active!="details"{self.previous_view=if active=="hourly"{"hourly"}else{"week"};}
                let next=match hit{
                    Hit::Weather(0)=>"week",Hit::Weather(1)=>"hourly",
                    Hit::Forecast if active=="details"=>self.previous_view,
                    _=>"details",
                };
                return Some(Action::Weather(next))
            }
            Hit::Seek if self.media["dur"].num(0.)>0.=>{
                return Some(Action::Seek(((u-ui::SEEK.0)/ui::SEEK.2).clamp(0.,1.) as f64*self.media["dur"].num(0.),crate::services::track_key(&self.media)))
            }
            Hit::Control(n) if self.tab==0=>return Some(Action::Media(match n{-1=>"prev",1=>"next",_=>"play"})),
            Hit::Control(n)=>return Some(match n{
                -1=>Action::Timer("timer",25),
                1=>Action::Timer("timer",0),
                _ if self.settings["timer"].is_null()=>Action::Timer("timer",25),
                _=>Action::Timer("timer-toggle",0),
            }),
            _=>return None,
        }
        self.refresh();None
    }

    pub fn music_wheel(&mut self,delta:i32){
        if delta!=0 && self.opened && self.tab==0 && self.music.lyrics!=(delta<0){
            self.music.lyrics=delta<0;
            self.dirty=true;
            self.refresh();
        }
    }
}
