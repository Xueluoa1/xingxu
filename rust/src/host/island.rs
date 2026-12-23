//! Island positioning, onboarding and native pointer input.
use super::{App, IslandMove};
use crate::native::{self, Display, IslandAccess};
use serde_json::{json, Value};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// The pointer is in physical screen coordinates. Use the destination
// monitor's bounds directly, even when it is left of the primary or its
// scale differs. Keep the current capture until the button is released.
pub(super) fn island_drop(displays:&[Display],current:&str,(x,y):(i32,i32),side:bool)->Option<(String,i64)>{
    let d=displays.iter().find(|d|{
        let b=d.bounds;
        x>=b.left && x<b.right && y>=b.top && y<b.bottom
    })?;
    if d.id==current{return None}
    let b=d.bounds;
    let (p,start,end)=if side{(y,b.top,b.bottom)}else{(x,b.left,b.right)};
    let raw=100.*(f64::from(p)-f64::from(start))/(f64::from(end)-f64::from(start))-50.;
    let offset=if raw.abs()<=2.{0}else{raw.round().clamp(-45.,45.) as i64};
    Some((d.id.clone(),offset))
}

impl App {
    pub(super) fn island_offset(&self) -> i64 {
        self.island_move.as_ref().map(|m| m.preview).or(self.coach_offset)
            .unwrap_or_else(|| self.state["island"]["offset"].as_i64().unwrap_or(0))
    }
    pub(crate) fn move_island(&mut self, phase: &str, point: &Value) {
        let side = self.state["island"]["edge"] != "top";
        let pos = point.get(usize::from(side)).and_then(Value::as_f64);
        if phase == "begin" {
            let initial = self.island_offset();
            self.island_move = pos.map(|origin| IslandMove { origin, initial, preview: initial, excess: 0, moved: false });
            return;
        }
        if !matches!(phase, "update" | "end") { return; }
        let d = self.disp("island");
        let b = d.bounds;
        let span = f64::from(if side { b.bottom-b.top } else { b.right-b.left }) / d.scale;
        let Some(m) = self.island_move.as_mut() else { return };
        let previous = (m.preview, m.excess);
        if let Some(pos) = pos.filter(|_| span > 0.) {
            let delta = pos - m.origin;
            let raw = m.initial as f64 + 100. * delta / span;
            let limited = raw.clamp(-45., 45.);
            m.preview = if raw.abs() <= 2. { 0 } else { (limited + 0.5).floor() as i64 };
            m.excess = ((raw - limited) * span / 100.).round() as i64;
            m.moved |= delta.abs() >= 4.;
        }
        let (offset, excess, moved) = (m.preview, m.excess, m.moved);
        if previous.1 != excess || phase == "end" {
            self.send("island", "relay:edgeStretch", json!(if phase == "end" { 0 } else { excess }));
        }
        if previous.0 != offset {
            let rect = self.layout("island");
            if let Some(p) = self.panes.get_mut("island") {
                if let Some(i)=&mut p.island{i.place(rect);}
                p.window.fit(rect, "island");
                p.rect = rect;
                p.input_dirty = true;
            }
            self.send("island", "island:live", self.live());
        }
        if phase == "end" {
            self.island_move = None;
            if self.coach != 0 {
                self.coach_offset = Some(offset);
                if self.coach == 3 && moved { self.advance_coach(3); }
            } else if self.state["island"]["offset"] != offset {
                let old = self.state.clone();
                self.state["island"]["offset"] = json!(offset);
                self.update(old, "");
            }
        }
    }
    fn coach_status(&mut self) {
        self.send("island", "island:live", self.live());
        self.send("cc", "island:status", self.mailbox_status());
    }
    pub(crate) fn start_coach(&mut self) -> bool {
        if self.coach != 0 || self.gesture.is_some() || self.island_full() || self.pause_reasons != 0 { return false; }
        self.coach = 1;
        self.coach_offset = self.state["island"]["offset"].as_i64();
        self.set_island_access(IslandAccess::Normal);
        if let Err(e) = self.sync("") {
            self.finish_coach(false);
            native::warn(&e);
            return false;
        }
        self.coach_status();
        true
    }
    pub(crate) fn advance_coach(&mut self, step: u64) -> bool {
        if step == 0 || self.coach != step { return false; }
        if step == 4 { return self.finish_coach(true); }
        self.coach += 1;
        self.coach_status();
        true
    }
    pub(crate) fn finish_coach(&mut self, done: bool) -> bool {
        if self.coach == 0 { return false; }
        self.coach = 0;
        self.coach_offset = None;
        self.island_move = None;
        if done {
            self.state["island"]["tutorialDone"] = json!(true);
            self.broadcast("relay:coachDone", &Value::Null);
        }
        self.coach_status();
        if let Err(e) = self.sync("") { native::warn(&e); }
        true
    }
    pub fn set_island_access(&mut self, access: IslandAccess) {
        self.island_access = access;
        native::set_tray_checks(&self.state, access);
        if let Some(p) = self.panes.get_mut("island") {
            let (x, y) = native::cursor();
            p.input_dirty = true;
            p.window.input(access == IslandAccess::Normal && p.inside(x, y));
            if access != IslandAccess::Normal { p.window.focus(false); }
            if access == IslandAccess::Hidden { p.visibility(false); }
        }
        self.sync_extensions();
        self.send("island", "island:live", self.live());
    }

