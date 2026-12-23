//! Monitor selection, pane geometry and wallpaper environment.
use super::App;
use crate::{config::{list, string}, native::{self, Display, IslandAccess}};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::RECT;

pub(crate) fn widget_on(s: &Value, w: &Value, pinned: bool) -> bool {
    s["on"]["widgets"] == true && w["vis"] != false
        && (w["type"] != "lyrics" || s["on"]["dlyric"] == true)
        && (w["top"] == true || (w["type"] == "lyrics" && s["ly"]["top"] == true)) == pinned
}

impl App {
    pub fn disp_rect(&self, role: &str) -> RECT {
        self.disp(role).bounds
    }
    pub fn width(&self) -> i32 {
        self.ds[0].dip(self.ds[0].work.right - self.ds[0].work.left)
    }
    pub(super) fn disp(&self, role: &str) -> &Display {
        let s = &self.state;
        let id = match role {
            "island" if s["island"]["display"] != "follow" => &s["island"]["display"],
            "bar" => &s["settings"]["tbwDisp"],
            _ => &s["settings"]["deskDisp"],
        };
        native::select(&self.ds, id)
    }
    pub(super) fn layout(&self, role: &str) -> RECT {
        let d = self.disp(role);
        match role {
            "weather-worker" => native::rect(0,0,1,1),
            "island" => d.island(&self.state["island"], self.island_offset()),
            "bar" => d.bar().map(|(_, r)| r).unwrap_or_else(|| native::rect(0, 0, 0, 0)),
            "cc" => {
                let r = d.work;
                let w = ((1000. * d.scale) as i32).min(r.right - r.left);
                let h = ((660. * d.scale) as i32).min(r.bottom - r.top);
                native::rect((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h)
            }
            _ => d.work,
        }
    }
    fn automatic_wall_url(&self, display: &Display) -> Option<String> {
        if self.live_wallpapers.contains(&display.id) {
            return None;
        }
        let url = url::Url::from_file_path(self.wall.borrow().as_ref()?).ok()?;
        Some(url.to_string())
    }
    pub(super) fn refresh_wallpapers(&mut self) -> bool {
        let s = &self.state;
        let glass = |preset: &Value| {
            matches!(
                preset.as_str().or(s["preset"].as_str()),
                Some("glass" | "glass2" | "amber" | "liquid")
            )
        };
        let needed = s["settings"]["frost"] != false
            && string(&s["settings"]["frostImg"]).is_empty()
            && ((s["on"]["island"] == true || self.coach > 0)
                && glass(&s["island"]["preset"])
                && string(&s["island"]["bg"]).is_empty()
                || s["on"]["widgets"] == true
                    && list(&s["widgets"]).iter().any(|w| {
                        w["vis"] != false
                            && w["type"] != "photo"
                            && (w["type"] != "lyrics" || s["on"]["dlyric"] == true)
                            && glass(&w["s"]["preset"])
                            && string(&w["s"]["img"]).is_empty()
                            && string(&w["s"]["bg"]).is_empty()
                    }));
        if !needed {
            self.wall_checked = None;
            return false;
        }
        if self
            .wall_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            return false;
        }
        self.wall_checked = Some(Instant::now());
        let live = native::live_wallpaper_displays(&self.ds);
        let system = self.services.wallpaper();
        let changed = live != self.live_wallpapers || system != *self.wall.borrow();
        self.live_wallpapers = live;
        *self.wall.borrow_mut() = system;
        changed
    }
    pub fn env(&self, role: &str) -> Value {
        let d = self.disp(role);
        let displays:Vec<_>=self.ds.iter().enumerate().map(|(n,d)|json!({"id":d.id,"primary":n==0,"no":n,"label":d.name,"w":d.bounds.right-d.bounds.left,"h":d.bounds.bottom-d.bounds.top,"hz":d.hz})).collect();
        json!({"extensions":self.services.extensions.snapshot(role,&self.state),"version":concat!(env!("CARGO_PKG_VERSION"), " Rust"),"hz":d.hz,"displays":displays,"deskDisp":self.disp("desk").id,"wa":d.area(d.work),"bounds":d.area(d.bounds),"wall":self.automatic_wall_url(d),"liveWallpaper":self.live_wallpapers.contains(&d.id),"sysLight":self.system_light,"paused":self.pause_reasons != 0,"tb":if self.state["on"]["tb"] == true {crate::taskbar::theme_hint(&self.state["tb"])} else {Value::Null},"media":self.services.media,"lyrics":self.services.lyrics,"weathers":self.services.weather})
    }
    pub fn live(&self) -> Value {
        let d = self.disp("island");
        let r = self.layout("island");
        let settings = &self.state["settings"];
        let wall = if settings["frost"] == false {
            None
        } else {
            settings["frostImg"]
                .as_str()
                .filter(|src| !src.is_empty())
                .map(str::to_owned)
                .or_else(|| self.automatic_wall_url(d))
        };
        json!({"translation":self.services.extensions.translation(&self.state),"quotas":self.services.extensions.capsules(&self.state),"privacyDots":self.services.extensions.dots(&self.state),"minimized":self.island_access == IslandAccess::Hidden,"clickThrough":self.island_access == IslandAccess::ClickThrough,"peripherals":self.services.peripherals,"doubleClickMs":unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime()},"offset":self.island_offset(),"coach":self.coach,"audio":self.services.audio["speaker"],"full":self.state["island"]["fullscreen"]!="show" && self.services.is_full(d.bounds),"notice":self.services.notice,"wall":wall,"screen":{"x":d.dip(r.left-d.bounds.left),"y":d.dip(r.top-d.bounds.top),"width":d.dip(d.bounds.right-d.bounds.left),"height":d.dip(d.bounds.bottom-d.bounds.top)}})
    }
}
