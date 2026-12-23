//! Pane lifetime, WebView2 environment, native creation and fallback.
use super::{private_web, App, Event, Pane};
use crate::{
    assets,
    config::{self, list, string, ValueExt},
    native::Window,
};
use serde_json::{json, Value};
use std::{collections::HashSet, fs, time::{Duration, Instant}};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows::core::{Interface, HSTRING};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{ShowWindow, SW_HIDE},
};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

impl Pane {
    pub(super) fn update_memory_target(&mut self, interactive: bool) {
        if interactive {
            self.last_interaction = Instant::now();
        }
        let low = self.last_interaction.elapsed() >= Duration::from_secs(10);
        if low != self.memory_low { self.set_memory_target(low); }
    }
    pub(super) fn set_memory_target(&mut self,low:bool){
        self.memory_low=low;
        // Older runtimes may lack this hint. Scripts, timers and input stay active.
        unsafe {
            let Some(web)=&self.web else{return};
            if let Ok(view) = web
                .controller()
                .CoreWebView2()
                .and_then(|w| w.cast::<ICoreWebView2_19>())
            {
                let accepted = view.SetMemoryUsageTargetLevel(if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
                if accepted.is_err(){self.memory_low=!low;}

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
        if let Some(i)=&mut self.island{i.show(show);}
        if show {
            self.window.show(false)
        } else {
            unsafe {
                ShowWindow(self.window.0, SW_HIDE);
            }
        }
    }
    pub fn post(&self, method: &str, args: Vec<Value>) {
        let Some(web)=&self.web else{return};
        let mut args = Value::Array(args);
        assets::translate(&mut args, true, self.control);
        let Ok(payload) = serde_json::to_string(&(method, args)) else { return };
        let message = HSTRING::from(payload);
        unsafe {
            let _ = web
                .controller()
                .CoreWebView2()
                .and_then(|view| view.PostWebMessageAsJson(&message));
        }
    }
    pub fn scale(&self) -> f64 {
        self.scale
    }
    pub fn emit(&mut self, ch: &str, v: Value) {
        if let Some(b)=&mut self.bar {b.event(ch,v);return;}
        if let Some(i)=&mut self.island {i.event(ch,v);return;}
        if self.ready {
            self.post("emit", vec![json!(ch), v])
        } else {
            // Only replace state within a contiguous snapshot batch.
            let snapshot=|key:&str|matches!(key,"state"|"env"|"sys"|"media"|"lyrics"|"fps");
            if snapshot(ch) {
                if let Some((_,old))=self.queue.iter_mut().rev()
                    .take_while(|(name,_)|snapshot(name)).find(|(name,_)|name==ch) {
                    *old=v;
                    return
                }
            }
            self.queue.push((ch.into(), v))
        }
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        if self.hit["capture"] == true {
            return true;
        }
        let x = f64::from(x.saturating_sub(self.rect.left)) / self.scale;
        let y = f64::from(y.saturating_sub(self.rect.top)) / self.scale;
        list(&self.hit["rects"]).iter().any(|r| {
            let (a, b) = (r[0].num(0.), r[1].num(0.));
            x >= a && y >= b && x < a + r[2].num(0.) && y < b + r[3].num(0.)
        })
    }
}

// The shared WebView2 environment fixes its GPU policy on first use.
// D3D11/DirectComposition on the native island is independent of these flags.
pub(super) fn browser_args(state: &Value, native: bool) -> String {
    // Local UI pages do not use browser profile sync, casting or navigation predictions.
    // Limit V8's nursery, not the live heap needed by large widget configurations.
    let mut args = String::from(r#"--disable-features=msWebOOUI,msPdfOOUI,MediaRouter,OptimizationHints --no-first-run --disable-sync --process-per-site --renderer-process-limit=2 --disable-gpu-compositing --enable-low-end-device-mode --disable-rgba-4444-textures --js-flags="--optimize-for-size --max-semi-space-size=1""#);
    // Keep the accelerated WebGL path for liquid presets and compatibility mode.
    let liquid = state["preset"] == "liquid" || state["island"]["preset"] == "liquid"
        || list(&state["widgets"]).iter().any(|w| w["s"]["preset"] == "liquid");
    if native && !liquid {
        args.push_str(" --disable-gpu");
    }
    args
}

pub(super) fn native_bar_available(r: &RECT, smoke: bool, errors: &mut Vec<String>) -> bool {
    if r.right > r.left && r.bottom > r.top {
        return true;
    }
    if smoke {
        errors.push("bar: 未找到可用的任务栏区域，已跳过原生任务栏挂件创建".into());
    }
    false
}

impl App {
    /// Runs on the host thread after the native/WebView callback has returned.
    pub(crate) fn close_view(&mut self, hwnd: HWND) {
        if self.panes.get("cc").is_some_and(|p| p.window.0 == hwnd) {
            if let Some(pane)=self.panes.remove("cc"){
                self.services.extensions.close_preview(pane.serial);
            }
            self.cc_page.clear();
            self.services.fps.page = false;
            self.release_page_requests("cc");
            self.cc_closed = Some(Instant::now());
            if !self.panes.values().any(|p|p.web.is_some()){self.environment=None;self.ctx=None;}
            if self.coach != 0 { self.finish_coach(false); }
        } else {
            self.panes.retain(|_, p| p.window.0 != hwnd);
        }
    }
    pub(super) fn use_native(&self)->bool{
        let s=&self.state["island"];
        !self.native_failed && self.coach==0 && self.island_detail.is_none() &&
            s["renderer"]=="native" && matches!(string(&s["edge"]),"top"|"left"|"right") && matches!(string(&s["form"]),"notch"|"capsule")
    }
    pub(super) fn use_native_bar(&self)->bool{
        !self.bar_failed && self.state["settings"]["barRenderer"]!="webview"
    }
    pub(super) fn bar_failure(&mut self,error:&str){
        self.bar_failed=true;
        self.panes.remove("bar");
        let _=fs::write(self.profile.join("bar-renderer.log"),format!("Native bar unavailable: {error}"));
        if self.smoke{self.errors.push("native bar unavailable".into());}
    }
    pub(super) fn island_failure(&mut self,error:&str){
        self.native_failed=true;
        let _=fs::write(self.profile.join("island-renderer.log"),format!("Native island unavailable: {error}"));
        if self.smoke{self.errors.push("native island unavailable".into());}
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
        if role=="bar" && self.use_native_bar(){
            if !native_bar_available(&r, self.smoke, &mut self.errors) {
                return Ok(());
            }
            let result=(||->Result<Pane,String>{
                let win=Window::new("bar-native",&name,r).map_err(|e|e.to_string())?;
                let mut bar=crate::bar_native::Bar::new(win.0,r,scale).map_err(|e|e.to_string())?;
                bar.event("state",config::native_bar_view(&self.state));
                bar.event("env",self.env(role));
                bar.tick(true).map_err(|e|e.to_string())?;
                Ok(Pane{web:None,island:None,bar:Some(Box::new(bar)),window:win,serial,control:false,
                    hit:Value::Null,input_dirty:false,bar_reading:None,ready:false,queue:vec![],
                    rect:r,scale,last_empty:Instant::now(),grants:HashSet::new(),visible:false,
                    last_interaction:Instant::now(),memory_low:false})
            })();
            match result{
                Ok(p)=>{
                    self.panes.insert(role.into(),p);
                    self.ready(role,json!({"renderer":"native","gpu":true}));
                    return Ok(())
                }
                Err(e)=>self.bar_failure(&e)
            }
        }
        let win = Window::new(role, &name, r).map_err(|e| e.to_string())?;
        if role == "cc" && !self.isolated { crate::identity::taskbar_button(win.0); }
        if role=="island" && self.use_native() {
            let hz=self.disp(role).hz;
            let settings=config::view(&self.state,"island");
            match crate::island_native::Island::new(win.0,r,scale,hz,&settings["island"]){
                Ok(mut island)=>{
                    island.cache=self.profile.join("tmp");
                    self.panes.insert(role.into(),Pane{web:None,bar:None,island:Some(Box::new(island)),window:win,serial,control:false,
                        hit:Value::Null,input_dirty:true,bar_reading:None,ready:false,queue:vec![],
                        rect:r,scale,last_empty:Instant::now(),grants:HashSet::new(),visible:false,
                        last_interaction:Instant::now(),memory_low:false});
                    self.ready(role,json!({"renderer":"native","gpu":true}));
                    return Ok(());
                }
                Err(e)=>{
                    drop(win);
                    self.island_failure(&e.to_string());
                    return self.create(role,page);
                }
            }
        }
        let html = if role == "deskTop" { "desk" } else { role };
        // Both schemes are served locally by Wry. Group persistent views on the
        // original site and let the control renderer exit with its only window.
        let control = role == "cc";
        let origin = if control { assets::CC_ORIGIN } else { assets::ORIGIN };
        let mut url = url::Url::parse(&format!("{origin}/ui/{html}.html"))
            .map_err(|_| "窗口页面地址无效")?;
        url.query_pairs_mut()
            .append_pair("role", role)
            .append_pair("page", page);
        if role == "cc" && win.rounded_frame() {
            url.query_pairs_mut().append_pair("rounded", "1");
        }
        let url = url.to_string();
        let nav = url.clone();
        let mut boot = json!({"role":role,"state":config::view(&self.state,role),"env":self.env(role),"live":if role=="island"{self.live()}else{Value::Null},"smoke":self.smoke});
        if role=="weather-worker" {
            boot=json!({"role":role,"state":{},"env":{},"live":null,"smoke":false});
        }
        assets::translate(&mut boot, true, control);
        let script = include_str!("../../assets/bridge.js")
            .replace("__SOLAR__", include_str!("../../assets/ui/solar.js"))
            .replace(
                "__WEATHER__",
                &include_str!("../../assets/weather.js")
                    .replace("const {solarDay}=require('./ui/solar');", ""),
            )
            .replace("__BOOT__", &boot.to_string());
        let bus = self.bus.clone();
        let ipc_role = role.to_owned();
        let drop_bus = self.bus.clone();
        let drop_role = role.to_owned();
        let roots = self.roots.clone();
        let wall = self.wall.clone();
        let native = self.use_native();
        let private = !self.web_fallback;
        if private && self.isolated && self.private_web.is_none() && self.ctx.is_none() {
            self.private_web = private_web::Lease::acquire(&self.profile);
        }
        let context=self.ctx.get_or_insert_with(|| WebContext::new(Some(
            self.private_web.as_ref().map(|l| l.path.clone()).unwrap_or_else(|| self.profile.join("WebView2"))
        )));
        let builder = WebViewBuilder::new_with_web_context(context)
            .with_https_scheme(control)
            .with_incognito(private)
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
                    bus.send(Event::Ipc(ipc_role.clone(), serial, crate::vault::Secret(req.into_body())))
                }
            })
            .with_drag_drop_handler(move |e| {
                drop_bus.send(Event::Drop(drop_role.clone(), serial, e));
                true
            });
        // Only share the environment factory. Each pane owns its controller,
        // and closing the last controller releases the browser process.
        let builder = match self.environment.take() {
            Some(environment) => builder.with_environment(environment),
            // All panes use our local origin and reject external navigation. Let
            // WebView2 reuse the site's renderer without disabling site isolation.
            // Low-end mode may quantize translucent theme outlines to RGBA4444.
            // Keep full colour textures for the control center and desktop.
            None => builder.with_additional_browser_args(&browser_args(&self.state, native)),
        };
        // Navigate only after the runtime confirms InPrivate mode. Older runtimes
        // can silently ignore the controller option, so fall back to a dedicated UDF.
        let builder = if private { builder } else { builder.with_url(&url) };
        let result = builder.build(&win);
        if private {
            let accepted = result.as_ref().ok().and_then(private_web::private_pid)
                .and_then(|pid| match &mut self.private_web {
                    Some(lease) => lease.track(pid),
                    None => Some(()),
                });
            if accepted.is_none() {
                if self.panes.values().any(|p| p.web.is_some()) {
                    return Err("无法验证 WebView2 独立会话".into());
                }
                drop(result);
                drop(win);
                self.ctx = None;
                self.private_web = None;
                self.web_fallback = true;
                return self.create(role, page);
            }
        }
        let web = result.map_err(|e| format!("无法打开 {name}。请检查 Microsoft Edge WebView2 Runtime。\n{e}"))?;
        if private { web.load_url(&url).map_err(|e| e.to_string())?; }
        self.environment = Some(web.environment());
        if role == "cc" { self.cc_page = if page.is_empty() { "home".into() } else { page.into() }; }
        self.panes.insert(
            role.into(),
            Pane {
                control,
                web:Some(web),island:None,bar:None,
                window: win,
                serial,
                hit: Value::Null,
                input_dirty: true,
                bar_reading: None,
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
}
