use crate::config::{self, list, string};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

fn safe(p: &Path, dir: bool) -> bool {
    config::local(&p.to_string_lossy()).is_some()
        && p.ancestors().enumerate().all(|(i, path)| {
            fs::symlink_metadata(path).is_ok_and(|m| {
                m.file_attributes() & 0x400 == 0
                    && if i > 0 || dir {
                        m.is_dir()
                    } else {
                        m.is_file()
                    }
            })
        })
}
fn read(p: &Path) -> Result<Option<Value>, ()> {
    if !p.try_exists().map_err(|_| ())? {
        return Ok(None);
    }
    if !safe(p, false) || p.metadata().map_err(|_| ())?.len() > 1024 * 1024 {
        return Err(());
    }
    let s = fs::read_to_string(p).map_err(|_| ())?;
    serde_json::from_str(s.trim_start_matches('\u{feff}'))
        .map(Some)
        .map_err(|_| ())
}
fn value<'a>(row: &'a Value, keys: &[&str]) -> &'a Value {
    keys.iter()
        .find_map(|k| row.get(k).filter(|v| !v.is_null()))
        .unwrap_or(&Value::Null)
}
fn limited(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}
fn presence_hint(r: &Value) -> &'static str {
    let status = string(&r["status"]).trim().to_ascii_lowercase();
    let error = string(&r["error"]).trim();
    if r["sleeping"] == true
        || matches!(
            status.as_str(),
            "sleeping" | "asleep" | "休眠" | "休眠中" | "睡眠中"
        )
        || r["stale"] == true
            && (matches!(error, "休眠" | "休眠中" | "睡眠中")
                || error.starts_with("外设正在休眠（"))
    {
        "sleeping"
    } else if r["connected"] == false
        || r["online"] == false
        || matches!(
            status.as_str(),
            "disconnected" | "offline" | "已断开" | "未连接" | "离线"
        )
    {
        "disconnected"
    } else {
        ""
    }
}
fn parse(data: &Value, cfg: &Value) -> Option<Value> {
    let rows = value(data, &["devices", "readings"]).as_array()?;
    let mut devices = vec![];
    let mut seen = HashSet::new();
    for r in rows.iter().take(256) {
        let id = limited(string(value(r, &["id", "key", "device_id"])), 120);
        if id.is_empty()
            || r["hidden"] == true
            || list(&cfg["hidden_devices"]).iter().any(|v| v == &id)
            || !seen.insert(id.clone())
        {
            continue;
        }
        let name = [
            &cfg["custom_models"][&id],
            &cfg["device_names"][&id],
            &r["name"],
            &r["title"],
        ]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|s| !s.is_empty())
        .unwrap_or(&id);
        let hint = [
            "type",
            "device_type",
            "title",
            "detail",
            "subtitle",
            "connection",
            "transport",
        ]
        .iter()
        .map(|k| string(&r[k]))
        .chain([name, &id])
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
        let has = |words: &[&str]| words.iter().any(|v| hint.contains(v));
        let kind = match string(&r["kind"]) {
            k @ ("mouse" | "keyboard" | "headset" | "gamepad") => k,
            "other" => "device",
            _ if has(&["手柄", "gamepad", "xinput", "controller"]) => "gamepad",
            _ if r["is_headset"] == true || has(&["耳机", "耳麦", "headset"]) => "headset",
            _ if has(&["键盘", "keyboard"]) => "keyboard",
            _ if has(&["鼠标", "mouse", "harpe", "razer viper"]) => "mouse",
            _ => "device",
        };
        let connection = match string(&r["connection"]) {
            c @ ("2.4G" | "BT" | "XInput" | "HID") => c,
            _ if has(&["xinput"]) => "XInput",
            _ if has(&["bluetooth", "蓝牙"])
                || hint
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|s| s == "bt") =>
            {
                "BT"
            }
            _ if has(&["2.4", "接收器", "receiver", "无线", "dongle"]) => "2.4G",
            _ => "HID",
        };
        let pct = value(
            r,
            &["percent", "percentage", "battery_percent", "level", "pct"],
        )
        .as_f64()
        .filter(|v| (0.0..=100.0).contains(v))
        .map(|v| v.round() as i64);
        let status = string(&r["status"]).to_lowercase();
        let ts = value(r, &["updated_at", "last_seen"]);
        let at = if let Some(n) = ts.as_f64() {
            json!(if n < 1e11 { n * 1000. } else { n })
        } else {
            ts.clone()
        };
        let presence = presence_hint(r);
        devices.push(json!({"id":id,"name":limited(name,120),"type":kind,"connection":connection,"pct":pct,
            "label":limited(string(value(r,&["level_label","label"])),24),"at":at,
            "charging":r["charging"]==true||r["is_charging"]==true||status=="charging"||status.contains("充电中"),
            "full":r["full"]==true||r["is_full"]==true||status=="full"||status.contains("充满")||status.contains("已满"),
            "presence":presence, "stale":r["stale"]==true||!presence.is_empty()}));
    }
    let threshold = value(data, &["notify_threshold", "threshold"])
        .as_f64()
        .or_else(|| cfg["notify_threshold"].as_f64())
        .unwrap_or(20.)
        .clamp(0., 100.);
    Some(json!({"devices":devices,"threshold":threshold}))
}

