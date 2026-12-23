use crate::{
    config::{self, list, string, ValueExt},
    edit::{self, Undo},
    host::{App, Event, Gesture},
    native, services,
};
use serde_json::{json, Value};
use std::{fs, path::Path, time::Instant};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::ReleaseCapture, WindowsAndMessaging::*};

impl App {
    pub fn command(&mut self, role: &str, owner: u64, id: u64, cmd: &str, args: &Value) {
        let (a, b, c) = (&args[0], &args[1], &args[2]);
        let Some(hwnd) = self.panes.get(role).filter(|p| p.serial == owner).map(|p| p.window.0) else { return };
        if role=="weather-worker" && !matches!(cmd,"weatherJson"|"weatherResult"){return}
        if cmd == "island" && role == "cc" && matches!(string(a),"mail-bind"|"mail-test"|"mail-toggle"|"mail-remove") {
            self.mail_command(owner,id,string(a),b);
            return;
        }
        if cmd=="extension" {
            if self.queue_extension(role,owner,id,string(a),string(b),c){return}
            let result=self.extension_command(role,string(a),string(b),c);
            self.reply(role,owner,id,result);
            return;
        }
        let desktop = matches!(role, "desk" | "deskTop" | "cc");
        match cmd {
            "islandOffset" if role == "island" => {
                self.move_island(string(a), b);
                return;
            }
            "coverSeed" => {self.request_cover(role,owner,id,string(a));return;}
            "coverSampled" => {self.finish_cover(role,owner,string(a),b);return;}
            "hit" => {
                self.hit(role, a);
                return;
            }
            "win" if role == "cc" => {
                unsafe {
                    if a == "min" {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    } else if a == "close" {
                        self.close_view(hwnd);
                    }
                }
                return;
            }
            "move" if role == "cc" => {
                unsafe {
                    ReleaseCapture();
                    PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
                return;
            }
            "quit" if role == "cc" => {
                self.quit = true;
                return;
            }
            "openUrl" if matches!(role,"desk"|"deskTop") && a=="https://open-meteo.com/" => {
                native::open("https://open-meteo.com/");
                return;
            }
            "openUrl" if role == "cc" => {
                if let Ok(u) = url::Url::parse(string(a)) {
                    if u.scheme() == "https" {
                        native::open(u.as_str());
                    }
                }
                return;
            }
            "media" => {
                if matches!(string(a), "play" | "prev" | "next") {
                    self.media_action(string(a));
                }
                return;
            }
            "seek" => {
                if let Some(sec) = a.as_f64().and_then(|n| services::seek_target(&self.services.media, n, string(b))) {
                    self.media_action(&format!("seek:{sec:.3}"));
                }
                return;
            }
            "focusTodos" if role == "bar" => {
                if self.island_access == native::IslandAccess::Normal
                    && self.panes.get("island").is_some_and(|p| p.is_shown()) {
                    self.send("island", "relay:focusTodos", Value::Null);
                } else {
                    let _ = self.create("cc", "todos");
                }
                return;
            }
            "send" => {
                let to = string(a);
                let ch = string(b);
                if ch == "previewStyle" {
                    if role=="cc" {
                        let roles:&[&str]=match string(&c["key"]).split('.').next() {
                            Some("w"|"ly")=>&["desk","deskTop"],
                            Some("t"|"tbOff")=>&["bar"],
                            Some("island")=>&["island"],
                            _=>&[],
                        };
                        for r in roles {self.send(r,"relay:previewStyle",c.clone())}
                    }
                    return;
                }
                if to == "main" {
                    if ch == "cc" {
                        let _ = self.create("cc", string(c));
                    }
                    if role == "deskTop" && ch == "focusFolder" {
                        if let Some(p) = self.panes.get(role) { p.window.focus(true); }
                    }
                    return;
                }
                if to == "deskTop" && matches!(ch, "folderExpand" | "crop") && desktop {
                    let widget = if ch == "crop" { c } else { &c["id"] };
                    if !list(&self.state["widgets"])
                        .iter()
                        .any(|w| w["id"] == *widget && w["vis"] != false)
                    {
                        return;
                    }
                    let _ = self.create("deskTop", "");
                }
                if matches!(ch, "shelfStart" | "shelfEnd") {
                    return;
                }
                let event = format!("relay:{ch}");
                for (name, p) in &mut self.panes {
                    if name != role
                        && (to == "all"
                            || name == to
                            || (to == "desks" && name.starts_with("desk")))
                    {
                        p.emit(&event, c.clone());
                    }
                }
                return;
            }
            "islandDrag" if role == "island" => {
                let chosen: Vec<String> = list(a)
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|p| {
                        config::local(p).is_some_and(|p| p.exists())
                            && (list(&self.state["island"]["shelf"])
                                .iter()
                                .any(|i| i["p"] == *p)
                                || (self.tab == "clipboard" && self.services.clips.owns(p)))
                    })
                    .take(24)
                    .map(str::to_owned)
                    .collect();
                if !chosen.is_empty()
                    && self.gesture.is_none()
                    && native::down(native::primary_button())
                {
                    let Some(p) = self.panes.get(role) else { return };
                    let origin = (
                        p.rect.left.saturating_add((b.num(0.) * p.scale()) as i32),
                        p.rect.top.saturating_add((c.num(0.) * p.scale()) as i32),
                    );
                    self.next += 1;
                    self.gesture = Some(Gesture {
                        token: self.next,
                        owner,
                        request: id,
                        chosen,
                        origin,
                        started: false,
                        at: Instant::now(),
                        internal: None,
                        done: false,
                        target_widget: None,
                    });
                    return;
                }
                self.reply(
                    role,
                    owner,
                    id,
                    json!({"ok":!chosen.is_empty(),"started":false}),
                );
                return;
            }
            "islandRelease" if role == "island" => {
                if self.gesture.as_ref().is_some_and(|g| !g.started)
                    && (a == true || !native::down(native::primary_button()))
                {
                    self.end_drag(false, None, None);
                }
                return;
            }
            "shelfReceipt" if role.starts_with("desk") => {
                let Some(g) = self.gesture.as_mut().filter(|g| a == g.token && g.started) else {
                    return;
                };
                let Some(w) = list(&self.state["widgets"]).iter().find(|w| w["id"] == *b) else {
                    return;
                };
                if !matches!(
                    string(&w["type"]),
                    "launch" | "organizer" | "photo" | "folder"
                ) {
                    return;
                }
                if c.is_null() {
                    g.internal = Some(role.into());
                    g.target_widget = b.as_str().map(str::to_owned);
                    return;
                }
                if !g.done
                    || g.internal.as_deref() != Some(role)
                    || g.target_widget.as_deref() != b.as_str()
                {
                    return;
                }
                let accepted = list(c)
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|p| {
                        w["link"]["p"] == *p || list(&w["items"]).iter().any(|i| i["p"] == *p)
                    })
                    .map(str::to_owned)
                    .collect();
                self.end_drag(true, Some(accepted), None);
                return;
            }
            "importCfg" | "exportCfg" if role=="cc" => {
                self.start_backup(owner,id,cmd=="exportCfg",a==true);
                return;
            }
            "weatherRefresh" => {
                let city = if string(a).is_empty() {
                    string(&self.state["settings"]["city"])
                } else {
                    string(a)
                }
                .trim()
                .to_owned();
                if !city.is_empty() {
                    let src = string(&self.state["settings"]["wxSrc"]).to_owned();
                    self.weather_request(&city, &src, Some((role, owner, id)));
                    return;
                }
            }
            "weatherJson" => {
                if self.services.net_jobs < 10 {
                    self.services.net_jobs += 1;
                    let bus = self.bus.clone();
                    let role = role.to_string();
                    let url = string(a).to_owned();
                    std::thread::spawn(move || {
                        let v = services::fetch(&url).unwrap_or(Value::Null);
                        bus.send(Event::Reply(role, owner, id, v));
                        bus.send(Event::Service("net-done".into(), Value::Null));
                    });
                    return;
                }
            }
            "weatherResult" => {
                if self
                    .services
                    .pending
                    .get(string(b))
                    .is_some_and(|job| job.role == role && job.serial == owner && *c == job.token)
                {
                    if let Some(job) = self.services.pending.remove(string(b)) {
                        let v = &args[3];
                        let valid =
                            self.state["settings"]["wxSrc"] == *a && v.is_object() && v["q"] == *b;
                        if valid {
                            self.services.weather[string(b)] = v.clone();
                            self.broadcast("weather", v);
                        }
                        if role=="weather-worker" { self.expire_weather(false); }
                        for (r, s, id) in job.listeners {
                            self.reply(&r, s, id, if valid { v.clone() } else { Value::Null });
                        }
                    }
                }
                return;
            }
            _ => {}
        }
        let read_only=matches!(cmd,"syncState"|"saveImage"|"pickFolderContent"|"pickLink"|"iconFor"|"open"|"reveal"|
            "lyricBind"|"lyricNext"|"fpsAction"|"ccPage"|"tbHeal"|"weatherJson");
        let old = if read_only {Value::Null} else {self.state.clone()};
        let mut except = "";
        let mut new_undo = None;
        let mut redeemed = None;
        let value = match cmd {
            "toggleLyrics" if role == "bar" => {
                if let Some(w) = self.state["widgets"].as_array_mut().and_then(|items|items.iter_mut().find(|w|w["type"]=="lyrics")) {
                    let show = !(w["vis"] == true && old["on"]["dlyric"] == true && old["on"]["widgets"] == true);
                    w["vis"] = json!(show);
                    self.state["on"]["dlyric"] = json!(true);
                    if show { self.state["on"]["widgets"] = json!(true); }
                    json!(true)
                } else {
                    let _=self.create("cc","widgets");
                    self.send("cc","relay:feedback",json!("请先添加桌面歌词插件"));
                    json!(false)
                }
            }
            "syncState" if desktop => {
                self.send(role,"state",config::view(&self.state,role));
                return;
            }
            "setState" if desktop => {
                let merged = if c.is_object() {
                    config::merge(c, a, &self.state)
                } else {
                    a.clone()
                };
                let reconciled = merged != *a;
                if let Ok(mut s) = config::migrate(merged, self.width()) {
                    let mut previous=std::collections::HashMap::new();
                    for w in list(&self.state["widgets"]) {
                        if let Some(k)=w["id"].as_str(){previous.entry(k).or_insert(w);}
                    }
                    for w in s["widgets"].as_array_mut().into_iter().flatten() {
                        if let Some(prev)=w["id"].as_str().and_then(|k|previous.get(k)) {
                            w["x"] = prev["x"].clone();
                            w["y"] = prev["y"].clone();
                        }
                    }
                    s["extensions"]=self.state["extensions"].clone();
                    s["island"] = self.state["island"].clone();
                    s["on"]["island"] = self.state["on"]["island"].clone();
                    if role == "cc" && b == true {
                        for k in ["preset", "bg", "ac"] {
                            s["island"][k] = Value::Null;
                        }
                    }
                    self.state = s;
                    if !reconciled {
                        except = role;
                    }
                    json!(true)
                } else {
                    self.send(role, "state", config::view(&self.state, role));
                    json!(false)
                }
            }
            "setWidgetGeometry"
                if role.starts_with("desk") && self.state["settings"]["lockAll"] != true =>
            {
                if let Some(w) = self.state["widgets"]
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .find(|w| w["id"] == a["id"] && w["lock"] != true)
                {
                    if a["x"].is_number() && a["y"].is_number() {
                        w["x"] = a["x"].clone();
                        w["y"] = a["y"].clone();
                    } else if a["w"].num(0.) >= 80. && a["h"].num(0.) >= 70. {
                        w["w"] = a["w"].clone();
                        w["h"] = a["h"].clone();
                    }
                }
                Value::Null
            }
            "islandConfig" if role == "cc" => {
                let k = string(a);
                if k == "enabled" {
                    self.state["on"]["island"] = json!(b == true);
                } else if k == "reset" {
                    let mut i = config::defaults(self.width())["island"].clone();
                    for k in ["shelf", "customStickers", "mailboxes"] {
                        i[k] = self.state["island"][k].clone();
                    }
                    self.state["island"] = i;
                    self.state["on"]["island"] = json!(true);
                } else if !crate::widgets::alert_key(k) && self.state["island"].get(k).is_some()
                    && !matches!(k, "timer" | "shelf" | "mailboxes" | "customStickers")
                {
                    let mut s = self.state.clone();
                    s["island"][k] = b.clone();
                    if let Ok(s) = config::migrate(s, self.width()) {
                        self.state = s;
                    }
                }
                json!(true)
            }
            "island" if matches!(role, "island" | "cc") => self.island_action(role, string(a), b),
            "remove" => {
                let removed = if role == "cc" && a == "history" && b.get("id").is_some() {
                    let mut rows = Vec::new();
                    if let Err(e) = self.services.fps.take_history(&b["id"], &mut rows) {
                        self.send("cc", "relay:feedback", json!(format!("删除帧率记录失败：{e}")));
                    }
                    self.send("cc", "fps", self.services.fps.snapshot(true));
                    self.assets.changed();
                    Undo::history(owner, rows)
                } else {
                    Undo::remove(&mut self.state, role, owner, string(a), b)
                };
                if let Some(u) = removed {
                    self.next += 1;
                    new_undo = Some((self.next, u));
                    json!(self.next)
                } else {
                    json!(false)
                }
            }
            "undo" => {
                let k = a.as_u64().unwrap_or(0);
                if let Some(u) = self.undo.get(&k).filter(|u| u.valid(owner)) {
                    match u.restore(&mut self.state, &self.services.fps) {
                        Ok(restored) => {
                            if restored { redeemed = Some(k); }
                            if self.services.fps.page { self.send("cc", "fps", self.services.fps.snapshot(true)); }
                            json!(restored)
                        }
                        Err(e) => {
                            self.send(role, "relay:feedback", json!(format!("恢复记录失败：{e}")));
                            json!(false)
                        }
                    }
                } else {
                    json!(false)
                }
            }
            "saveImage" if desktop => {
                config::save_image(&self.profile, string(a)).map_or(json!(""), |s| {
                    self.assets.protect(&s);
                    json!(s)
                })
            }
            "pickFolderContent"
                if role == "deskTop"
                    && a.is_string()
                    && self.panes.get(role).is_some_and(|p| p.hit["folder"] == *a)
                    && matches!(string(b), "cover" | "files") =>
            {
                let paths = native::pick(hwnd, false, b == "files", string(b));
                let mut result = vec![];
                for p in paths {
                    if b == "cover" {
                        if let Some(s) = self.import_image(&p) {
                            result.push(s);
                        }
                    } else {
                        result.push(p.to_string_lossy().into_owned());
                    }
                }
                json!(result)
            }
            "pickLink" if desktop => json!(native::pick(hwnd, false, false, "files")),
            "iconFor" if config::local(string(a)).is_some() => {
                let entry = self.assets.entry(&self.profile, string(a));
                if b == true {
                    entry
                } else {
                    entry["icon"].clone()
                }
            }
            "open" | "reveal" => self.open_target(role, string(a), cmd == "reveal"),
            "resetCfg" if role == "cc" => {
                self.state = config::defaults(self.width());
                json!(true)
            }
            "lyricBind"
                if role == "cc"
                    && !self.services.track().is_empty()
                    && !string(a).trim().is_empty()
                    && string(a).len() < 2 * 1024 * 1024 =>
            {
                let ok = config::atomic(&self.services.lyric_path(), string(a).as_bytes()).is_ok();
                if ok {
                    self.services.bind_lyrics(string(a));
                    self.broadcast("lyrics", &self.services.lyrics.clone());
                }
                json!(ok)
            }
            "lyricNext" => {
                let count=self.services.next_lyrics();
                self.broadcast("lyrics",&self.services.lyrics.clone());
                json!(count)
            }
            "fpsAction" if role == "cc" => match string(a) {
                "detail" => self.services.fps.detail(string(b)).unwrap_or(Value::Null),
                cmd => {
                    match cmd {
                        "check" => self.services.fps.check(),
                        "end" => self.services.fps.end(),
                        "retry" => self.services.fps.retry_history(),
                        "grant" | "helper" if !self.isolated => self.services.fps.request(cmd=="grant"),
                        "grant" | "helper" => self.services.fps.state["error"]=json!("独立测试配置已关闭系统权限变更"),
                        "stop" => self.services.fps.close_helper(),
                        _ => {}
                    }
                    self.send("cc", "fps", self.services.fps.snapshot(true));
                    json!(true)
                }
            },
            "ccPage" if role == "cc" => {
                self.cc_page=string(a).to_owned();
                if self.subscribed(role,"media") {
                    self.send(role,"media",self.services.media.clone());
                    self.send(role,"lyrics",self.services.lyrics.clone());
                }
                self.services.fps.page = a == "fps";
                if self.services.fps.page {
                    self.send("cc", "fps", self.services.fps.snapshot(true));
                }
                Value::Null
            }
            "tbHeal" if role == "cc" => {
                self.services.taskbar.invalidate();
                Value::Null
            }
            _ => json!(false),
        };
        let replacing = cmd=="resetCfg" && role=="cc" && value==true;
        if replacing{crate::widgets::reset_consent(&mut self.state);}
        if !read_only && !self.commit(old, except, replacing) {
            self.reply(role, owner, id, json!(false));
            return;
        }
        if replacing {
            self.undo.clear();
            self.services.mail.finish_import(&self.state["island"]["mailboxes"]);
        }
        if let Some((key, u)) = new_undo { self.undo.insert(key, u); }
        if let Some(key) = redeemed { self.undo.remove(&key); }
        self.reply(role, owner, id, value);
    }
    fn import_image(&mut self, p: &Path) -> Option<String> {
        use base64::Engine;
        let ext = p.extension()?.to_str()?.to_lowercase();
        let mime = if matches!(ext.as_str(), "jpg" | "jpeg") {
            "jpeg"
        } else {
            &ext
        };
        if p.metadata().ok()?.len() > 24 * 1024 * 1024 {
            return None;
        }
        let b = fs::read(p).ok()?;
        config::save_image(
            &self.profile,
            &format!(
                "data:image/{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(b)
            ),
        )
        .ok().inspect(|url| self.assets.protect(url))
    }
    fn island_action(&mut self, role: &str, cmd: &str, arg: &Value) -> Value {
        let island = role == "island";
        let Some(pane) = self.panes.get(role) else { return json!(false) };
        match cmd {
            "status" if role == "cc" => return self.mailbox_status(),
            "status" => return self.services.peripherals.clone(),
            "copy-translation" if island=>{
                let tr=self.services.extensions.translation(&self.state);
                return json!(self.services.clips.copy_private(self.controller.0,string(&tr["text"])));
            }
            "copy-code" if island => return json!(self.copy_mail_code(arg)),
            "clips-clear" if !island || self.tab == "clipboard" => {
                let r = self.services.clips.clear_system(self.controller.0);
                self.send("island", "island:clips", self.services.clips.snapshot());
                return json!(r);
            }
            "clips-list" if island && self.tab == "clipboard" => {
                return self.services.clips.snapshot()
            }
            "clips-copy" if island && self.tab == "clipboard" => {
                return self.services.clips.copy(self.controller.0, arg)
            }
            "clips-remove" if island && self.tab == "clipboard" => {
                let r = self.services.clips.remove(arg);
                self.send("island", "island:clips", self.services.clips.snapshot());
                return json!(r);
            }
            "panel-tab" if island => self.tab = string(arg).into(),
            "refresh" | "monitor" | "panel" => return json!(self.device_action(cmd)),
            "extension-read"|"extension-open" if island => {
                if self.services.notice["id"]==*arg && !arg.is_null(){
                    let card=self.services.notice.clone();
                    if card["kind"]=="bilibili"{self.queue_extension("island",0,0,"bilibili",if cmd=="extension-read"{"read"}else{"open"},&card["messageId"]);}
                    if card["kind"]=="notify" && cmd=="extension-open" {
                        self.extension_command("island","notify","open",&card["aumid"]);
                    }
                    self.notice_action("notice-open",arg);
                    self.notice_action("panel-closed",&Value::Null);
                }
            }
            "notice-hover" | "notice-open" if island => self.notice_action(cmd,arg),
            "panel-closed" if island => {
                self.tab.clear();self.notice_action(cmd,arg);
                if self.island_detail.take().is_some(){let _=self.sync("");}
            },
            "focus" if island => pane.window.focus(arg == true),
            "shelf-add" if island => {
                let paths = list(arg)
                    .iter()
                    .filter(|v| pane.grants.contains(&config::key(string(v))))
                    .cloned()
                    .collect::<Vec<_>>();
                return edit::add(&mut self.state, &paths);
            }
            "shelf-auto-remove" if island && arg.is_boolean() => {
                self.state["island"]["shelfAutoRemove"] = arg.clone()
            }
            "open" if island => return self.open_target(role, string(arg), false),
            "menu" if island => {
                let settings = &self.state["island"];
                let action = match native::island_menu(
                    pane.window.0,
                    arg.is_string(),
                    string(&settings["form"]),
                    string(&settings["style"]),
                ) {
                    native::IslandAction::Appearance(key, value) => {
                        // The common commit path persists and broadcasts this change.
                        self.state["island"][key] = json!(value);
                        return json!(key);
                    }
                    native::IslandAction::Command(action) => action,
                };
                match action {
                    "hide" => self.set_island_access(native::IslandAccess::Hidden),
                    "click-through" => self.set_island_access(native::IslandAccess::ClickThrough),
                    _ => {}
                }
                return json!(action);
            }
            "compact"
                if island
                    && matches!(
                        string(arg),
                        "fps" | "system" | "battery" | "music" | "weather"
                    ) =>
            {
                if let Some(v) = self.state["island"]["contents"].as_array_mut() {
                    if !v.contains(arg) {
                        v.push(arg.clone());
                    }
                }
                self.state["island"]["compact"] = arg.clone();
            }
            "todo-add" if (island || role == "cc") && !string(arg).trim().is_empty() => {
                let Some(todos) = self.state["todos"].as_array_mut() else { return json!(false) };
                todos.insert(0,json!({"id":format!("t{}-{}",config::now(),self.next),"t":string(arg).trim().chars().take(256).collect::<String>(),"d":false}));
                self.next += 1;
            }
            "todo-toggle" if island || role == "cc" => {
                let Some(id) = arg["id"].as_str().filter(|v| !v.is_empty()) else { return json!(false) };
                let Some(done) = arg["done"].as_bool() else { return json!(false) };
                if let Some(row) = self.state["todos"].as_array_mut().and_then(|items| items.iter_mut().find(|t|t["id"]==id)) {
                    row["d"] = json!(done);
                } else {
                    self.send(role,"state",config::view(&self.state,role));
                    return json!(false);
                }
            }
            "timer" if island => {
                if let Some(n) = arg.as_u64().filter(|n| *n <= 1440) {
                    self.state["island"]["timer"] = if n == 0 {
                        Value::Null
                    } else {
                        json!({"minutes":n,"end":config::now()+n*60000})
                    }
                }
            }
            "timer-toggle" if island => {
                let t = &mut self.state["island"]["timer"];
                if let Some(end) = t["end"].as_u64() {
                    *t = json!({"minutes":t["minutes"],"left":end.saturating_sub(config::now()).div_ceil(1000)});
                } else if let Some(left) = t["left"].as_u64() {
                    *t = json!({"minutes":t["minutes"],"end":config::now()+left*1000});
                }
            }
            "coach-start" if !island => return json!(self.start_coach()),
            "coach-step" if island => return json!(match arg.as_u64() {
                Some(step @ (1 | 2 | 4)) => self.advance_coach(step),
                _ => false,
            }),
            "coach-skip" => return json!(self.finish_coach(false)),
            "sticker-import" if !island => {
                let files = native::pick(pane.window.0, false, true, "sticker");
                if files.is_empty() { return json!(""); }
                let (mut count, mut failed) = (0, 0);
                for p in &files {
                    if list(&self.state["island"]["customStickers"]).len() >= 16 {
                        break;
                    }
                    match crate::sticker::import(&self.profile, p) {
                        Ok(item) => {
                            let Some(items) = self.state["island"]["customStickers"].as_array_mut() else { return json!("贴纸列表无效") };
                            items.push(item.clone());
                            self.assets.protect(string(&item["src"]));
                            self.state["island"]["sticker"] = item["id"].clone();
                            count += 1;
                        }
                        Err(_) => failed += 1,
                    }
                }
                let mut message = format!("已导入 {count} 张");
                if failed > 0 { message.push_str(&format!(" · 已跳过 {failed} 张无效或超过 12 MB 的图片")); }
                if count + failed < files.len() { message.push_str(" · 最多保留 16 张"); }
                return json!(message);
            }
            "sticker-remove" if !island => {
                if let Some(items) = self.state["island"]["customStickers"].as_array_mut() {
                    items.retain(|x| x["id"] != *arg);
                }
                if self.state["island"]["sticker"] == *arg {
                    self.state["island"]["sticker"] = json!("none");
                }
            }
            "volume-read" | "volume-mute" | "volume-step" if island => {
                return self.volume_action(cmd, arg.as_i64().unwrap_or(0))
            }
            _ => return json!(false),
        }
        json!(true)
    }
    fn open_target(&self, role: &str, p: &str, reveal: bool) -> Value {
        if role == "bar" {
            return json!(false);
        }
        if !reveal
            && role != "island"
            && matches!(
                p,
                "shell:MyComputerFolder"
                    | "shell:RecycleBinFolder"
                    | "shell:Downloads"
                    | "ms-settings:"
                    | "ms-screenclip:"
                    | "calc"
                    | "control"
            )
        {
            return json!(native::open(p));
        }
        if !config::known(&self.state, p) || config::local(p).is_none_or(|p| !p.exists()) {
            return json!("目标文件已移动或不存在");
        }
        if reveal {
            return json!(native::reveal(p));
        }
        json!(native::open(p))
    }
}
