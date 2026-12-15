mod access;
mod capture;
mod history;
mod stats;
mod target;
use crate::{
    config::{self, list},
    host::{Bus, Event},
};
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    net::{Shutdown, TcpStream},
    path::PathBuf,
    time::{Duration, Instant},
};
use target::{Demand, Kind, Target};
use windows_sys::Win32::Security::*;

fn permitted() -> bool {
    unsafe {
        for kind in [WinBuiltinAdministratorsSid, WinBuiltinPerfLoggingUsersSid] {
            let mut sid = [0usize; 16];
            let mut n = std::mem::size_of_val(&sid) as u32;
            let mut member = 0;
            if CreateWellKnownSid(kind, std::ptr::null_mut(), sid.as_mut_ptr().cast(), &mut n) != 0
                && CheckTokenMembership(std::ptr::null_mut(), sid.as_mut_ptr().cast(), &mut member)
                    != 0
                && member != 0
            {
                return true;
            }
        }
        false
    }
}
pub struct Fps {
    pub state: Value,
    pub page: bool,
    records: history::Records,
    collectors: [capture::Local; 2],
    game: Option<Target>,
    front: Option<Target>,
    wants_front: bool,
    samples: [Value; 2],
    helper_targets: [u32; 2],
    round_target: Option<Target>,
    exit_seen: Option<Instant>,
    pid: u32,
    record: bool,
    game_icon: String,
    stats: stats::RoundStats,
    started: u64,
    name: String,
    id: String,
    manual: u32,
    checked: Instant,
    auto_enabled: bool,
    authorization: Option<std::sync::mpsc::Receiver<io::Result<access::Authorized>>>,
    helper: Option<TcpStream>,
    helper_generation: u64,
    auto_requested: bool,
}
impl Fps {
    pub(crate) fn take_history(
        &self,
        id: &Value,
        removed: &mut Vec<(String, Vec<u8>)>,
    ) -> io::Result<()> {
        self.records.take(id, removed)
    }
    pub(crate) fn restore_history(&self, removed: &[(String, Vec<u8>)]) -> io::Result<()> {
        self.records.restore(removed)
    }
    pub fn retry_history(&mut self) {
        self.records.retry();
    }
    pub fn new(dir: PathBuf) -> Self {
        Self {
            state: json!({"permission":access::permission(),"pending":false,"error":"","game":null,"foreground":null,"recording":false}),
            page: false,
            records: history::Records::new(dir),
            collectors: Default::default(),
            game: None,
            front: None,
            wants_front: false,
            samples: Default::default(),
            helper_targets: [0, 0],
            round_target: None,
            exit_seen: None,
            pid: 0,
            record: false,
            game_icon: String::new(),
            stats: stats::RoundStats::default(),
            started: 0,
            name: String::new(),
            id: String::new(),
            manual: 0,
            checked: Instant::now(),
            auto_enabled: false,
            authorization: None,
            helper: None,
            helper_generation: 0,
            auto_requested: false,
        }
    }
    pub fn detail(&self, id: &str) -> Option<Value> {
        self.records.detail(id)
    }
    pub fn stop(&mut self) {
        if self.helper_targets != [0, 0] {
            if let Some(stream) = &mut self.helper {
                let _ = stream.write_all(&[0]);
            }
        }
        self.helper_targets = [0, 0];
        for c in &mut self.collectors {
            c.stop();
        }
        self.finish_round();
        self.game = None;
        self.front = None;
        self.samples = Default::default();
        self.refresh_live(config::now());
    }
    fn finish_round(&mut self) {
        if self.record && self.stats.active_seconds() >= 10. && !self.id.is_empty() {
            self.stats.flush();
            let mut row = self.round();
            row["points"] = json!(self.stats.points());
            self.records.save(&self.id, row);
        }
        self.pid = 0;
        self.record = false;
        self.round_target = None;
        self.exit_seen = None;
        self.game_icon.clear();
        self.stats = stats::RoundStats::default();
        self.id.clear();
        self.state["round"] = Value::Null;
        self.state["recording"] = json!(false);
    }
    pub fn end(&mut self) {
        self.manual = self.game.as_ref().map_or(0, |p| p.pid);
        self.finish_round();
    }
    pub fn check(&mut self) {
        self.state["permission"] = json!(if self.helper.is_some() {
            "helper"
        } else {
            access::permission()
        });
        self.state["error"] = json!("");
        self.checked = Instant::now();
    }
    pub fn request(&mut self, grant: bool) {
        if self.authorization.is_some()
            || self.state["permission"] == "group"
            || grant && self.state["permission"] == "pending_relogin"
            || !grant && self.helper.is_some()
        {
            return;
        }
        self.auto_requested = true;
        self.state["pending"] = json!(true);
        self.state["error"] = json!("");
        let (tx, rx) = std::sync::mpsc::channel();
        self.authorization = Some(rx);
        let action = if grant {
            access::Action::Grant
        } else {
            access::Action::Helper
        };
        std::thread::spawn(move || {
            let _ = tx.send(access::authorize(action));
        });
    }
    pub fn close_helper(&mut self) {
        self.stop();
        self.helper_generation = self.helper_generation.wrapping_add(1);
        if let Some(s) = self.helper.take() {
            let _ = s.shutdown(Shutdown::Both);
        }
        self.auto_requested = true;
        self.authorization = None;
        self.state["pending"] = json!(false);
        self.check();
    }
    pub fn disconnected(&mut self, generation: u64) {
        if self.helper.is_some() && generation == self.helper_generation {
            self.close_helper();
            self.state["error"] = json!("管理员采集器连接已结束，可重新启动");
        }
    }
    pub fn poll_auth(&mut self, bus: &Bus) -> bool {
        let Some(rx) = &self.authorization else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(io::Error::other("采集权限请求中断")),
        };
        self.authorization = None;
        self.state["pending"] = json!(false);
        let result = result.and_then(|authorized| {
            if let access::Authorized::Helper(stream) = authorized {
                let reader = stream.try_clone()?;
                self.helper = Some(stream);
                self.helper_generation = self.helper_generation.wrapping_add(1);
                let generation = self.helper_generation;
                let bus = bus.clone();
                std::thread::spawn(move || {
                    capture::read_csv(reader, None, bus.clone());
                    bus.send(Event::Service("fps-disconnect".into(), json!(generation)));
                });
            }
            Ok(())
        });
        self.check();
        if let Err(e) = result {
            self.state["error"] = json!(if e.raw_os_error() == Some(1223) {
                "已取消 Windows 授权".to_string()
            } else {
                format!("FPS 授权失败：{e}")
            });
        }
        true
    }
    fn round(&self) -> Value {
        let mut row = self.stats.summary();
        let end = config::now();
        for (key, value) in [
            ("id", json!(self.id)),
            ("pid", json!(self.pid)),
            ("name", json!(self.name)),
            ("icon", json!(self.game_icon)),
            ("start", json!(self.started)),
            ("end", json!(end)),
            (
                "duration",
                json!(end.saturating_sub(self.started) as f64 / 1000.),
            ),
        ] {
            row[key] = value;
        }
        row
    }
    fn targets(&self) -> [u32; 2] {
        let game = self.game.as_ref().map_or(0, |p| p.pid);
        let front = self.front.as_ref().map_or(0, |p| p.pid);
        [
            game,
            if self.wants_front && game != front {
                front
            } else {
                0
            },
        ]
    }

    fn fresh(&self, slot: usize, pid: u32, now: u64) -> &Value {
        let value = &self.samples[slot];
        if pid != 0
            && value["pid"] == pid
            && value["seen"]
                .as_u64()
                .is_some_and(|t| now.saturating_sub(t) <= 3000)
        {
            value
        } else {
            &Value::Null
        }
    }
    fn refresh_live(&mut self, now: u64) -> bool {
        let [game, front] = self.targets();
        let g = self.fresh(0, game, now);
        let f = if self.front.as_ref().is_some_and(|p| p.pid == game) {
            g
        } else {
            self.fresh(1, front, now)
        };
        if self.state["game"] == *g && self.state["foreground"] == *f {
            return false;
        }
        let (g, f) = (g.clone(), f.clone());
        self.state["game"] = g;
        self.state["foreground"] = f;
        true
    }
    fn select(
        &mut self,
        demand: &Demand,
        front: Option<(Target, Kind)>,
        allowed: bool,
        record: bool,
    ) {
        let old = self.targets();
        if self.game.as_ref().is_some_and(|p| !p.alive()) {
            self.game = None;
            self.manual = 0;
            self.samples[0] = Value::Null;
        }
        let round_alive = self.round_target.as_ref().is_some_and(Target::alive);
        if self.round_target.is_some()
            && !round_alive
            && self.exit_seen.get_or_insert_with(Instant::now).elapsed()
                > Duration::from_millis(2500)
        {
            self.finish_round();
        }
        if self.pid != 0 && (!allowed || !demand.game || self.record != record) {
            self.finish_round();
            self.manual = 0;
        }
        self.record = record;
        self.wants_front = allowed && demand.front;
        if !allowed || !demand.game {
            self.game = None;
        } else if let Some((game, Kind::Game)) = &front {
            if self.manual != game.pid {
                self.manual = 0;
            }
            if self.game.as_ref().is_none_or(|p| p.pid != game.pid) {
                self.game = Some(game.clone());
            }
        } else if self.game.is_none() && round_alive {
            self.game = self.round_target.clone();
        }
        self.front = front.map(|(t, _)| t);
        for (i, (a, b)) in old.into_iter().zip(self.targets()).enumerate() {
            if a != b {
                self.samples[i] = Value::Null;
            }
        }
    }
    pub fn batch(&mut self, v: &Value) {
        let Some(slot @ (0 | 1)) = v[3].as_u64().map(|v| v as usize) else {
            return;
        };
        let Some(pid) = v[0]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
            .filter(|p| *p != 0)
        else {
            return;
        };
        let want = self.targets()[slot] == pid;
        let trailing = !want && slot == 0 && self.pid == pid;
        if !want && !trailing {
            return;
        }
        let now = config::now();
        let at = v[2].as_u64().unwrap_or(now).min(now);
        let frames = list(&v[1]);
        let valid = || {
            frames.iter().filter_map(|f| {
                f.as_f64()
                    .filter(|ms| (1.0..1000.0).contains(ms))
                    .map(|ms| (ms * 1e6).round() as u32)
            })
        };
        let (count, ns) = valid().fold((0u64, 0u64), |(n, sum), ns| (n + 1, sum + u64::from(ns)));
        if count == 0 {
            return;
        }
        let ms = ns as f64 / (count as f64 * 1e6);
        let fps = 1000. / ms;
        if want {
            let Some(target) = (if slot == 0 { &self.game } else { &self.front }) else {
                return;
            };
            let mut recent = list(&self.samples[slot]["recent"]).to_vec();
            if recent.len() >= 40 {
                recent.remove(0);
            }
            recent.push(json!(fps));
            self.samples[slot] = json!({"pid":pid,"name":target.name(),"fps":fps,"ms":ms,"seen":(at+500).min(now),"recent":recent});
            self.state["error"] = json!("");
            self.refresh_live(now);
        }
        if slot != 0 || self.manual == pid {
            return;
        }
        if self.pid != pid {
            let Some(game) = self.game.clone() else {
                return;
            };
            let record = self.record;
            self.finish_round();
            self.record = record;
            self.started = at;
            self.pid = pid;
            self.name = game.name();
            self.id = unsafe { windows::Win32::System::Com::CoCreateGuid() }
                .map(|v| format!("{v:?}").to_lowercase())
                .unwrap_or_default();
            if let Some(icon) = crate::shell::icon_png(&game.path.to_string_lossy(), 32) {
                use base64::{engine::general_purpose::STANDARD, Engine};
                self.game_icon = format!("data:image/png;base64,{}", STANDARD.encode(icon));
            }
            self.round_target = Some(game);
        }
        let t = at.saturating_sub(self.started) / 1000;
        for ns in valid() {
            self.stats.add(t, ns);
        }
        self.state["round"] = self.round();
        self.state["recording"] = json!(self.record);
    }
    pub fn tick(&mut self, s: &Value, bus: &Bus, paused: bool, allow_uac: bool) -> bool {
        let retried = self.records.retry_due(Instant::now());
        let before = (
            self.state["permission"].clone(),
            self.state["pending"].clone(),
            self.state["error"].clone(),
            self.pid,
        );
        if self.checked.elapsed() > Duration::from_secs(30) {
            self.state["permission"] = json!(if self.helper.is_some() {
                "helper"
            } else {
                access::permission()
            });
            self.checked = Instant::now();
        }
        let allowed = self.state["permission"] == "group" || self.helper.is_some();
        let auto = s["settings"]["fpsAutoElevate"] == true;
        if auto && !self.auto_enabled {
            self.auto_requested = false;
        }
        self.auto_enabled = auto;
        let demand = Demand::from_settings(s, self.page, paused);
        let front = if (allowed || auto) && (demand.game || demand.front) {
            target::foreground()
        } else {
            None
        };
        if !allowed
            && allow_uac
            && auto
            && !self.auto_requested
            && front
                .as_ref()
                .is_some_and(|(_, kind)| demand.front || (demand.game && *kind == Kind::Game))
        {
            self.request(false);
        }
        self.select(&demand, front, allowed, s["settings"]["fpsRecord"] == true);
        let targets = self.targets();
        if let Some(helper) = &mut self.helper {
            if self.helper_targets != targets {
                let mut packet = vec![1];
                for pid in targets {
                    packet.extend_from_slice(&pid.to_le_bytes());
                }
                if helper.write_all(&packet).is_err() {
                    self.disconnected(self.helper_generation);
                } else {
                    self.helper_targets = targets;
                }
            }
        } else {
            for (slot, pid) in targets.into_iter().enumerate() {
                if let Err(e) = self.collectors[slot].set(pid, slot, bus) {
                    self.state["error"] = json!(e.to_string());
                }
            }
        }
        self.refresh_live(config::now())
            || retried
            || before
                != (
                    self.state["permission"].clone(),
                    self.state["pending"].clone(),
                    self.state["error"].clone(),
                    self.pid,
                )
    }
    pub fn snapshot(&self, detail: bool) -> Value {
        let mut v = self.state.clone();
        v["historyError"] = json!(self.records.warning);
        if detail {
            if v["round"].is_object() {
                v["round"]["points"] = json!(self.stats.points());
            }
            v["history"] = Value::Array(self.records.recent());
        } else if let Some(r) = v["round"].as_object_mut() {
            r.remove("points");
        }
        v
    }
}
impl Drop for Fps {
    fn drop(&mut self) {
        self.stop();
        self.retry_history();
        if let Some(s) = self.helper.take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn profile() -> PathBuf {
        let path = std::env::temp_dir().join(format!("xingxu-fps-test-{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid().unwrap()
        }));
        fs::create_dir(&path).unwrap();
        path
    }
    fn mock_round(fps: &mut Fps, number: u32) -> String {
        let id = format!("c002ac0a-12d3-4444-8ab9-{number:012}");
        fps.id = id.clone();
        fps.pid = number;
        fps.record = true;
        fps.started = config::now() - 12_000;
        for t in 0..12 {
            for _ in 0..100 {
                fps.stats.add(t, 10_000_000);
            }
        }
        fps.end();
        id
    }
    #[test]
    fn failed_round_persists_and_retries_without_overwriting_the_next_game() {
        let root = profile();
        let dir = root.join("fps");
        let spare = root.join("fps-pending");
        fs::write(&dir, b"temporary obstruction").unwrap();
        let mut fps = Fps::new(dir.clone());
        let first = mock_round(&mut fps, 1);
        let second = mock_round(&mut fps, 2);
        assert!(fps.snapshot(true)["historyError"]
            .as_str()
            .unwrap()
            .contains("2 局"));
        assert!(!fps.records.retry_due(Instant::now()));
        assert!(fps.state["round"].is_null());
        assert_eq!(fs::read_dir(&spare).unwrap().count(), 2);
        drop(fps);
        let mut fps = Fps::new(dir.clone());
        assert!(!fps.records.warning.is_empty());
        fs::remove_file(&dir).unwrap();
        assert!(fps
            .records
            .retry_due(Instant::now() + Duration::from_secs(16)));
        fps.retry_history();
        assert_eq!(fps.snapshot(true)["historyError"], "");
        assert_eq!(fs::read_dir(&spare).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        for (id, pid) in [(first, 1), (second, 2)] {
            let detail = fps.detail(&id).unwrap();
            assert_eq!(detail["pid"], pid);
            assert_eq!(detail["points"].as_array().unwrap().len(), 12);
            assert_eq!(detail["active"], 12.0);
        }
        drop(fps);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn retry_in_memory_when_both_folders_are_blocked() {
        let root = profile();
        let dir = root.join("fps");
        fs::write(&dir, []).unwrap();
        fs::write(root.join("fps-pending"), []).unwrap();
        let mut fps = Fps::new(dir.clone());
        let first = mock_round(&mut fps, 1);
        assert!(fps.records.warning.contains("内存"));
        fs::remove_file(&dir).unwrap();
        fps.retry_history();
        assert_eq!(fps.records.warning, "");
        assert_eq!(fps.detail(&first).unwrap()["pid"], 1);
        drop(fps);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cached_history_tracks_save_delete_and_undo_without_reloading_curves() {
        let root = profile();
        let dir = root.join("fps");
        let mut fps = Fps::new(dir.clone());
        let id = mock_round(&mut fps, 1);
        drop(fps);
        let mut fps = Fps::new(dir.clone());
        for _ in 0..120 {
            let page = fps.snapshot(true);
            assert_eq!(page["history"][0]["id"], id);
            assert!(page["history"][0].get("points").is_none());
        }
        assert_eq!(fps.records.reads.get(), 1);
        let mut removed = Vec::new();
        fps.take_history(&json!(id), &mut removed).unwrap();
        assert!(fps.records.recent().is_empty());
        fps.restore_history(&removed).unwrap();
        assert_eq!(fps.records.recent()[0]["id"], id);
        for n in 2..=7 {
            mock_round(&mut fps, n);
        }
        assert_eq!(fps.records.reads.get(), 1);
        assert_eq!(fps.records.recent().len(), 5);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
        let latest = fps.records.recent()[0]["id"].as_str().unwrap().to_owned();
        assert_eq!(fps.detail(&latest).unwrap()["points"][1]["t"], 1);
        assert_eq!(fps.records.reads.get(), 2);
        drop(fps);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn switch_away_and_back_keeps_one_round_and_independent_foreground() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let dir = profile();
        let mut fps = Fps::new(dir.join("fps"));
        let game = Target::open(std::process::id()).unwrap();
        let mut app = Command::new("cmd.exe")
            .args(["/D", "/Q"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        let front = Target::open(app.id()).unwrap();
        let demand = Demand {
            game: true,
            front: true,
        };
        let start = config::now() - 12_000;
        fps.select(&demand, Some((game.clone(), Kind::Game)), true, true);
        assert_eq!(fps.targets(), [game.pid, 0]);
        let mut frames = vec![10.; 99];
        frames.push(40.5);
        for t in 0..5 {
            fps.batch(&json!([game.pid, frames, start + t * 1000, 0]));
        }
        let id = fps.id.clone();
        fps.select(&demand, Some((front.clone(), Kind::App)), true, true);
        assert_eq!(fps.targets(), [game.pid, front.pid]);
        for t in 5..12 {
            fps.batch(&json!([game.pid, frames, start + t * 1000, 0]));
        }
        fps.batch(&json!([front.pid, [50., 50.], start + 11_000, 1]));
        assert_eq!(fps.state["game"]["pid"], game.pid);
        assert_eq!(fps.state["foreground"]["pid"], front.pid);
        let live = fps.snapshot(true);
        assert_eq!(live["recording"], true);
        assert!(live["game"]["fps"].as_f64().unwrap() > 95.);
        assert_eq!(live["foreground"]["fps"], 20.);
        assert!((live["round"]["low"].as_f64().unwrap() - 1000. / 40.5).abs() < 1e-9);
        assert!(fps.snapshot(false)["round"].get("points").is_none());
        assert_eq!(live["round"]["points"].as_array().unwrap().len(), 11);
        fps.select(&demand, Some((game.clone(), Kind::Game)), true, true);
        fps.refresh_live(config::now());
        assert_eq!(fps.targets(), [game.pid, 0]);
        assert_eq!(fps.state["foreground"]["pid"], game.pid);
        assert_eq!(fps.id, id);
        assert!(fps.records.recent().is_empty());
        fps.refresh_live(start + 16_000);
        assert!(fps.state["game"].is_null() && fps.state["foreground"].is_null());
        assert_eq!(fps.state["recording"], true);
        fps.end();
        let saved = fps.detail(&id).unwrap();
        assert_eq!(fps.records.recent().len(), 1);
        assert_eq!(saved["points"].as_array().unwrap().len(), 12);
        let saved_low = saved["low"].as_f64().unwrap();
        let live_low = live["round"]["low"].as_f64().unwrap();
        assert!((saved_low - live_low).abs() <= f64::EPSILON * live_low.abs());
        fps.select(&demand, Some((front.clone(), Kind::App)), true, true);
        fps.select(&demand, Some((game.clone(), Kind::Game)), true, true);
        fps.batch(&json!([game.pid, frames, config::now(), 0]));
        assert!(fps.state["round"].is_null());
        assert_eq!(fps.state["game"]["pid"], game.pid);
        fps.select(&demand, Some((front.clone(), Kind::Game)), true, true);
        fps.batch(&json!([front.pid, [20., 20.], config::now(), 0]));
        assert_eq!(fps.state["round"]["pid"], front.pid);
        app.kill().unwrap();
        app.wait().unwrap();
        fps.select(&demand, None, true, true);
        assert_eq!(fps.targets(), [0, 0]);
        fps.exit_seen = Instant::now().checked_sub(Duration::from_secs(3));
        fps.select(&demand, None, true, true);
        assert!(fps.state["round"].is_null());
        fs::remove_file(dir.join("fps").join(format!("{id}.json"))).unwrap();
        fs::remove_dir(dir.join("fps")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn mini_island_demands_game_and_refresh_only_widget_skips_capture() {
        let mut s = json!({"on":{"island":true,"widgets":true},"island":{"contents":["music"],"fullscreen":"mini"},
            "widgets":[{"type":"fps","vis":true,"fpsMode":"display"}],"settings":{"fpsRecord":false}});
        assert!(Demand::from_settings(&s, false, false).game);
        s["island"]["fullscreen"] = json!("hide");
        let demand = Demand::from_settings(&s, false, false);
        assert!(!demand.game && !demand.front);
        s["widgets"][0]["fpsMode"] = json!("foreground");
        assert!(Demand::from_settings(&s, false, false).front);
        assert!(!Demand::from_settings(&s, false, true).front);
        s["widgets"][0]["top"] = json!(true);
        assert!(Demand::from_settings(&s, false, true).front);
        assert!(target::classify(std::path::Path::new("custom-game.exe"), "game") == Kind::Game);
        assert!(target::classify(std::path::Path::new("QQMusic.exe"), "x") == Kind::App);
        assert!(target::classify(std::path::Path::new("game.exe"), "Shell_TrayWnd") == Kind::Shell);
    }
}
