use crate::{
    assets,
    config::{self, list, string, ValueExt},
    drag,
    edit::{self, Undo},
    native::{self, Display, IslandAccess, Window},
    services::Services,
};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs, io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::PathBuf,
    ptr::null_mut,
    rc::Rc,
    sync::mpsc::{self, Sender},
    time::{Duration, Instant},
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows::core::{Interface, HSTRING};
use windows_sys::Win32::{
    Foundation::*, System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*,
};
use wry::{
    DragDropEvent, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};
pub enum Event {
    Ipc(String, u64, String),
    Drop(String, u64, DragDropEvent),
    Dragged(u64, Result<drag::DropResult, String>),
    Service(String, Value),
    Reply(String, u64, u64, Value),
}
#[derive(Clone)]
pub struct Bus {
    sender: Sender<Event>,
    thread: u32,
}
impl Bus {
    pub fn send(&self, e: Event) {
        if self.sender.send(e).is_ok() {
            unsafe {
                PostThreadMessageW(self.thread, native::WAKE, 0, 0);
            }
        }
    }
}
pub struct Pane {
    pub web: WebView,
    pub window: Window,
    pub serial: u64,
    pub hit: Value,
    ready: bool,
    queue: Vec<(String, Value)>,
    pub rect: RECT,
    scale: f64,
    last_empty: Instant,
    pub grants: HashSet<String>,
    visible: bool,
    last_interaction: Instant,
    memory_low: bool,
}
impl Pane {
    fn update_memory_target(&mut self, interactive: bool) {
        if interactive {
            self.last_interaction = Instant::now();
        }
        let low = self.last_interaction.elapsed() >= Duration::from_secs(10);
        if low == self.memory_low {
            return;
        }
        self.memory_low = low;
        // Older runtimes may lack this hint. Scripts, timers and input stay active.
        unsafe {
            if let Ok(view) = self
                .web
                .controller()
                .CoreWebView2()
                .and_then(|w| w.cast::<ICoreWebView2_19>())
            {
                let _ = view.SetMemoryUsageTargetLevel(if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
            }
        }
    }
    pub fn is_shown(&self) -> bool {
        self.visible
    }
    pub fn visibility(&mut self, show: bool) {
        if !self.ready {
            return;
        }
        self.visible = show;
        if show {
            self.window.show(false)
        } else {
            unsafe {
                ShowWindow(self.window.0, SW_HIDE);
            }
        }
    }
    pub fn post(&self, method: &str, args: Vec<Value>) {
        let mut args = Value::Array(args);
        assets::translate(&mut args, true);
        let message = HSTRING::from(serde_json::to_string(&(method, args)).unwrap());
        unsafe {
            let _ = self
                .web
                .controller()
                .CoreWebView2()
                .and_then(|view| view.PostWebMessageAsJson(&message));
        }
    }
    pub fn scale(&self) -> f64 {
        self.scale
    }
    pub fn emit(&mut self, ch: &str, v: Value) {
        if self.ready {
            self.post("emit", vec![json!(ch), v])
        } else {
            self.queue.push((ch.into(), v))
        }
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        if self.hit["capture"] == true {
            return true;
        }
        let x = f64::from(x - self.rect.left) / self.scale;
        let y = f64::from(y - self.rect.top) / self.scale;
        list(&self.hit["rects"]).iter().any(|r| {
            let (a, b) = (r[0].num(0.), r[1].num(0.));
            x >= a && y >= b && x < a + r[2].num(0.) && y < b + r[3].num(0.)
        })
    }
}
pub struct Gesture {
    pub token: u64,
    pub owner: u64,
    pub request: u64,
    pub chosen: Vec<String>,
    pub origin: (i32, i32),
    pub started: bool,
    pub at: Instant,
    pub internal: Option<String>,
    pub done: bool,
    pub target_widget: Option<String>,
}
struct IslandMove {
    origin: f64,
    initial: i64,
    preview: i64,
    excess: i64,
    moved: bool,
}
pub(crate) fn widget_on(s: &Value, w: &Value, pinned: bool) -> bool {
    s["on"]["widgets"] == true && w["vis"] != false
        && (w["type"] != "lyrics" || s["on"]["dlyric"] == true)
        && (w["top"] == true || (w["type"] == "lyrics" && s["ly"]["top"] == true)) == pinned
}
pub struct App {
    pub state: Value,
    recovering_config: bool,
    pub profile: PathBuf,
    pub panes: HashMap<String, Pane>,
    pub ds: Vec<Display>,
    pub bus: Bus,
    pub next: u64,
    pub undo: HashMap<u64, Undo>,
    pub assets: crate::asset_cache::Cache,
    pub gesture: Option<Gesture>,
    pub services: Services,
    pub tab: String,
    island_move: Option<IslandMove>,
    coach_offset: Option<i64>,
    pub smoke: bool,
    report: HashMap<String, Value>,
    errors: Vec<String>,
    start: Instant,
    pub quit: bool,
    ctx: WebContext,
    wall: Rc<RefCell<Option<PathBuf>>>,
    live_wallpapers: HashSet<String>,
    wall_checked: Option<Instant>,
    roots: Vec<PathBuf>,
    last_tick: Instant,
    last_pointer: (i32,i32),
    last_motion: Instant,
    pub cc_page: String,
    pub controller: Window,
    pub coach: u64,
    pub island_access: IslandAccess,
    pub isolated: bool,
    pub(crate) pause_reasons: usize,
    system_light: bool,
}
fn update_pause(reasons: &mut usize, cause: usize, active: bool) -> Option<bool> {
    let was_paused = *reasons != 0;
    if active {
        *reasons |= cause
    } else {
        *reasons &= !cause
    }
    let paused = *reasons != 0;
    (paused != was_paused).then_some(paused)
}
impl App {
    fn island_offset(&self) -> i64 {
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
                p.window.fit(rect, "island");
                p.rect = rect;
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
            p.window.input(access == IslandAccess::Normal && p.inside(x, y));
            if access != IslandAccess::Normal { p.window.focus(false); }
            if access == IslandAccess::Hidden { p.visibility(false); }
        }
        self.send("island", "island:live", self.live());
    }
    pub fn disp_rect(&self, role: &str) -> RECT {
        self.disp(role).bounds
    }
    pub fn width(&self) -> i32 {
        self.ds[0].dip(self.ds[0].work.right - self.ds[0].work.left)
    }
    fn disp(&self, role: &str) -> &Display {
        let s = &self.state;
        let id = match role {
            "island" if s["island"]["display"] != "follow" => &s["island"]["display"],
            "bar" => &s["settings"]["tbwDisp"],
            _ => &s["settings"]["deskDisp"],
        };
        native::select(&self.ds, id)
    }
    fn layout(&self, role: &str) -> RECT {
        let d = self.disp(role);
        match role {
            "island" => d.island(&self.state["island"], self.island_offset()),
            "bar" => d.bar().unwrap_or_else(|| native::rect(0, 0, 0, 0)),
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
    fn refresh_wallpapers(&mut self) -> bool {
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
        json!({"version":concat!(env!("CARGO_PKG_VERSION"), " Rust"),"hz":d.hz,"displays":displays,"deskDisp":self.disp("desk").id,"wa":d.area(d.work),"bounds":d.area(d.bounds),"wall":self.automatic_wall_url(d),"liveWallpaper":self.live_wallpapers.contains(&d.id),"sysLight":self.system_light,"paused":self.pause_reasons != 0,"tb":if self.state["on"]["tb"] == true {crate::taskbar::theme_hint(&self.state["tb"])} else {Value::Null},"media":self.services.media,"lyrics":self.services.lyrics,"weathers":self.services.weather})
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
        json!({"minimized":self.island_access == IslandAccess::Hidden,"clickThrough":self.island_access == IslandAccess::ClickThrough,"peripherals":self.services.peripherals,"doubleClickMs":unsafe{windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime()},"offset":self.island_offset(),"coach":self.coach,"audio":self.services.audio["speaker"],"full":self.state["island"]["fullscreen"]!="show" && self.services.is_full(d.bounds),"notice":self.services.notice,"wall":wall,"screen":{"x":d.dip(r.left-d.bounds.left),"y":d.dip(r.top-d.bounds.top),"width":d.dip(d.bounds.right-d.bounds.left),"height":d.dip(d.bounds.bottom-d.bounds.top)}})
    }
    pub fn create(&mut self, role: &str, page: &str) -> Result<(), String> {
        if let Some(p) = self.panes.get_mut(role) {
            if role == "cc" {
                if !self.smoke {
                    p.window.show(true);
                }
                if !page.is_empty() {
                    p.emit("relay:go", json!(page));
                }
            }
            return Ok(());
        }
        let serial = self.next;
        self.next += 1;
        let r = self.layout(role);
        let scale = self.disp(role).scale;
        let name = format!(
            "星叙 · {}",
            match role {
                "cc" => "控制中心",
                "island" => "灵动岛",
                "bar" => "任务栏挂件",
                "deskTop" => "置顶插件",
                _ => "桌面插件",
            }
        );
        let win = Window::new(role, &name, r).map_err(|e| e.to_string())?;
        let html = if role == "deskTop" { "desk" } else { role };
        let mut url = url::Url::parse(&format!("{}/ui/{html}.html", assets::ORIGIN)).unwrap();
        url.query_pairs_mut()
            .append_pair("role", role)
            .append_pair("page", page);
        if role == "cc" && win.rounded_frame() {
            url.query_pairs_mut().append_pair("rounded", "1");
        }
        let url = url.to_string();
        let nav = url.clone();
        let origin = assets::ORIGIN;
        let mut boot = json!({"role":role,"state":config::view(&self.state,role),"env":self.env(role),"live":if role=="island"{self.live()}else{Value::Null},"smoke":self.smoke});
        assets::translate(&mut boot, true);
        let script = include_str!("../assets/bridge.js")
            .replace("__SOLAR__", include_str!("../assets/ui/solar.js"))
            .replace(
                "__WEATHER__",
                &include_str!("../assets/weather.js")
                    .replace("const {solarDay}=require('./ui/solar');", ""),
            )
            .replace("__BOOT__", &boot.to_string());
        let bus = self.bus.clone();
        let ipc_role = role.to_owned();
        let drop_bus = self.bus.clone();
        let drop_role = role.to_owned();
        let roots = self.roots.clone();
        let wall = self.wall.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.ctx)
            .with_url(&url)
            .with_transparent(role != "cc")
            .with_focused(false)
            .with_asynchronous_custom_protocol("xingxu".into(), move |_, req, responder| {
                assets::serve(req.uri().path(), &roots, wall.borrow().as_deref(), responder);
            })
            .with_initialization_script(script)
            .with_navigation_handler(move |u| u == nav)
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req| {
                if req.uri().to_string().starts_with(&format!("{origin}/ui/"))
                    && req.body().len() <= 48 * 1024 * 1024
                {
                    bus.send(Event::Ipc(ipc_role.clone(), serial, req.body().clone()))
                }
            })
            .with_drag_drop_handler(move |e| {
                drop_bus.send(Event::Drop(drop_role.clone(), serial, e));
                true
            });
        // Borrow the environment from a live pane so that the last pane can
        // still release the runtime when the app returns to tray-only mode.
        let builder = match self.panes.values().next() {
            Some(pane) => builder.with_environment(pane.web.environment()),
            None => builder,
        };
        let web = builder.build(&win).map_err(|e| {
            format!("无法打开 {name}。请检查 Microsoft Edge WebView2 Runtime。\n{e}")
        })?;
        self.panes.insert(
            role.into(),
            Pane {
                web,
                window: win,
                serial,
                hit: Value::Null,
                ready: false,
                queue: vec![],
                rect: r,
                scale,
                last_empty: Instant::now(),
                grants: HashSet::new(),
                visible: false,
                last_interaction: Instant::now(),
                memory_low: false,
            },
        );
        Ok(())
    }
    pub fn send(&mut self, role: &str, ch: &str, v: Value) {
        if let Some(p) = self.panes.get_mut(role) {
            p.emit(ch, v)
        }
    }
    pub fn subscribed(&self, role: &str, ch: &str) -> bool {
        let s=&self.state;
        let media=matches!(ch,"media"|"lyrics");
        match role {
            "cc" => media && matches!(self.cc_page.as_str(),"music"|"home"),
            "island" => !media || s["island"]["music"]==true,
            "bar" => list(&s["tbw"]).iter().any(|w| if media {
                w["type"]=="lyric" && s["on"]["tlyric"]==true
            } else { ch=="sys" && w["type"]=="sys" }),
            "desk"|"deskTop" => list(&s["widgets"]).iter().any(|w| {
                widget_on(s,w,role=="deskTop") && if media {
                    w["type"]=="lyrics" || w["type"]=="music"
                } else {w["type"]==ch}
            }),
            _ => false,
        }
    }
    pub fn broadcast(&mut self, ch: &str, v: &Value) {
        if matches!(ch,"media"|"lyrics"|"sys"|"fps") {
            for role in ["desk","deskTop","cc","bar","island"] {
                if self.panes.contains_key(role) && self.subscribed(role, ch) {
                    self.send(role,ch,v.clone())
                }
            }
        } else {
            for p in self.panes.values_mut() { p.emit(ch, v.clone()) }
        }
    }
    pub fn reply(&self, role: &str, serial: u64, id: u64, data: Value) {
        if id != 0 {
            if let Some(p) = self.panes.get(role).filter(|p| p.serial == serial) {
                p.post("reply", vec![json!(id), data]);
            }
        }
    }
    pub fn sync(&mut self, except: &str) -> Result<(), String> {
        if self.state["on"]["island"] != true && self.coach == 0 {
            self.island_access = IslandAccess::Normal;
            self.island_move = None;
        }
        native::set_tray_checks(&self.state, self.island_access);
        self.refresh_wallpapers();
        let s = &self.state;
        let ws = list(&s["widgets"]);
        let widgets = s["on"]["widgets"] == true;
        let want = [
            (
                "desk",
                ws.iter().any(|w| widget_on(s, w, false)),
            ),
            (
                "deskTop",
                ws.iter().any(|w| widget_on(s, w, true)),
            ),
            ("bar", s["on"]["tbw"] == true && list(&s["tbw"]).iter().any(|w| w["type"]!="lyric" || s["on"]["tlyric"]==true)),
            ("island", s["on"]["island"] == true || self.coach > 0),
        ];
        for (role, needed) in want {
            if needed || self.smoke {
                self.create(role, "")?;
            } else if role != "deskTop" || !widgets {
                self.panes.remove(role);
            }
        }
        let mail_active = self.pause_reasons==0 && self.panes.contains_key("island") && self.state["on"]["island"]==true && self.state["island"]["otpAlerts"]==true;
        let listen = self.pause_reasons == 0 && !self.smoke && self.panes.contains_key("island")
            && self.state["island"]["clipboardEnabled"] == true;
        self.services.clips.listen(listen.then_some(self.controller.0));
        self.services.mail.sync(&self.state["island"]["mailboxes"],mail_active,&self.bus);
        let keys: Vec<_> = self.panes.keys().cloned().collect();
        for role in keys {
            let r = self.layout(&role);
            let scale = self.disp(&role).scale;
            let env = self.env(&role);
            let p = self.panes.get_mut(&role).unwrap();
            if role != "cc" {
                if (p.rect.left, p.rect.top, p.rect.right, p.rect.bottom)
                    != (r.left, r.top, r.right, r.bottom)
                {
                    p.window.fit(r, &role);
                    p.rect = r;
                }
                p.scale = scale;
            }
            if role != except {
                p.emit("state", config::view(&self.state, &role));
            }
            p.emit("env", env);
        }
        self.send("island", "island:live", self.live());
        Ok(())
    }
    pub fn update(&mut self, old: Value, except: &str) -> bool {
        self.commit(old, except, false)
    }
    pub fn commit(&mut self, old: Value, except: &str, replace: bool) -> bool {
        let recover = replace && self.recovering_config;
        if !recover && old == self.state {
            return true;
        }
        let auto_changed = !self.isolated && old["settings"]["auto"] != self.state["settings"]["auto"];
        if auto_changed {
            if let Err(e) = crate::taskbar::autostart(self.state["settings"]["auto"] == true) {
                self.state = old;
                self.broadcast("relay:feedback", &json!(e.to_string()));
                let _ = self.sync("");
                return false;
            }
        }
        let weather_source_changed = old["settings"]["wxSrc"] != self.state["settings"]["wxSrc"];
        let saved = if recover {
            config::finish_recovery(&self.profile, &self.state)
        } else if self.recovering_config {
            config::save_recovery(&self.profile, &self.state)
        } else {
            config::save(&self.profile, &self.state)
        };
        if let Err(e) = saved {
            if !self.isolated && old["settings"]["auto"] != self.state["settings"]["auto"] {
                let _ = crate::taskbar::autostart(old["settings"]["auto"] == true);
            }
            self.state = old;
            self.broadcast("relay:feedback", &json!(format!("保存配置失败：{e}")));
            let _ = self.sync("");
            return false;
        }
        if recover { self.recovering_config = false; }
        if recover || ["widgets","island","settings"].iter().any(|k|old[*k] != self.state[*k]) {
            self.assets.changed();
        }
        if weather_source_changed {
            self.services.weather = json!({});
            self.expire_weather(true);
            self.broadcast("weather", &Value::Null);
        }
        if let Err(e) = self.sync(except) {
            native::warn(&e)
        }
        true
    }
    pub fn ready(&mut self, role: &str, v: Value) {
        self.report.insert(role.into(), v);
        let p = self.panes.get_mut(role).unwrap();
        p.ready = true;
        for (ch, v) in std::mem::take(&mut p.queue) {
            p.post("emit", vec![json!(ch), v])
        }
        if role == "cc" && self.recovering_config {
            p.emit("relay:feedback", json!("配置文件损坏，当前使用恢复布局。可在设置中导入备份或重置配置，原文件会保留。"));
        }
        if !self.smoke && (role == "cc" || self.pause_reasons == 0)
            && (role != "bar" || p.rect.right > p.rect.left)
            && !(role == "island" && self.island_access == IslandAccess::Hidden) {
            p.window.show(role == "cc");
            p.visible = true;
            if role != "cc" {
                p.window.fit(p.rect, role);
            }
        }
    }
    fn event(&mut self, e: Event) {
        match e {
            Event::Ipc(role, serial, raw)
                if self.panes.get(&role).is_some_and(|p| p.serial == serial) =>
            {
                let Ok(mut req) = serde_json::from_str::<Value>(&raw) else {
                    return;
                };
                assets::translate(&mut req, false);
                let cmd = string(&req["cmd"]);
                let id = req["id"].as_u64().unwrap_or(0);
                match cmd {
                    "ready" => self.ready(&role, req["args"][0].clone()),
                    "pageError" => self.errors.push(format!("{}: {}", role, req["args"][0])),
                    _ => self.command(&role, serial, id, cmd, &req["args"]),
                }
            }
            Event::Drop(role, serial, e) => {
                let Some(p) = self.panes.get_mut(&role).filter(|p| p.serial == serial) else {
                    return;
                };
                let (kind, paths, point) = match e {
                    DragDropEvent::Enter { paths, position } => ("dragenter", paths, position),
                    DragDropEvent::Over { position } => ("dragover", vec![], position),
                    DragDropEvent::Drop { paths, position } => ("drop", paths, position),
                    DragDropEvent::Leave => ("dragleave", vec![], (0, 0)),
                    _ => return,
                };
                let paths: Vec<_> = paths
                    .iter()
                    .filter_map(|p| p.to_str())
                    .filter(|s| config::local(s).is_some())
                    .take(256)
                    .collect();
                if kind == "drop" {
                    p.grants = paths.iter().map(|p| config::key(p)).collect();
                    if let Some(g) = &mut self.gesture {
                        if g.started {
                            g.internal = Some(role.clone());
                        }
                    }
                }
                p.post("drag", vec![json!(kind), json!(paths), json!(point)]);
            }
            Event::Dragged(token, result) => {
                let Some(g) = self.gesture.as_mut().filter(|g| g.token == token) else {
                    return;
                };
                match result {
                    Ok(r) => {
                        if r.target.is_some() {
                            g.internal = r.target;
                        }
                        g.done = true;
                        g.at = Instant::now();
                        for role in ["desk", "deskTop"] {
                            self.send(
                                role,
                                "relay:shelfEnd",
                                json!({"token":token,"dropped":r.dropped}),
                            );
                        }
                        if !r.dropped || self.gesture.as_ref().unwrap().internal.is_none() {
                            self.end_drag(r.dropped, None, None);
                        }
                    }
                    Err(e) => {
                        self.end_drag(false, None, Some(e));
                    }
                }
            }
            Event::Service(ch, v) => self.service_event(&ch, v),
            Event::Reply(role, serial, id, v) => self.reply(&role, serial, id, v),
            _ => {}
        }
    }
    pub fn end_drag(&mut self, dropped: bool, accepted: Option<Vec<String>>, err: Option<String>) {
        let Some(g) = self.gesture.take() else { return };
        let old = self.state.clone();
        edit::settled(&mut self.state, &g.chosen, accepted.as_deref(), dropped);
        self.update(old, "");
        let (x, y) = native::cursor();
        let hover = self.panes.get("island").is_some_and(|p| p.inside(x, y));
        self.reply(
            "island",
            g.owner,
            g.request,
            json!({"ok":err.is_none(),"message":err,"started":g.started,"hover":hover}),
        );
    }
    fn tick(&mut self) {
        self.capture_clipboard_event();
        if let Some(g) = &self.gesture {
            if g.done && g.at.elapsed() > Duration::from_millis(900) {
                self.end_drag(false, None, None);
            } else if !g.started {
                let (x, y) = native::cursor();
                if !native::down(native::primary_button()) || native::down(27) {
                    self.end_drag(false, None, None);
                } else if (x - g.origin.0).abs() >= unsafe { GetSystemMetrics(SM_CXDRAG) }
                    || (y - g.origin.1).abs() >= unsafe { GetSystemMetrics(SM_CYDRAG) }
                {
                    let g = self.gesture.as_mut().unwrap();
                    g.started = true;
                    let token = g.token;
                    let chosen = g.chosen.clone();
                    let b = self.bus.clone();
                    let owner = self.panes["island"].window.0 as isize;
                    let targets = self
                        .panes
                        .iter()
                        .filter(|(r, _)| {
                            r.starts_with("desk")
                                || r.as_str() == "island"
                                || r.as_str() == "cc"
                                || r.as_str() == "bar"
                        })
                        .map(|(r, p)| (r.clone(), p.window.0 as isize))
                        .collect::<Vec<_>>();
                    for role in ["desk", "deskTop"] {
                        self.send(
                            role,
                            "relay:shelfStart",
                            json!({"token":token,"count":chosen.len()}),
                        );
                    }
                    std::thread::spawn(move || {
                        b.send(Event::Dragged(token, drag::run(owner, &chosen, &targets)))
                    });
                }
            }
        }
        let (x, y) = native::cursor();
        if self.last_pointer != (x,y) {
            self.last_pointer=(x,y);
            self.last_motion=Instant::now();
        }
        let foreground = unsafe { GetForegroundWindow() };
        for (r, p) in &mut self.panes {
            if r != "cc" && !self.smoke {
                let inside = (r != "island" || self.island_access == IslandAccess::Normal) && p.inside(x, y);
                p.window.input(inside);
                if r.starts_with("desk") || r == "island" || r=="bar" {
                    let interactive = p.visible
                        && (inside
                            || foreground == p.window.0
                            || r == "island" && (!self.tab.is_empty() || self.gesture.is_some()));
                    p.update_memory_target(interactive);
                }
            }
        }
        if self.last_tick.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.last_tick = Instant::now();
        if self.panes.contains_key("bar") {
            let r = self.layout("bar");
            let p = self.panes.get_mut("bar").unwrap();
            if (p.rect.left, p.rect.top, p.rect.right, p.rect.bottom) != (r.left, r.top, r.right, r.bottom) {
                p.rect = r;
                if r.right > r.left { p.window.fit(r, "bar"); } else { p.visibility(false); }
            }
        }
        self.undo.retain(|_, u| u.alive());
        if !self.recovering_config && self.undo.is_empty() {
            self.assets.tick(&self.profile,&self.state,&self.services.fps.state);
        }
        if !self.smoke {
            if self.refresh_wallpapers() {
                for role in ["desk", "deskTop", "island", "cc"] {
                    self.send(role, "env", self.env(role));
                }
                self.send("island", "island:live", self.live());
            }
            if let Some(p) = self.panes.get("deskTop") {
                let pinned = list(&self.state["widgets"]).iter().any(|w| widget_on(&self.state, w, true));
                if !pinned
                    && p.ready
                    && p.hit["capture"] != true
                    && list(&p.hit["rects"]).is_empty()
                    && p.last_empty.elapsed() > Duration::from_secs(2)
                {
                    self.panes.remove("deskTop");
                    self.send("desk", "relay:folderSource", Value::Null);
                }
            }
            self.tick_services();
        }
    }
    pub fn hit(&mut self, role: &str, v: &Value) {
        if let Some(p) = self.panes.get_mut(role) {
            p.hit = v.clone();
            if !list(&v["rects"]).is_empty() || v["capture"] == true {
                p.last_empty = Instant::now();
            }
        }
    }
}
pub enum ExitAction { Quit, Restart { hidden: bool } }
pub fn run(profile: PathBuf, hidden: bool, smoke: bool, isolated: bool) -> Result<ExitAction, String> {
    native::initialize();
    fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let name = native::controller_title(&profile.canonicalize().map_err(|e| e.to_string())?);
    let lock = unsafe {
        windows_sys::Win32::System::Threading::CreateMutexW(
            std::ptr::null(),
            0,
            native::wide(&name).as_ptr(),
        )
    };
    if lock.is_null() {
        return Err(io::Error::last_os_error().to_string());
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let _instance = unsafe { OwnedHandle::from_raw_handle(lock) };
    if already_running {
        unsafe {
            let hw = FindWindowW(
                native::wide("XingXu.Rust.Window").as_ptr(),
                native::wide(&name).as_ptr(),
            );
            if !hw.is_null() {
                PostMessageW(hw, native::SHOW_CC, 0, 0);
            }
        }
        return Ok(ExitAction::Quit);
    }
    let controller =
        Window::new("control", &name, native::rect(0, 0, 1, 1)).map_err(|e| e.to_string())?;
    unsafe {
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(controller.0, 0);
    }
    let ds = native::displays();
    if ds.is_empty() {
        return Err("Windows 没有返回显示器".into());
    }
    let width = ds[0].dip(ds[0].work.right - ds[0].work.left);
    let legacy = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("XingXu");
    let file = profile.join("config.json");
    let existing = file.try_exists().map_err(|e| e.to_string())?;
    let (mut state, recovering_config) = if existing {
        config::read_startup(&profile, width)
    } else if !isolated && legacy.join("config.json").exists() {
        match config::copy_legacy(&profile, &legacy, width) {
            Ok(state) => Ok((state, false)),
            Err(err) if config::damaged(&err) => Ok((config::defaults(width), false)),
            Err(err) => Err(err),
        }
    } else {
        Ok((config::defaults(width), false))
    }
    .map_err(|e| e.to_string())?;
    if existing && !isolated && !recovering_config {
        if let Err(e) = config::repair_legacy(&profile, &legacy, &mut state) {
            native::warn(&format!("未能迁移旧版图片，已保留原配置。{e}"));
        }
    }
    let mut assets = crate::asset_cache::Cache::default();
    if !existing {
        assets.refresh(&profile, &mut state);
        config::save(&profile, &state).map_err(|e| e.to_string())?;
    }
    if !isolated && !recovering_config {
        crate::mailbox::migrate_legacy_secrets(&profile, &legacy, &state["island"]["mailboxes"]);
    }
    let mut roots = vec![
        profile.join("img"),
        profile.join("icons"),
        profile.join("tmp"),
        profile.join("tmp/clips"),
    ];
    if !isolated {
        roots.extend(["icons", "img"].map(|n| legacy.join(n)));
    }
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
    }
    let (tx, rx) = mpsc::channel();
    let bus = Bus {
        sender: tx,
        thread: unsafe { GetCurrentThreadId() },
    };
    let services = Services::new(&profile);
    let wall = services.wallpaper();
    let mut app = App {
        state,
        recovering_config,
        profile: profile.clone(),
        panes: HashMap::new(),
        ds,
        bus,
        next: 1,
        undo: HashMap::new(),
        assets,
        gesture: None,
        tab: String::new(),
        island_move: None,
        coach_offset: None,
        services,
        ctx: WebContext::new(Some(profile.join("WebView2"))),
        controller,
        smoke,
        report: HashMap::new(),
        errors: vec![],
        start: Instant::now(),
        quit: false,
        wall: Rc::new(RefCell::new(wall)),
        live_wallpapers: HashSet::new(),
        wall_checked: None,
        roots,
        last_tick: Instant::now(),
        last_pointer: native::cursor(),
        last_motion: Instant::now(),
        cc_page: "home".into(),
        coach: 0,
        island_access: IslandAccess::Normal,
        isolated,
        pause_reasons: 0,
        system_light: crate::taskbar::system_light(),
    };
    let icon = profile.join("tmp/xingxu.ico");
    config::atomic(&icon, include_bytes!("../assets/icon.ico")).map_err(|e| e.to_string())?;
    let _tray = if smoke {
        None
    } else {
        Some(
            native::Tray::new(app.controller.0, &icon, !isolated)
                .map_err(|e| format!("无法创建星叙托盘图标：{e}"))?,
        )
    };
    if !hidden || smoke {
        app.create("cc", "")?;
    }
    app.sync("")?;
    let mut interval = 0;
    let mut timer = 0;
    while !app.quit && !native::shutdown_requested() {
        let desired = if app.pause_reasons != 0 || !app.panes.keys().any(|k| k != "cc") {
            950
        } else if app.gesture.is_some() || app.island_move.is_some()
            || app.last_motion.elapsed() < Duration::from_millis(1400)
            || app.panes.values().any(|p|p.hit["capture"]==true) {
            32
        } else {
            72
        };
        if desired != interval {
            if timer != 0 {
                unsafe {
                    KillTimer(null_mut(), timer);
                }
            }
            interval = desired;
            timer = unsafe { SetTimer(null_mut(), 0, desired, None) };
        }
        let rc = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if rc <= 0 {
            break;
        }
        if msg.hwnd.is_null() {
            match msg.message {
                native::WAKE => {
                    while let Ok(e) = rx.try_recv() {
                        app.event(e);
                    }
                }
                native::SHOW_CC => app.create("cc", "")?,
                native::QUIT => app.quit = true,
                native::CLOSE_VIEW => {
                    app.panes.retain(|_, p| p.window.0 as usize != msg.wParam);
                    if !app.panes.contains_key("cc") {
                        app.services.fps.page = false;
                    }
                }
                native::CLIPBOARD_CHANGE => {
                    app.last_motion=Instant::now();
                    app.services.clips.changed(app.last_motion);
                }
                native::DISPLAY => {
                    let ds = native::displays();
                    if !ds.is_empty() {
                        if !app.isolated && app.state["on"]["tb"] == true &&
                            (msg.wParam != 0 || native::topology_changed(&app.ds, &ds)) {
                            app.services.taskbar.schedule_reapply(Instant::now());
                        }
                        app.ds = ds;
                        app.wall_checked = None;
                        app.system_light = crate::taskbar::system_light();
                        app.sync("")?;
                    }
                }
                native::TOGGLE => {
                    let old = app.state.clone();
                    match msg.wParam {
                        native::RESTORE_ISLAND => app.set_island_access(IslandAccess::Normal),
                        2 if app.island_access == IslandAccess::Hidden => app.set_island_access(IslandAccess::Normal),
                        2 | 3 | 6 | 7 => {
                            let k = match msg.wParam {
                                2 => "island",
                                3 => "widgets",
                                7 => "tbw",
                                _ => "tb",
                            };
                            app.state["on"][k] = json!(app.state["on"][k] != true);
                        }
                        8 => app.state["settings"]["auto"] = json!(app.state["settings"]["auto"] != true),
                        5 => {
                            if let Some(w) = app.state["widgets"]
                                .as_array_mut()
                                .and_then(|ws| ws.iter_mut().find(|w| w["type"] == "lyrics"))
                            {
                                w["lock"] = json!(w["lock"] != true)
                            }
                        }
                        _ => {}
                    }
                    app.update(old, "");
                }
                native::SLEEP => {
                    if msg.wParam == native::SUSPENDED && msg.lParam != 0 && app.pause_reasons & native::SUSPENDED == 0 {
                        app.services.computer_suspended();
                    }
                    let Some(paused) =
                        update_pause(&mut app.pause_reasons, msg.wParam, msg.lParam != 0)
                    else {
                        continue;
                    };
                    if paused {
                        app.services.suspend(&app.bus);
                        app.end_drag(false, None, None);
                        for (role, p) in &mut app.panes {
                            if role != "cc" {
                                p.visibility(false);
                            }
                        }
                    } else {
                        if !app.isolated && app.state["on"]["tb"] == true {
                            app.services.taskbar.schedule_reapply(Instant::now());
                        }
                        app.sync("")?;
                    }
                    app.broadcast("pause", &json!(paused));
                }
                WM_TIMER => {
                    if app.pause_reasons == 0 {
                        app.tick()
                    }
                }
                _ => {}
            }
        } else {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if smoke && (app.report.len() == 5 || app.start.elapsed() > Duration::from_secs(35)) {
            let ok = app.report.len() == 5 && app.errors.is_empty();
            let report = json!({"ok":ok,"webview2":wry::webview_version().unwrap_or_default(),"windows":app.report,"errors":app.errors,"displays":app.env("cc")["displays"]});
            config::atomic(&profile.join("smoke.json"), report.to_string().as_bytes())
                .map_err(|e| e.to_string())?;
            if !ok {
                return Err(format!(
                    "页面验证失败，详见 {}",
                    profile.join("smoke.json").display()
                ));
            }
            app.quit = true;
        }
    }
    unsafe {
        KillTimer(null_mut(), timer);
    }
    if native::restart_requested() {
        let visible = app.panes.get("cc").is_some_and(|p| unsafe {
            IsWindowVisible(p.window.0) != 0 && IsIconic(p.window.0) == 0
        });
        Ok(ExitAction::Restart { hidden: !visible })
    } else {
        Ok(ExitAction::Quit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lock_and_suspend_have_independent_lifetimes() {
        let mut reasons = 0;
        for (cause, active, transition) in [
            (native::LOCKED, true, Some(true)),
            (native::SUSPENDED, true, None),
            (native::SUSPENDED, false, None),
            (native::LOCKED, false, Some(false)),
            (native::LOCKED, false, None),
        ] {
            assert_eq!(update_pause(&mut reasons, cause, active), transition);
        }
    }
}
