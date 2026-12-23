//! Frame pacing, geometry, graphics recovery, presentation and input masks.
use super::{cards, clock::Wake, layout, renderer, Island, Music, Renderer, Result};
use crate::config::{string, ValueExt};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::SetPropW;

impl Music {
    fn tint(&mut self,target:[f32;3],t:Duration)->(u32,bool){
        if target!=self.target {self.from=self.rgb;self.target=target;self.changed=t;}
        let mix=(t.saturating_sub(self.changed).as_secs_f32()/0.32).min(1.);
        let mut accent=0;
        for i in 0..3{
            self.rgb[i]=self.from[i]*(1.-mix)+target[i]*mix;
            accent=(accent<<8)|(100.+155.*self.rgb[i]) as u32;
        }
        (if target==[0.;3]&&mix>=1.{0xff92b7}else{accent},mix<1.&&self.from!=self.target)
    }
}

impl Island {
    pub(super) fn side(&self)->bool{matches!(string(&self.settings["edge"]),"left"|"right")}
    pub(super) fn origin(&self)->(f32,f32){
        if !self.side(){return (self.geom.cx/self.geom.scale,self.geom.top)}
        let (half,dy)=if self.opened{(208.,100.)}else if !self.live["notice"].is_null(){(156.,46.)}else{(42.,72.)};
        let x=self.geom.top+half;
        let cx=if self.settings["edge"]=="right"{2.*self.geom.cx/self.geom.scale-x}else{x};
        (cx,(self.rect.bottom-self.rect.top) as f32/(2.*self.geom.scale)-dy)
    }
    pub(super) fn scene(&self,e:f32,n:f32)->layout::Scene{
        if self.side(){
            self.geom.side_scene((self.rect.bottom-self.rect.top) as f32/2.,self.settings["edge"]=="right",e,n)
        }else{self.geom.scene(e,n)}
    }

    pub fn active(&self)->bool{self.visible&&(self.moving||self.dirty||self.shape_dirty)}
    pub fn step(&mut self)->Result<bool>{
        if let Some(capture)=&self.music.capture{
            let bars=capture.bars();
            if self.music.bars!=bars{self.music.bars=bars;self.dirty=true;}
        }
        let active=self.active();
        match self.clock.wait(active,&mut self.source)?{
            Wake::Messages=>Ok(false),
            Wake::Skip=>Ok(true),
            Wake::Frame=>{self.paint_or_recover()?;Ok(true)}
        }
    }
    pub(super) fn paint_or_recover(&mut self)->Result<()>{
        if self.paint().is_ok(){return Ok(())}
        // Retain the CPU snapshot and animation origins. Only retry once.
        self.gpu.take();
        self.gpu=Some(Renderer::new(windows::Win32::Foundation::HWND(self.visual.0),
            (self.rect.right-self.rect.left) as u32,(self.rect.bottom-self.rect.top) as u32,self.geom.scale)?);
        self.dirty=true;
        self.shape_dirty=true;
        self.paint()
    }
    pub(super) fn paint(&mut self)->Result<()>{
        let started=Instant::now();
        let t=self.start.elapsed();
        let e=self.expand.sample(t);
        let n=self.notify.sample(t);
        let mut scene=self.scene(e.x as f32,if self.opened&&self.tab==6{0.}else{n.x as f32});
        if self.tab==3 && self.opened{
            let w=&self.weather[self.city.as_str()];
            scene.panel[0]=if w["isDay"]==true{1.}else{2.};
            scene.panel[1]=w["code"].num(0.) as f32;
            scene.weather[0]=cards::temperature_fraction(w).unwrap_or(-1.);
            scene.weather[1]=if self.opened && !self.motion.reduced {e.x.clamp(0.,1.) as f32}else{1.};
        }
        scene.panel[2]=if !self.live["notice"].is_null(){-1.}else{self.tab as f32};
        let (cx,top)=self.origin();
        let side_x=self.side().then_some(cx);
        if side_x.is_some()&&!self.opened{scene.panel[2]=-1.;}
        scene.panel[3]=top;
        #[cfg(test)] let b=Instant::now();
        let gpu=self.gpu.as_mut().ok_or("device unavailable")?;
        let notice=&self.live["notice"];
        let cover=if notice["kind"]=="bilibili"{string(&notice["avatar"])}
            else if notice.is_null() && ((self.tab==0&&self.opened)||(!self.opened&&self.compact==2)){string(&self.media["thumbUrl"])}else{""};
        let rgb=gpu.set_art(&self.cache,string(&self.media["thumb"]),cover)
            .filter(|_|self.settings["coverColor"]==true&&self.live["notice"].is_null()).unwrap_or_default();
        let (music_accent,blending)=self.music.tint(rgb,t);
        for (to,color) in scene.tint.iter_mut().zip(self.music.rgb){*to+=color*0.18;}
        #[cfg(test)] let art=Instant::now();
        let show_quota=crate::config::list(&self.live["quotas"]).iter().any(|q|!crate::config::list(&q["agents"]).is_empty());
        if self.dirty {
            if notice.is_null() && ((self.opened&&self.tab==7)||(!self.opened&&self.compact==9&&self.lines.len()>=4)) {
                gpu.load_agents(self.geom.scale);
            } else {gpu.set_sticker(&self.settings,&self.cache,self.geom.scale);}
        }
        #[cfg(test)] let stickers=Instant::now();
        if self.dirty{
            gpu.progress=if self.tab==0&&self.opened&&self.media["dur"].num(0.)>0.{Some(self.progress)}else{None};
            gpu.text(&self.lines,self.geom.scale,top,renderer::View{side_x,show_quota,batteries:self.batteries,
                music_accent,bars:self.music.bars,lyrics:self.music.lyrics,
                scroll:(self.opened&&matches!(self.tab,6|7)).then_some(&self.scroll),
                dots:self.live["privacyDots"].as_u64().unwrap_or(0) as u8,
                page:self.opened.then_some(self.tab),hot:self.hot,notice:!self.live["notice"].is_null(),
                meteo_credit:self.opened && self.tab==3 && cards::meteo_credit(&self.weather[self.city.as_str()],string(&self.settings["weatherView"])),
                weather:string(&self.settings["weatherView"]),mode:self.compact,
            })?;}
        #[cfg(test)] let c=Instant::now();
        gpu.draw(&scene);
        #[cfg(test)] let d=Instant::now();
        if !gpu.present()?{return Ok(())}
        // Submit to the compositor before the synchronous layered-window copy.
        // Both use the same sampled pose. A rejected flip must not advance the
        // clickable outline ahead of the pixels that are actually displayed.
        #[cfg(test)] let a=Instant::now();
        if self.shape_dirty || (self.moving&&(self.opened||!n.settled||n.x!=0.)){
            let hit=if self.opened{scene}else{self.scene(0.,n.x as f32)};
            self.mask.apply(self.input,&hit)?;
        }
        #[cfg(test)] {self.stages=[a.elapsed().as_micros(),(c-b).as_micros(),(d-c).as_micros(),(a-d).as_micros()];
            self.detail=[self.dirty as u128,(art-b).as_micros(),(stickers-art).as_micros(),(c-stickers).as_micros()];}
        self.presented+=1;
        if self.probe{unsafe{SetPropW(self.input,windows_sys::w!("XingXu.Frames"),self.presented as usize as _);}}
        self.clock.presented(started);
        self.moving=!e.settled||!n.settled;
        self.dirty=blending;self.shape_dirty=false;
        Ok(())
    }
}
