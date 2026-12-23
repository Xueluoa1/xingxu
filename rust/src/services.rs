#[path = "music_state.rs"]
mod music_state;
mod native_weather;
mod weather_schedule;
#[path = "notice.rs"]
mod notice;
#[path = "periph.rs"]
mod periph;
use crate::{
    clipboard::Clips,
    config::{self, string},
    host::{App, Bus, Event},
    native,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{SystemInformation::*, Threading::GetSystemTimes},
    UI::WindowsAndMessaging::*,
};
fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
        .join(name)
}
pub fn fetch(url: &str) -> Option<Value> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || !matches!(
            u.host_str()?,
            "geocoding-api.open-meteo.com"
                | "api.open-meteo.com"
                | "www.nmc.cn"
                | "weather.cma.cn"
                | "wttr.in"
                | "lrclib.net"
                | "music.163.com"
        )
    {
        return None;
    }
    let out = Command::new(system("curl.exe"))
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--max-time",
            "8",
            "--max-filesize",
            "4194304",
            "--proto",
            "=https",
            "--user-agent",
            "XingXu/1.5 Rust",
            "--",
            url,
        ])
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).ok())
        .flatten()
}
pub(crate) fn track_key(media: &Value) -> String {
    if media.is_null() { return String::new() }
    format!("{}|{}", string(&media["title"]), string(&media["artist"]))
}

pub(crate) fn seek_target(media: &Value, sec: f64, key: &str) -> Option<f64> {
    let duration = media["dur"].as_f64()?;
    (sec.is_finite() && sec >= 0. && duration > 0. && key == track_key(media))
        .then(|| sec.min(duration))
}

#[test]
fn seek_checks_the_rendered_track_and_valid_time() {
    let m = json!({"title":"曲目","artist":"歌手","dur":90});
    let key = track_key(&m);
    assert_eq!(seek_target(&m,45.,&key),Some(45.));
    assert_eq!(seek_target(&m,91.,&key),Some(90.));
    for invalid in [-1.,f64::NAN] {assert_eq!(seek_target(&m,invalid,&key),None)}
    assert_eq!(seek_target(&m,5.,""),None);
    assert_eq!(seek_target(&json!({"title":"下一首","artist":"歌手","dur":90}),5.,&key),None);
    assert_eq!(seek_target(&json!({"dur":0}),5.,"|"),None);
}