    pub(super) fn island_input(&mut self,msg:&MSG)->Result<(),String>{
        use crate::island_native::Action;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetCapture,ReleaseCapture};
        let Some(p)=self.panes.get("island") else{return Ok(())};
        let id=p.serial;
        let pt=||{let (x,y)=native::cursor();json!([x as f64/p.scale,y as f64/p.scale])};
        match msg.message{
            WM_MOUSEWHEEL=>{
                if let Some(i)=self.panes.get_mut("island").and_then(|p|p.island.as_mut()){
                    i.wheel((msg.wParam>>16) as i16 as i32);
                }
            }
            WM_LBUTTONDOWN if native::down(18)=>{
                unsafe{SetCapture(msg.hwnd);}
                self.move_island("begin",&pt());
            }
            WM_MOUSEMOVE if self.island_move.is_some()=>self.move_island("update",&pt()),
            WM_LBUTTONUP|WM_CAPTURECHANGED if self.island_move.is_some()=>{
                let point=pt();
                unsafe{ReleaseCapture();}
                let target=if msg.message==WM_LBUTTONUP {
                    island_drop(&self.ds,&self.disp("island").id,native::cursor(),self.state["island"]["edge"]!="top")
                }else{None};
                if let Some((display,offset))=target {
                    let old=self.state.clone();
                    self.island_move=None;
                    self.state["island"]["display"]=json!(display);
                    self.state["island"]["offset"]=json!(offset);
                    self.update(old,"");
                }else{
                    self.move_island("end",&point);
                }
            }
            WM_RBUTTONUP=>self.command("island",id,0,"island",&json!(["menu",null])),
            WM_LBUTTONUP=>{
                let action=self.panes.get_mut("island").and_then(|p|p.island.as_mut()).and_then(|i|i.click((msg.lParam as i16) as i32,((msg.lParam>>16) as i16) as i32));
                match action{
                    Some(Action::WeatherSource)=>{native::open("https://open-meteo.com/");}
                    Some(Action::Weather(view))=>{
                        let old=self.state.clone();
                        self.state["island"]["weatherView"]=json!(view);
                        self.update(old,"");
                    }
                    Some(Action::Seek(sec,key))=>self.command("island",id,0,"seek",&json!([sec,key])),
                    Some(Action::Media(cmd))=>self.command("island",id,0,"media",&json!([cmd])),
                    Some(Action::Timer(cmd,n))=>self.command("island",id,0,"island",&json!([cmd,n])),
                    Some(Action::Notice(cmd,n,detail))=>{
                        self.command("island",id,0,"island",&json!([cmd,n]));
                        if detail {
                            self.island_detail=Some("clipboard");
                            self.sync("")?;
                        }
                    }
                    Some(Action::More(tab))=>{self.island_detail=Some(tab);self.sync("")?;}
                    None=>{}
                }
            }
            _=>{}
        }
        Ok(())
    }
}