fn registry(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let key = crate::native::wide(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeviceBatteryViewer",
    );
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            crate::native::wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        ) != 0
        {
            return None;
        }
    }
    String::from_utf16(&buf[..buf.iter().position(|v| *v == 0)?]).ok()
}
fn program(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".exe")
        && !["unins", "卸载"].iter().any(|v| n.contains(v))
        && [
            "无线外设电量监视器",
            "devicebatteryviewer",
            "ai-periph-monitor",
            "devicebatterytray",
        ]
        .iter()
        .any(|v| n.starts_with(v))
}
fn uninstall_exe(s: &str) -> Option<&str> {
    let s = s.trim();
    if let Some(s) = s.strip_prefix('"') {
        return s.split_once('"').map(|v| v.0);
    }
    let idx = s
        .as_bytes()
        .windows(4)
        .position(|w| w.eq_ignore_ascii_case(b".exe"))?;
    Some(&s[..idx + 4])
}
fn python(dir: &Path, registered: Option<&Path>) -> Option<PathBuf> {
    let mut paths = vec![];
    for root in [Some(dir), dir.parent()].into_iter().flatten() {
        for env in [".venv", "venv", ".build-venv"] {
            paths.push(root.join(env).join("Scripts/pythonw.exe"));
        }
    }
    if let Some(venv) = std::env::var_os("VIRTUAL_ENV") {
        paths.push(PathBuf::from(venv).join("Scripts/pythonw.exe"));
    }
    paths.push(dir.join("pythonw.exe"));
    paths.extend(
        registered
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("pythonw.exe"))
            })
            .map(Path::to_owned),
    );
    if let Some(path) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&path).map(|p| p.join("pythonw.exe")));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        for root in [
            Some(local.join("Programs/Python")),
            Some(local.join("Python")),
            std::env::var_os("ProgramFiles").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(entries) = root.read_dir() {
                paths.extend(
                    entries
                        .flatten()
                        .filter(|p| {
                            p.file_name()
                                .to_string_lossy()
                                .to_lowercase()
                                .starts_with("python")
                        })
                        .map(|p| p.path().join("pythonw.exe")),
                );
            }
        }
    }
    paths.into_iter().find(|p| safe(p, false))
}
#[derive(Clone)]
struct Entry {
    exe: PathBuf,
    script: Option<PathBuf>,
    dir: PathBuf,
}
impl Entry {
    fn start(&self, mode: &str) -> std::io::Result<Child> {
        if !safe(&self.exe, false) || self.script.as_ref().is_some_and(|p| !safe(p, false)) {
            return Err(std::io::Error::other("监视器入口已更改"));
        }
        let mut cmd = Command::new(&self.exe);
        if let Some(script) = &self.script {
            cmd.arg(script);
        }
        cmd.arg(mode)
            .current_dir(&self.dir)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
}
fn discover(dir: &Path, recorded: Option<&str>, isolated: bool) -> Option<Entry> {
    if let Some(p) = recorded
        .and_then(config::local)
        .filter(|p| !isolated || p.parent() == Some(dir))
    {
        if p.file_name().is_some_and(|n| program(&n.to_string_lossy())) && safe(&p, false) {
            return Some(Entry {
                dir: p.parent()?.to_owned(),
                exe: p,
                script: None,
            });
        }
    }
    let uninstall = (!isolated)
        .then(|| registry("UninstallString"))
        .flatten()
        .unwrap_or_default();
    let installed_exe = uninstall_exe(&uninstall).and_then(config::local);
    let mut roots = vec![dir.to_owned()];
    if !isolated {
        roots.extend(
            registry("InstallLocation")
                .as_deref()
                .and_then(config::local),
        );
    }
    if let Some(p) = &installed_exe {
        if !p
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("pythonw.exe"))
        {
            roots.extend(p.parent().map(Path::to_owned));
        }
    }
    for root in roots.into_iter().filter(|p| safe(p, true)) {
        let mut files = vec![];
        if let Some(rec) = recorded
            .and_then(config::local)
            .filter(|p| p.parent() == Some(root.as_path()))
        {
            files.push(rec);
        }
        if let Ok(entries) = root.read_dir() {
            let mut names: Vec<_> = entries
                .flatten()
                .filter(|p| program(&p.file_name().to_string_lossy()))
                .map(|p| p.path())
                .collect();
            names.sort_by(|a, b| b.cmp(a));
            files.extend(names);
        }
        files.push(root.join("launcher_main.py"));
        for p in files.into_iter().filter(|p| safe(p, false)) {
            let name = p.file_name()?.to_string_lossy();
            if program(&name)
                || installed_exe.as_ref() == Some(&p)
                    && uninstall.trim_end().ends_with("--uninstall")
                    && !name.to_lowercase().contains("unins")
            {
                return Some(Entry {
                    exe: p,
                    script: None,
                    dir: root,
                });
            }
            if name.eq_ignore_ascii_case("launcher_main.py") {
                if let Some(exe) = python(&root, installed_exe.as_deref()) {
                    return Some(Entry {
                        exe,
                        script: Some(p),
                        dir: root,
                    });
                }
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Presence {
    Active,
    Unknown,
    Sleeping,
    Disconnected,
}
struct Seen {
    presence: Presence,
    absent_since: Option<Instant>,
}
pub struct Monitor {
    pub state: Value,
    dir: PathBuf,
    cycle: PathBuf,
    low: HashSet<String>,
    devices: HashMap<String, Seen>,
    observed: Option<u64>,
    isolated: bool,
    key: Option<Value>,
    entry: Option<Entry>,
    run: Option<(Child, Instant, Option<Value>)>,
    last_start: Option<Instant>,
    last_tray: Option<Instant>,
    last_scan: Option<Instant>,
    discovery: Option<Instant>,
    error: String,
}
fn idle() -> Value {
    json!({"installed":false,"online":false,"canCollect":false,"collecting":false,"devices":[],"threshold":20})
}
impl Monitor {
    pub fn new(profile: &Path) -> Self {
        let cycle = profile.join("island-low.json");
        let low = read(&cycle)
            .ok()
            .flatten()
            .as_ref()
            .map(|v| {
                list(v)
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| s.len() <= 480)
                    .take(256)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("Programs/DeviceBatteryViewer");
        Self {
            state: idle(),
            dir,
            cycle,
            low,
            devices: HashMap::new(),
            observed: None,
            isolated: false,
            key: None,
            entry: None,
            run: None,
            last_start: None,
            last_tray: None,
            last_scan: None,
            discovery: None,
            error: String::new(),
        }
    }
    pub fn use_isolated_directory(&mut self, dir: PathBuf) {
        self.isolated = true;
        self.dir = dir;
    }
    fn cancel(&mut self) {
        if let Some((mut child, _, _)) = self.run.take() {
            if child.try_wait().ok().flatten().is_none() {
                let exe = PathBuf::from(
                    std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
                )
                .join("System32/taskkill.exe");
                let _ = Command::new(exe)
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .creation_flags(0x08000000)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
    pub fn stop(&mut self) {
        self.cancel();
        self.state = idle();
        self.devices.clear();
        self.observed = None;
        self.key = None;
        self.entry = None;
        self.error.clear();
        self.discovery = None;
        self.last_scan = None;
    }
    pub fn suspend(&mut self) {
        self.cancel();
    }
    pub fn computer_suspended(&mut self) {
        for seen in self
            .devices
            .values_mut()
            .filter(|s| s.presence == Presence::Active)
        {
            seen.presence = Presence::Sleeping;
        }
    }
    fn save_cycle(&self) {
        if let Ok(bytes) = serde_json::to_vec(&self.low.iter().take(256).collect::<Vec<_>>()) {
            let _ = config::atomic(&self.cycle, &bytes);
        }
    }
    pub fn acknowledged(&mut self, id: &str) {
        if self.low.insert(id.to_owned()) {
            self.save_cycle();
        }
    }
    fn compare(&mut self, data: &Value, sample: u64, now: Instant) -> Vec<Value> {
        let mut events = vec![];
        let first = self.observed.is_none();
        if self.observed.replace(sample) == Some(sample) {
            return events;
        }
        let current: HashSet<_> = list(&data["devices"])
            .iter()
            .map(|d| string(&d["id"]))
            .collect();
        // A partial enumeration can temporarily omit an active device. Require
        // distinct snapshots and a sustained absence before treating it as unplugged.
        self.devices.retain(|id, seen| {
            if current.contains(id.as_str()) {
                seen.absent_since = None;
                return true;
            }
            now.duration_since(*seen.absent_since.get_or_insert(now)) < Duration::from_secs(30)
        });
        let mut clear = false;
        for d in list(&data["devices"]) {
            let id = string(&d["id"]);
            let previous = self.devices.get(id).map(|s| s.presence);
            let seen = self.devices.entry(id.to_owned()).or_insert(Seen {
                presence: Presence::Unknown,
                absent_since: None,
            });
            match string(&d["presence"]) {
                "sleeping" => {
                    seen.presence = Presence::Sleeping;
                    continue;
                }
                "disconnected" => {
                    seen.presence = Presence::Disconnected;
                    continue;
                }
                _ if d["stale"] == true => continue,
                _ => seen.presence = Presence::Active,
            }
            let pct = d["pct"].as_f64();
            let threshold = data["threshold"].as_f64().unwrap_or(20.);
            if pct.is_some_and(|v| v > threshold && v >= (threshold + 3.).min(100.)) {
                clear |= self.low.remove(id);
            }
            let kind = if d["charging"] != true
                && d["full"] != true
                && pct.is_some_and(|n| n <= threshold)
                && !self.low.contains(id)
            {
                "low"
            } else if previous == Some(Presence::Sleeping) {
                "woke"
            } else if !first && (previous.is_none() || previous == Some(Presence::Disconnected)) {
                "connected"
            } else {
                continue;
            };
            events.push(json!({"kind":kind,"device":d}));
        }
        if clear {
            self.save_cycle();
        }
        events
    }
    pub fn scan(&mut self, reason: &str, online: bool) -> (String, Vec<Value>) {
        let mut result = String::new();
        let mut events = vec![];
        if reason == "observe"
            && self
                .last_scan
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return (result, events);
        }
        self.last_scan = Some(Instant::now());
        let dir = self.dir.clone();
        let exists = dir.exists();
        let allowed = !exists || safe(&dir, true);
        let old_online = self.state["online"] == true;
        let mut state = self.state.clone();
        if let Some(obj) = state.as_object_mut() { obj.remove("error"); }
        let mut recorded = None;
        let data = (|| -> Result<Option<(Value, Value)>, ()> {
            if !allowed {
                return Err(());
            }
            let standard = read(&dir.join("xingxu_bridge_v1.json"))?;
            let (raw, cfg) = if let Some(raw) = standard {
                if raw["schema"] != "xingxu_periph_bridge_v1" {
                    return Err(());
                }
                recorded = raw["exe_path"].as_str().map(str::to_owned);
                (raw, Value::Null)
            } else if let Some(raw) = read(&dir.join("battery_snapshot_v1.json"))? {
                (
                    raw,
                    read(&dir.join("tray_config.json"))?.unwrap_or_default(),
                )
            } else {
                return Ok(None);
            };
            let mut parsed = parse(&raw, &cfg).ok_or(())?;
            // The bridge may label every failed poll as cached. Consult the matching
            // source scan only when it has an explicit sleep or disconnect signal.
            if raw["schema"] == "xingxu_periph_bridge_v1"
                && !raw["scanned_at"].is_null()
                && list(&parsed["devices"])
                    .iter()
                    .any(|d| d["stale"] == true && d["presence"] == "")
            {
                if let Ok(Some(source)) = read(&dir.join("battery_snapshot_v1.json")) {
                    if source["scanned_at"] == raw["scanned_at"] {
                        for d in parsed["devices"]
                            .as_array_mut()
                            .ok_or(())?
                            .iter_mut()
                            .filter(|d| d["stale"] == true && d["presence"] == "")
                        {
                            if let Some(row) = list(&source["readings"])
                                .iter()
                                .find(|r| value(r, &["id", "key", "device_id"]) == &d["id"])
                            {
                                d["presence"] = json!(presence_hint(row));
                            }
                        }
                    }
                }
            }
            let key = json!([
                raw["revision"],
                raw["scanned_at"],
                raw["updated_at"],
                parsed["devices"],
                parsed["threshold"]
            ]);
            Ok(Some((parsed, key)))
        })();
        if let Ok(Some((parsed, key))) = data {
            if reason == "observe" {
                let mut hash = DefaultHasher::new();
                key.hash(&mut hash);
                events = self.compare(&parsed, hash.finish(), Instant::now());
            }
            self.key = Some(key);
            state["devices"] = parsed["devices"].clone();
            state["threshold"] = parsed["threshold"].clone();
        } else if data.is_err() {
            state["error"] = json!("电量快照暂不可读");
        }
        if online || !allowed {
            self.cancel();
            self.entry = None;
            self.discovery = None;
            self.error.clear();
        } else if self
            .discovery
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
            || reason != "observe"
            || old_online
        {
            self.discovery = Some(Instant::now());
            self.entry = discover(&dir, recorded.as_deref(), self.isolated);
        }
        if let Some((child, start, old)) = &mut self.run {
            if let Ok(Some(status)) = child.try_wait() {
                self.error = if !status.success() {
                    "静默采集失败，已保留上次读数"
                } else if self.key == *old {
                    "监视器未写入新快照，已保留上次读数"
                } else {
                    ""
                }
                .into();
                self.run = None;
            } else if start.elapsed() >= Duration::from_secs(15) {
                self.cancel();
                self.error = "静默采集超时，已保留上次读数".into();
            }
        }
        let gap = Duration::from_secs(match reason {
            "refresh" => 10,
            "panel" => 30,
            _ => 120,
        });
        if reason == "monitor" {
            result = if online {
                if crate::system::device_message("monitor") {
                    "已发送打开请求"
                } else {
                    "监视器未响应"
                }
            } else if let Some(entry) = &self.entry {
                if entry.start("--ui").is_ok() {
                    "已启动监视器"
                } else {
                    "无法启动监视器"
                }
            } else {
                "未找到监视器启动程序"
            }
            .into();
        } else if online && matches!(reason, "refresh" | "panel") {
            if self.last_tray.is_none_or(|t| t.elapsed() >= gap) {
                self.last_tray = Some(Instant::now());
                result = if crate::system::device_message("refresh") {
                    "已发送刷新请求"
                } else {
                    "监视器未响应"
                }
                .into();
            } else {
                result = "已请求刷新，请稍后再试".into();
            }
        } else if let Some(entry) = &self.entry {
            if self.run.is_some() {
                result = "电量采集正在进行".into();
            } else if let Some(left) = self.last_start.and_then(|t| gap.checked_sub(t.elapsed())) {
                result = format!("请在 {} 秒后刷新", left.as_secs() + 1);
            } else if self.isolated || !crate::system::device_message("probe") {
                self.last_start = Some(Instant::now());
                match entry.start("--once") {
                    Ok(child) => {
                        self.error.clear();
                        self.run = Some((child, Instant::now(), self.key.clone()));
                        result = "已开始静默采集".into();
                    }
                    Err(_) => {
                        self.error = "无法启动静默采集".into();
                        result = self.error.clone();
                    }
                }
            }
        } else if !online {
            result = "未找到静默采集入口".into();
        }
        state["installed"] = json!(online || exists || self.entry.is_some());
        state["online"] = json!(online);
        state["canCollect"] = json!(self.entry.is_some());
        state["collecting"] = json!(self.run.is_some());
        if state.get("error").is_none() && !self.error.is_empty() {
            state["error"] = json!(self.error);
        }
        self.state = state;
        (result, events)
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_mapping_and_charge_cycle() {
        let profile = std::env::temp_dir().join(format!(
            "xingxu-periph-model-{}-{}",
            std::process::id(),
            config::now()
        ));
        let mut m = Monitor::new(&profile);
        let cfg = json!({"hidden_devices":["private"],"custom_models":{"mouse":"自定义名称"},"notify_threshold":25});
        let mut raw = json!({"readings":[{"key":"mouse","title":"无线鼠标","percent":10},{"id":"private","percent":90},{"id":"mouse","percent":99}]});
        let initial = parse(&raw, &cfg).unwrap();
        let d = &initial["devices"][0];
        assert_eq!(list(&initial["devices"]).len(), 1);
        assert_eq!(d["name"], "自定义名称");
        assert_eq!(d["type"], "mouse");
        assert_eq!(d["connection"], "2.4G");
        let now = Instant::now();
        assert_eq!(m.compare(&initial, 1, now)[0]["kind"], "low");
        m.acknowledged("mouse");
        assert!(m.compare(&initial, 2, now).is_empty());
        assert!(Monitor::new(&profile).low.contains("mouse"));
        raw["readings"][0]["charging"] = json!(true);
        raw["readings"][0]["percent"] = json!(20);
        assert!(m.compare(&parse(&raw, &cfg).unwrap(), 3, now).is_empty());
        assert!(m.low.contains("mouse"));
        raw["readings"][0]["percent"] = json!(100);
        raw["readings"][0]["full"] = json!(true);
        assert!(m.compare(&parse(&raw, &cfg).unwrap(), 4, now).is_empty());
        assert!(m.low.is_empty());
        raw["readings"][0]["connected"] = json!(false);
        assert!(m.compare(&parse(&raw, &cfg).unwrap(), 5, now).is_empty());
        raw["readings"][0]["connected"] = json!(true);
        assert_eq!(
            m.compare(&parse(&raw, &cfg).unwrap(), 6, now)[0]["kind"],
            "connected"
        );
        fs::remove_file(&m.cycle).unwrap();
        fs::remove_dir(profile).unwrap();
    }
    #[test]
    fn cache_misses_refresh_and_timestamps_are_silent_but_confirmed_wake_alerts_once() {
        let dir = std::env::temp_dir().join(format!(
            "xingxu-battery-events-{}-{}",
            std::process::id(),
            config::now()
        ));
        fs::create_dir(&dir).unwrap();
        let mut monitor = Monitor::new(&dir);
        monitor.use_isolated_directory(dir.clone());
        let bridge = dir.join("xingxu_bridge_v1.json");
        let source = dir.join("battery_snapshot_v1.json");
        let device = json!({"key":"mouse","level":62,"status":"放电中"});
        let mut stamp = 0;
        let mut publish = |row: &Value, reason: &str, source_error: &str, monitor: &mut Monitor| {
            stamp += 1;
            let devices = if row.is_null() {
                vec![]
            } else {
                vec![row.clone()]
            };
            fs::write(
                &bridge,
                json!({"schema":"xingxu_periph_bridge_v1","scanned_at":stamp,"devices":devices})
                    .to_string(),
            )
            .unwrap();
            fs::write(&source,json!({"scanned_at":stamp,"readings":[{"key":"mouse","stale":true,"error":source_error}]}).to_string()).unwrap();
            monitor.last_scan = None;
            monitor.scan(reason, false).1
        };
        assert!(publish(&device, "observe", "", &mut monitor).is_empty());
        let mut stale = device.clone();
        stale["stale"] = json!(true);
        for _ in 0..4 {
            assert!(publish(
                &stale,
                "observe",
                "设备仍存在或连接状态暂时未知，等待电量更新",
                &mut monitor
            )
            .is_empty());
            assert!(publish(&Value::Null, "observe", "", &mut monitor).is_empty());
            assert!(publish(&device, "observe", "", &mut monitor).is_empty());
        }
        assert!(publish(&stale, "observe", "休眠中", &mut monitor).is_empty());
        let updated = json!({"key":"mouse","level":61});
        assert!(publish(&updated, "refresh", "", &mut monitor).is_empty());
        assert_eq!(monitor.state["devices"][0]["pct"], 61);
        monitor.last_scan = None;
        assert_eq!(monitor.scan("observe", false).1[0]["kind"], "woke");
        assert!(publish(&updated, "observe", "", &mut monitor).is_empty());
        monitor.computer_suspended();
        monitor.last_scan = None;
        assert!(monitor.scan("observe", false).1.is_empty());
        assert_eq!(
            publish(&updated, "observe", "", &mut monitor)[0]["kind"],
            "woke"
        );
        assert!(publish(&updated, "observe", "", &mut monitor).is_empty());
        let other = json!({"devices":[updated,{"id":"keyboard","pct":88}]});
        assert_eq!(
            monitor.compare(&other, 1, Instant::now())[0]["kind"],
            "connected"
        );
        assert!(monitor.compare(&other, 2, Instant::now()).is_empty());
        fs::remove_file(bridge).unwrap();
        fs::remove_file(source).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn offline_monitor_launches_once_refreshes_and_opens_ui() {
        let dir = std::env::temp_dir().join(format!(
            "xingxu-periph-launch-{}-{}",
            std::process::id(),
            config::now()
        ));
        fs::create_dir(&dir).unwrap();
        let source = dir.join("fixture.cs");
        let exe = dir.join("DeviceBatteryViewer-fixture.exe");
        fs::write(&source,r#"using System.IO;
            class Fixture{static int Main(string[] a){
                if(a.Length!=1)return 2;
                if(a[0]=="--once"){File.WriteAllText("battery_snapshot_v1.json","{\"devices\":[{\"id\":\"fixture\",\"percent\":59}]}");}
                else if(a[0]!="--ui"){return 3;}
                File.WriteAllText(a[0].Substring(2)+".ok","done");return 0;}}"#).unwrap();
        let csc = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("Microsoft.NET/Framework64/v4.0.30319/csc.exe");
        let compile = Command::new(csc)
            .arg("/nologo")
            .arg("/target:winexe")
            .arg(format!("/out:{}", exe.display()))
            .arg(source)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stdout)
        );
        let mut m = Monitor::new(&dir);
        m.use_isolated_directory(dir.clone());
        assert_eq!(m.scan("refresh", false).0, "已开始静默采集");
        assert!(m.state["collecting"] == true);
        let wait = |mode: &str| {
            for _ in 0..100 {
                if dir.join(mode).is_file() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        };
        wait("once.ok");
        assert!(dir.join("once.ok").is_file());
        let mut status = m.scan("refresh", false).0;
        for _ in 0..30 {
            if m.state["collecting"] != true {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
            status = m.scan("refresh", false).0;
        }
        assert!(status.contains("秒后刷新"));
        assert_eq!(m.state["devices"][0]["pct"], 59);
        assert_eq!(m.scan("monitor", false).0, "已启动监视器");
        wait("ui.ok");
        assert!(dir.join("ui.ok").is_file());
        m.stop();
        for _ in 0..30 {
            if fs::remove_file(&exe).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        for name in ["once.ok", "ui.ok", "battery_snapshot_v1.json", "fixture.cs"] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