pub struct WeatherRequest {
    pub role: String,
    pub serial: u64,
    pub token: u64,
    pub listeners: Vec<(String, u64, u64)>,
    started: Instant,
}
struct CoverRequest {
    url:String,
    listeners:Vec<(String,u64,u64)>,
    started:Instant,
}
pub struct Services {
    pub extensions:crate::widgets::Runtime,
    pub mail: crate::mailbox::Mail,
    pub media: Value,
    pub lyrics: Value,
    pub weather: Value,
    pub peripherals: Value,
    pub notice: Value,
    notices: notice::Queue,
    pub audio: Value,
    audio_stop: Option<std::sync::mpsc::Sender<()>>,
    audio_epoch: u64,
    clock: music_state::Clock,
    cover: Option<(String,Value)>,
    cover_request: Option<CoverRequest>,
    lyric_search: music_state::Lyrics,
    lyric_epoch: Arc<AtomicU64>,
    pub clips: Clips,
    pub pending: HashMap<String, WeatherRequest>,
    pub fps: crate::fps::Fps,
    pub taskbar: crate::taskbar::Taskbar,
    proc: Option<Child>,
    generation: u64,
    retry: Option<Instant>,
    net: Option<crate::system::Network>,
    cpu: Option<(u64, u64)>,
    pub profile: PathBuf,
    monitor: periph::Monitor,
    pub net_jobs: usize,
    pub last_full: bool,
    pub(crate) foreground: Option<RECT>,
    pub(crate) active_window: HWND,
}
impl Services {
    pub(crate) fn hold_native_notice(&mut self,reading:bool){
        if self.notice.is_null(){return}
        let id=self.notice["id"].clone();
        self.notices.hold(&mut self.notice,&id,reading,config::now());
    }
    pub fn new(p: &Path) -> Self {
        Self {
            extensions:Default::default(),
            fps: crate::fps::Fps::new(p.join("fps")),
            taskbar: crate::taskbar::Taskbar::new(p),
            media: Value::Null,
            lyrics: json!({"lrc":"","tr":"","src":"","total":0,"searching":false}),
            weather: json!({}),
            peripherals: json!({"devices":[],"threshold":20,"installed":false,"online":false,"collecting":false,"canCollect":false}),
            notice: Value::Null,
            notices: Default::default(),
            audio: Value::Null,
            audio_stop: None,
            audio_epoch: 0,
            clock: Default::default(),
            cover:None,
            cover_request:None,
            lyric_search: Default::default(),
            lyric_epoch: Default::default(),
            clips: Clips::new(p.join("tmp/clips")),
            mail: crate::mailbox::Mail::new(p),
            pending: HashMap::new(),
            proc: None,
            generation: 0,
            retry: None,
            cpu: None,
            net: None,
            profile: p.into(),
            monitor: periph::Monitor::new(p),
            net_jobs: 0,
            last_full: false,
            foreground: None,
            active_window: std::ptr::null_mut(),
        }
    }
    pub(crate) fn discard_extension(&mut self,k:&str){
        self.notices.discard_kind(&mut self.notice,k);
    }
    pub fn suspend(&mut self, bus: &Bus) {
        self.extensions.suspend();
        self.mail.stop();
        self.sync_media(false, bus);
        self.clips.listen(None);
        self.clips.clear();
        self.fps.stop();
        self.notices.clear(&mut self.notice);
        self.sync_audio(false, bus);
        self.monitor.suspend();
    }
    pub fn computer_suspended(&mut self) {
        self.monitor.computer_suspended();
    }
    pub fn finish_otp_copy(&mut self, id: u64) -> bool {
        self.notices
            .finish_copy(&mut self.notice, id, config::now())
    }
    fn sync_audio(&mut self, enabled: bool, bus: &Bus) {
        if enabled == self.audio_stop.is_some() {
            return;
        }
        self.audio_epoch += 1;
        self.audio = Value::Null;
        if enabled {
            let (tx, rx) = std::sync::mpsc::channel();
            self.audio_stop = Some(tx);
            let bus = bus.clone();
            let epoch = self.audio_epoch;
            std::thread::spawn(move || crate::system::watch_audio(bus, epoch, rx));
        } else {
            self.audio_stop.take();
        }
    }
    pub fn bind_lyrics(&mut self, text: &str) {
        self.lyric_search.bind(text);
        self.lyric_epoch
            .store(self.lyric_search.epoch, Ordering::Release);
        self.lyrics = self.lyric_search.payload();
    }
    pub fn next_lyrics(&mut self) -> usize {
        let count = self.lyric_search.next();
        self.lyrics = self.lyric_search.payload();
        count
    }
    pub fn wallpaper(&self) -> Option<PathBuf> {
        unsafe {
            let mut buf = vec![0u16; 32768];
            if SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                buf.as_mut_ptr().cast(),
                0,
            ) == 0
            {
                return None;
            }
            let p = PathBuf::from(String::from_utf16_lossy(
                &buf[..buf.iter().position(|c| *c == 0)?],
            ));
            p.is_file().then_some(p)
        }
    }
    pub fn is_full(&self, r: RECT) -> bool {
        self.foreground.is_some_and(|b| b.left <= r.left && b.top <= r.top
            && b.right >= r.right && b.bottom >= r.bottom)
    }
    fn sync_media(&mut self, want: bool, bus: &Bus) {
        if !want {
            if let Some(mut p) = self.proc.take() {
                let _ = p.kill();
                let _ = p.wait();
                self.generation += 1;
            }
            self.retry = None;
            if !self.media.is_null() {
                bus.send(Event::Service(
                    "media-line".into(),
                    json!([self.generation, {"media":null}]),
                ));
            }
            return;
        }
        if self
            .proc
            .as_mut()
            .is_some_and(|p| p.try_wait().ok().flatten().is_some())
        {
            self.proc = None;
            self.retry = Some(Instant::now());
        }
        if self.proc.is_some()
            || self
                .retry
                .is_some_and(|t| t.elapsed() < Duration::from_secs(8))
        {
            return;
        }
        self.retry = Some(Instant::now());
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        if let Ok(mut p) = Command::new(exe)
            .args(["--media-worker", "--profile"])
            .arg(&self.profile)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            self.generation += 1;
            let epoch = self.generation;
            let Some(out) = p.stdout.take() else {
                let _ = p.kill();
                let _ = p.wait();
                return;
            };
            let b = bus.clone();
            self.proc = Some(p);
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        b.send(Event::Service("media-line".into(), json!([epoch, v])));
                    }
                }
                b.send(Event::Service(
                    "media-line".into(),
                    json!([epoch,{"media":null}]),
                ));
            });
        }
    }
    pub fn media_cmd(&mut self, s: &str) -> bool {
        let message = json!({"cmd":s,"track":self.track(),"app":self.media.get("app")});
        if let Some(stdin) = self.proc.as_mut().and_then(|p| p.stdin.as_mut()) {
            if writeln!(stdin, "{message}").is_ok() {
                return self.clock.command(s, &mut self.media, config::now());
            }
        }
        false
    }
    pub fn track(&self) -> String {
        track_key(&self.media)
    }
    pub fn lyric_path(&self) -> PathBuf {
        let mut id = URL_SAFE_NO_PAD.encode(self.track());
        id.truncate(120);
        self.profile.join("lyrics").join(format!("{id}.lrc"))
    }
    fn sys(&mut self, disk:bool, network:bool) -> Value {
        unsafe {
            let (mut idle, mut kernel, mut user) =
                (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            let ticks = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
            let (i, t) = (ticks(idle), ticks(kernel) + ticks(user));
            let cpu = self.cpu.replace((i, t)).map_or(0, |(old, all)| {
                100u64.saturating_sub(100u64.saturating_mul(i.saturating_sub(old)) / t.saturating_sub(all).max(1))
            });
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of_val(&m) as u32;
            GlobalMemoryStatusEx(&mut m);
            let (mut avail, mut total, mut free) = (0, 0, 0);
            if disk { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                native::wide("C:\\").as_ptr(),
                &mut avail,
                &mut total,
                &mut free,
            );
            }
            let rates = if network {
                self.net.get_or_insert_with(Default::default).rates()
            } else {
                self.net = None;
                (0., 0.)
            };
            json!({"cpu":cpu,"mem":m.dwMemoryLoad,"disk":if total==0{0}else{100u64.saturating_mul(total.saturating_sub(free))/total},"down":rates.0,"up":rates.1})
        }
    }
}
impl Drop for Services {
    fn drop(&mut self) {
        if let Some(mut c) = self.proc.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
impl App {
    pub(crate) fn release_page_requests(&mut self, role: &str) {
        self.expire_weather(false);
        for job in self.services.pending.values_mut() {
            job.listeners.retain(|(r,_,_)| r != role);
        }
        self.expire_cover();
        if let Some(job) = self.services.cover_request.as_mut() {
            job.listeners.retain(|(r,_,_)| r != role);
        }
    }
    pub fn request_cover(&mut self,role:&str,owner:u64,id:u64,url:&str){
        if url.is_empty() || self.services.media["thumbUrl"]!=url {
            self.reply(role,owner,id,Value::Null);return;
        }
        if let Some((_,color))=self.services.cover.as_ref().filter(|(cached,_)|cached==url){
            self.reply(role,owner,id,color.clone());return;
        }
        self.expire_cover();
        let waiter=(role.to_owned(),owner,id);
        if let Some(job)=&mut self.services.cover_request {
            if job.listeners.len()<32{job.listeners.push(waiter);}else{self.reply(role,owner,id,Value::Null);}
            return;
        }
        let Some(p) = self.panes.get(role).filter(|p| p.serial == owner) else { return };
        self.services.cover_request=Some(CoverRequest{url:url.into(),listeners:vec![waiter],started:Instant::now()});
        p.post("sampleCover",vec![json!(url)]);
    }
    pub fn finish_cover(&mut self,role:&str,owner:u64,url:&str,color:&Value){
        let Some(job)=self.services.cover_request.as_ref()else{return};
        if job.url!=url || !job.listeners.first().is_some_and(|(r,s,_)|r==role&&*s==owner){return;}
        let color=color.as_str().filter(|s|s.len()==7&&s.starts_with('#')&&s[1..].bytes().all(|b|b.is_ascii_hexdigit())).map_or(Value::Null,|s|json!(s));
        let Some(job)=self.services.cover_request.take() else {return};
        self.services.cover=Some((job.url,color.clone()));
        for (r,s,id) in job.listeners{self.reply(&r,s,id,color.clone());}
    }
    fn expire_cover(&mut self){
        let Some(job)=self.services.cover_request.as_mut()else{return};
        if self.services.media["thumbUrl"]!=job.url{
            let Some(expired)=self.services.cover_request.take() else {return};
            for (r,s,id) in expired.listeners{self.reply(&r,s,id,Value::Null);}
            return;
        }
        let Some((role,serial,_))=job.listeners.first() else{return};
        if job.started.elapsed()<Duration::from_secs(5) && self.panes.get(role).is_some_and(|p|p.serial==*serial){return;}
        let (role,serial,id)=job.listeners.remove(0);
        job.listeners.retain(|(r,s,_)|self.panes.get(r).is_some_and(|p|p.serial==*s));
        if let Some((next,_,_))=job.listeners.first(){
            job.started=Instant::now();
            if let Some(p)=self.panes.get(next) { p.post("sampleCover",vec![json!(job.url)]); }
        }else{self.services.cover_request=None;}
        self.reply(&role,serial,id,Value::Null);
    }
    pub(crate) fn island_full(&self) -> bool {
        self.state["island"]["fullscreen"] != "show"
            && self.services.is_full(self.disp_rect("island"))
    }
    pub fn device_action(&mut self, reason: &str) -> String {
        if !self.panes.contains_key("island") {
            return "外设联动未启动".into();
        }
        if self.isolated {
            self.services
                .monitor
                .use_isolated_directory(self.profile.join("DeviceBatteryViewer"));
        }
        let online = !self.isolated && crate::system::device_message("probe");
        let (result, events) = self.services.monitor.scan(reason, online);
        if self.services.peripherals != self.services.monitor.state {
            self.services.peripherals = self.services.monitor.state.clone();
            self.send("island", "island:live", self.live());
            self.send("cc", "island:status", self.mailbox_status());
        }
        for event in events {
            let low = (event["kind"] == "low").then(|| string(&event["device"]["id"]).to_owned());
            if self.push_notice(event, 4000) {
                if let Some(id) = low {
                    self.services.monitor.acknowledged(&id);
                }
            }
        }
        result
    }
    pub fn push_notice(&mut self, card: Value, ms: u64) -> bool {
        if !self.panes.contains_key("island") || self.coach != 0 || self.pause_reasons != 0
            || self.island_access == crate::native::IslandAccess::Hidden {
            return false;
        }
        let cfg = &self.state["island"];
        let enabled = match string(&card["kind"]) {
            "track" => cfg["music"] == true && cfg["trackAlerts"] == true,
            "clipboard" => cfg["clipboardEnabled"] == true && cfg["clipboardAlerts"] == true,
            "osd" => cfg["osdAlerts"] == true,
            "otp" => cfg["otpAlerts"] == true,
            "timer" => cfg["timerAlerts"] == true,
            k if crate::widgets::known(k)=>crate::widgets::alerts(&self.state,k),
            _ => cfg["alerts"] == true,
        };
        if !enabled {
            return false;
        }
        let full = self.island_full();
        if !self
            .services
            .notices
            .push(&mut self.services.notice, card, ms, config::now(), full)
        {
            return false;
        }
        if let Some(p) = self.panes.get_mut("island") {
            p.visibility(true);
        }
        self.send("island", "island:live", self.live());
        true
    }
    pub fn notice_action(&mut self, cmd: &str, arg: &Value) {
        let full = cmd == "notice-open" && self.island_full();
        let svc = &mut self.services;
        match cmd {
            "notice-hover" => svc.notices.hold(
                &mut svc.notice,
                &arg["id"],
                arg["hold"] == true,
                config::now(),
            ),
            "notice-open" if &svc.notice["id"] == arg && !arg.is_null() => {
                svc.notices.advance(
                    &mut svc.notice,
                    config::now(),
                    full,
                    &self.state["island"],
                    true,
                );
                self.send("island", "island:live", self.live());
            }
            "panel-closed" => svc.notices.panel = false,
            _ => {}
        }
    }
    pub fn media_action(&mut self, cmd: &str) {
        if self.services.media_cmd(cmd) {
            self.broadcast("media", &self.services.media.clone());
        }
    }
    fn speaker_notice(&mut self, s: &Value, ms: u64) {
        self.push_notice(json!({"kind":"osd","control":"speaker","label":if s["muted"]==true{"扬声器已静音"}else{"系统音量"},"muted":s["muted"],"pct":s["pct"]}),ms);
    }
    pub fn volume_action(&mut self, cmd: &str, step: i64) -> Value {
        let v = crate::system::volume(cmd, step).unwrap_or(Value::Null);
        if !v.is_null() && cmd != "volume-read" {
            self.services.audio["speaker"] = v.clone();
            self.speaker_notice(&v, 1500);
            self.send("island", "island:live", self.live());
        }
        v
    }
    fn clipboard_notice(&mut self, ok: bool, detail: String) {
        if self.tab == "clipboard" && ok {
            self.send("island", "island:clips", self.services.clips.snapshot());
        } else if self.state["island"]["clipboardAlerts"] == true {
            self.push_notice(json!({"kind":"clipboard","ok":ok,"detail":detail}), 1600);
        }
    }
    pub(crate) fn capture_clipboard_event(&mut self) {
        if let Some((ok, detail)) = self.services.clips.capture_event(Instant::now()) {
            self.clipboard_notice(ok, detail);
        }
    }
    pub(crate) fn refresh_visibility(&mut self) {
        if self.pause_reasons != 0 { return; }
        if self.coach != 0 && self.island_full() { self.finish_coach(false); }
        let mut visibility = vec![];
        for (role, p) in &self.panes {
            if role == "cc" || role=="weather-worker" {
                continue;
            }
            let full = self.services.is_full(self.disp_rect(role));
            let show = if role == "island" {
                self.island_access != crate::native::IslandAccess::Hidden && (!full
                    || self.state["island"]["fullscreen"] != "hide"
                    || !self.services.notice.is_null()
                    || self.services.notices.panel)
            } else {
                (role != "bar" || p.rect.right > p.rect.left) &&
                    (!full || self.state["settings"]["fullpause"] != true)
            };
            if role == "island" && self.services.last_full != full {
                self.services.last_full = full;
                visibility.push((role.clone(), show, true));
            } else if p.is_shown() != show {
                visibility.push((role.clone(), show, false));
            }
        }
        let visibility_changed=!visibility.is_empty();
        for (role, show, live) in visibility {
            let Some(p) = self.panes.get_mut(&role) else { continue };
            p.visibility(show);
            if live {
                let v = self.live();
                self.send(&role, "island:live", v);
            }
        }
        if visibility_changed{self.sync_extensions();}
    }
    pub(crate) fn update_readings(&mut self, sample: bool) {
        let island=self.panes.get_mut("island").filter(|p|p.is_shown())
            .is_some_and(|p|p.island.as_mut().is_none_or(|i|i.second(sample)));
        if !sample { return; }
        let wants=|role:&str|self.panes.get(role).is_some_and(|p|p.is_shown()) && self.subscribed(role,"sys");
        let desk=wants("desk")||wants("deskTop");
        if !desk && !island && !wants("bar") {self.services.net=None;return}
        let web_island=island && self.panes["island"].web.is_some();
        let items=&self.state["sysItems"];
        let sys=self.services.sys(web_island || (desk && items["disk"]!=false),
                                  island || (desk && items["net"]!=false));
        self.send_readings(&sys,island);
    }
    pub fn tick_services(&mut self) {
        self.expire_cover();
        self.expire_weather(false);
        if !self.isolated {
            self.services.taskbar.sync(&self.state);
        }
        let active = !self.panes.is_empty();
        let show_island = self.panes.contains_key("island");
        self.services.sync_audio(
            show_island && self.state["island"]["osdAlerts"] == true,
            &self.bus,
        );
        let want_media = self.panes.keys().any(|role|self.subscribed(role,"media"));
        self.services.sync_media(want_media, &self.bus);
        let auth = self.services.fps.poll_auth(&self.bus);
        let paused = self.state["settings"]["fullpause"] == true && self.services.is_full(self.disp_rect("desk"));
        let changed = self.services.fps.tick(&self.state, &self.bus, paused, !self.isolated);
        if auth || changed {
            self.broadcast("fps", &self.services.fps.snapshot(false));
            if self.services.fps.page { self.send("cc", "fps", self.services.fps.snapshot(true)); }
        }

        if self.services.clips.polling_fallback() {
            if let Some(detail) = self.services.clips.capture(
                self.controller.0, show_island && self.state["island"]["clipboardEnabled"] == true,
            ) {
                self.clipboard_notice(true, detail);
            }
        }
        if show_island {
            self.device_action("observe");
        } else if self.services.peripherals["installed"] == true {
            self.services.monitor.stop();
            self.services.peripherals = self.services.monitor.state.clone();
        }
        let full = show_island && self.island_full();
        if !show_island {
            self.services.notices.clear(&mut self.services.notice);
        } else if self.services.notices.advance(
            &mut self.services.notice,
            config::now(),
            full,
            &self.state["island"],
            false,
        ) {
            self.send("island", "island:live", self.live());
        }
        if self.state["island"]["timer"]["end"]
            .as_u64()
            .is_some_and(|t| t <= config::now())
        {
            let old = self.state.clone();
            if self.state["island"]["timerAlerts"] == true {
                self.push_notice(
                    json!({"kind":"timer","minutes":self.state["island"]["timer"]["minutes"]}),
                    4000,
                );
            }
            self.state["island"]["timer"] = Value::Null;
            self.update(old, "");
        }
        self.refresh_visibility();
        if active && !self.smoke && self.pause_reasons==0 { self.schedule_weather(); }
    }
    pub fn weather_request(&mut self, city: &str, src: &str, request: Option<(&str, u64, u64)>) {
        if city.len() > 200 || city.is_empty() {
            if let Some((role, serial, id)) = request {
                self.reply(role, serial, id, Value::Null)
            }
            return;
        }
        self.expire_weather(false);
        let listener = request.map(|(r, s, i)| (r.to_owned(), s, i));
        if let Some(job) = self.services.pending.get_mut(city) {
            job.listeners.extend(listener);
            return;
        }
        let name = request.map(|r| r.0.to_owned()).or_else(|| {
            ["cc", "desk", "island", "bar", "deskTop"]
                .iter()
                .find(|r| self.panes.get(**r).is_some_and(|p|p.web.is_some() && p.ready))
                .map(|r| r.to_string())
        });
        // A native-only desktop never creates a WebView just to parse weather.
        if name.is_none() && !self.smoke && self.services.net_jobs<10 &&
            self.panes.values().any(|p|p.island.is_some()||p.bar.is_some()){
            self.next+=1;
            let token=self.next;
            let bus=self.bus.clone();
            let (q,source)=(city.to_owned(),src.to_owned());
            if std::thread::Builder::new().name("native-weather".into()).spawn(move||{
                let result=native_weather::load(&source,&q);
                bus.send(Event::Service("native-weather".into(),json!([token,q,source,result])));
            }).is_ok(){
                self.services.net_jobs+=1;
                self.services.pending.insert(city.into(),WeatherRequest{role:"native-weather".into(),serial:0,token,
                    listeners:listener.into_iter().collect(),started:Instant::now()});
                return
            }
        }
        if let Some(role) = name {
            let Some(p) = self.panes.get(&role) else { return };
            self.next += 1;
            let token = self.next;
            self.services.pending.insert(
                city.into(),
                WeatherRequest {
                    role: role.clone(),
                    serial: p.serial,
                    token,
                    listeners: listener.into_iter().collect(),
                    started: Instant::now(),
                },
            );
            if role!="weather-worker" {
                p.post("weather", vec![json!(src), json!(city), json!(token)]);
            }
        }
    }
    pub fn expire_weather(&mut self, all: bool) {
        let mut listeners = vec![];
        self.services.pending.retain(|_, job| {
            let keep = !all
                && job.started.elapsed() < Duration::from_secs(45)
                && (job.role=="native-weather"||self.panes.get(&job.role).is_some_and(|p| p.serial==job.serial));
            if !keep {
                listeners.append(&mut job.listeners)
            }
            keep
        });
        if !self.services.pending.values().any(|job|job.role=="weather-worker") {
            self.panes.remove("weather-worker");
        }
        for (r, s, id) in listeners {
            self.reply(&r, s, id, Value::Null);
        }
    }
    pub fn service_event(&mut self, ch: &str, v: Value) {
        if ch=="native-weather"{
            self.services.net_jobs=self.services.net_jobs.saturating_sub(1);
            let city=string(&v[1]);
            if self.services.pending.get(city).is_some_and(|job|job.role=="native-weather"&&v[0]==job.token){
                let job=self.services.pending.remove(city).unwrap();
                let data=if self.state["settings"]["wxSrc"]==v[2]&&v[3]["q"]==city{v[3].clone()}else{Value::Null};
                if !data.is_null(){
                    self.services.weather[city]=data.clone();
                    self.broadcast("weather",&data);
                }
                for (r,s,id) in job.listeners{self.reply(&r,s,id,data.clone());}
            }
            return
        }
        if ch=="extensions" { self.extension_event(v);return; }
        if ch.starts_with("mail:") {
            self.mail_event(ch, &v);
            return;
        }
        match ch {
            "island-audio"
                if v[0] == self.services.audio_epoch && self.services.audio_stop.is_some() =>
            {
                let next = &v[1];
                let old = std::mem::replace(&mut self.services.audio, next.clone());
                if next["speaker"] != old["speaker"] {
                    if next["speaker"].is_object() && old["speaker"].is_object() {
                        self.speaker_notice(&next["speaker"], 1800);
                    }
                    self.send("island", "island:live", self.live());
                }
                for (key, label) in [
                    ("mic", "麦克风静音"),
                    ("caps", "大写锁定"),
                    ("num", "数字锁定"),
                ] {
                    if next[key].is_boolean() && old[key].is_boolean() && next[key] != old[key] {
                        self.push_notice(json!({"kind":"osd","control":key,"label":label,"muted":next[key],"value":if next[key]==true{"已开启"}else{"已关闭"}}),1600);
                    }
                }
            }
            "media-line" if v[0] == self.services.generation => {
                let data = &v[1];
                if data.get("media").is_none() {
                    return;
                }
                let old = self.services.track();
                let mut m = data["media"].clone();
                if !m.is_null() {
                    m["thumbUrl"] = m["thumb"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .and_then(|s| url::Url::from_file_path(s).ok())
                        .map_or(Value::Null, |u| {
                            json!(format!(
                                "{u}?track={}",
                                URL_SAFE_NO_PAD.encode(format!(
                                    "{}|{}|{}",
                                    string(&m["title"]),
                                    string(&m["artist"]),
                                    string(&m["app"])
                                ))
                            ))
                        });
                }
                self.services.clock.apply(&mut m, config::now());
                if music_state::same_idle_media(&self.services.media, &m) {
                    return;
                }
                self.services.media = m.clone();
                self.broadcast("media", &m);
                let key = self.services.track();
                if key != old {
                    let local = (!key.is_empty())
                        .then(|| fs::read_to_string(self.services.lyric_path()).ok())
                        .flatten();
                    self.services.lyric_search.start(key.clone(), local);
                    let epoch = self.services.lyric_search.epoch;
                    self.services.lyric_epoch.store(epoch, Ordering::Release);
                    self.services.lyrics = self.services.lyric_search.payload();
                    self.broadcast("lyrics", &self.services.lyrics.clone());
                    if !key.is_empty() {
                        self.push_notice(json!({"kind":"track","title":m["title"],"artist":m["artist"],"cover":m["thumbUrl"]}),3200);
                    }
                    if self.services.lyric_search.searching {
                        let token = self.services.lyric_epoch.clone();
                        let b = self.bus.clone();
                        std::thread::spawn(move || {
                            let found = music_state::search(
                                string(&m["title"]),
                                string(&m["artist"]),
                                |u| {
                                    if token.load(Ordering::Acquire) == epoch {
                                        fetch(u)
                                    } else {
                                        None
                                    }
                                },
                                |first| {
                                    b.send(Event::Service(
                                        "lyrics-found".into(),
                                        json!([epoch, first, false]),
                                    ))
                                },
                            );
                            b.send(Event::Service(
                                "lyrics-found".into(),
                                json!([epoch, found, true]),
                            ));
                        });
                    }
                }
            }
            "lyrics-found" => {
                if let (Some(epoch), Some(entries)) = (v[0].as_u64(), v[1].as_array()) {
                    if self
                        .services
                        .lyric_search
                        .update(epoch, entries, v[2] == true)
                    {
                        self.services.lyrics = self.services.lyric_search.payload();
                        self.broadcast("lyrics", &self.services.lyrics.clone());
                    }
                }
            }
            "fps-disconnect" => {
                if let Some(g) = v.as_u64() {
                    self.services.fps.disconnected(g);
                }
                self.send("cc", "fps", self.services.fps.snapshot(true));
            }
            "fps" => {
                self.services.fps.batch(&v);
                let f = self.services.fps.snapshot(false);
                self.broadcast("fps", &f);
                if self.services.fps.page {
                    self.send("cc", "fps", self.services.fps.snapshot(true));
                }
            }
            "net-done" => self.services.net_jobs = self.services.net_jobs.saturating_sub(1),
            _ => {}
        }
    }
}
