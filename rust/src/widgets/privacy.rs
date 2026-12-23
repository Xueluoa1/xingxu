//! Read only the enabled capability branches. Both hives have their own
//! auto-reset event. Register before scanning, including on the initial read,
//! so a change during enumeration will schedule a fresh snapshot.
use super::Context;
use crate::native::wide;
use serde_json::{json, Value};
use std::{collections::BTreeMap, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, HANDLE, WAIT_OBJECT_0},
    System::{Registry::*, Threading::{CreateEventW, WaitForMultipleObjects, INFINITE}},
};

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const SENSORS: [(&str, &str); 3] = [
    ("webcam", "摄像头"), ("microphone", "麦克风"), ("location", "定位"),
];
type Apps = BTreeMap<String, u64>;
type Snapshot = [Apps; 3];

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0); } }
}
impl Key {
    fn open(parent: HKEY, name: &str, access: u32) -> Result<Self, u32> {
        let mut k = null_mut();
        let err = unsafe { RegOpenKeyExW(parent, wide(name).as_ptr(), 0, access, &mut k) };
        if err == 0 { Ok(Self(k)) } else { Err(err) }
    }

    fn time(&self, name: *const u16) -> Option<u64> {
        let mut ticks = 0u64;
        let mut size = 8u32;
        let status = unsafe {
            RegGetValueW(self.0, null(), name, RRF_RT_REG_QWORD, null_mut(),
                (&mut ticks as *mut u64).cast(), &mut size)
        };
        (status == 0 && size == 8).then_some(ticks)
    }

    fn collect(&self, unpackaged: bool, apps: &mut Apps, stop: &impl Fn() -> bool) -> bool {
        let mut complete = true;
        let mut buf = [0u16; 256];
        for index in 0..u32::MAX {
            if stop() { return false; }
            let mut n = buf.len() as u32;
            let result = unsafe {
                RegEnumKeyExW(self.0, index, buf.as_mut_ptr(), &mut n,
                    null(), null_mut(), null_mut(), null_mut())
            };
            if result == ERROR_NO_MORE_ITEMS { break; }
            if result != 0 { return false; }
            let id = String::from_utf16_lossy(&buf[..n as usize]);
            let is_group = !unpackaged && id.eq_ignore_ascii_case("NonPackaged");
            let rights = if is_group { KEY_ENUMERATE_SUB_KEYS } else { KEY_QUERY_VALUE };
            match Key::open(self.0, &id, rights) {
                Ok(k) if is_group => complete &= k.collect(true, apps, stop),
                Ok(k) => {
                    let start = k.time(windows_sys::w!("LastUsedTimeStart"));
                    let end = k.time(windows_sys::w!("LastUsedTimeStop"));
                    if let Some(since) = active_since(start, end) {
                        apps.entry(id).and_modify(|t| *t = (*t).min(since)).or_insert(since);
                    }
                }
                Err(ERROR_FILE_NOT_FOUND) => (),
                Err(_) => complete = false,
            }
        }
        complete
    }
}

struct Watch { key: Key, event: HANDLE }
impl Watch {
    fn new(hive: HKEY) -> Option<Self> {
        let key = Key::open(hive, STORE, KEY_NOTIFY).ok()?;
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        if event.is_null() { return None; }
        let watch = Self { key, event };
        watch.arm().then_some(watch)
    }
    fn arm(&self) -> bool {
        unsafe {
            RegNotifyChangeKeyValue(self.key.0, 1,
                REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, self.event, 1) == 0
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) { unsafe { CloseHandle(self.event); } }
}

fn active_since(start: Option<u64>, end: Option<u64>) -> Option<u64> {
    let ticks = start?;
    if ticks == 0 || end != Some(0) { return None; }
    Some((ticks / 10_000).saturating_sub(11_644_473_600_000))
}

fn display_name(id: &str) -> String {
    let leaf = id.rsplit(['#', '\\', '/']).next().unwrap_or_default();
    let clean = if leaf.to_ascii_lowercase().ends_with(".exe") {
        leaf
    } else {
        let package = leaf.rsplit_once('_').map_or(leaf, |(name, _)| name);
        package.rsplit('.').next().unwrap_or(package)
    };
    let name: String = clean.chars().filter(|c| !c.is_control()).take(80).collect();
    if name.is_empty() { "应用".into() } else { name }
}

fn snapshot(prefs: &Value, current: &Snapshot, previous: Option<&Snapshot>, partial: bool) -> Value {
    let hide = prefs["hideAppNames"] != false;
    let mut sensors = Vec::new();
    let mut changes = Vec::new();
    for (i, (kind, title)) in SENSORS.iter().copied().enumerate() {
        if prefs[kind] != true { continue; }
        let mut apps = Vec::new();
        for (id, &since) in &current[i] {
            let name = if hide { String::new() } else { display_name(id) };
            if previous.is_some_and(|old| !old[i].contains_key(id)) {
                changes.push(if hide { title.to_owned() } else { format!("{name} · {title}") });
            }
            apps.push(json!({"name":name,"since":since}));
        }
        sensors.push(json!({"kind":kind,"active":!apps.is_empty(),"apps":apps}));
    }
    let mut data = json!({"sensors":sensors});
    if partial { data["error"] = json!("部分传感器使用记录不可访问"); }
    if !changes.is_empty() {
        changes.dedup();
        data["alert"] = json!({"title":"传感器开始使用","detail":changes.join("、")});
    }
    data
}

pub fn run(ctx: Context) {
    if ctx.stop.stopped() || !SENSORS.iter().any(|(kind, _)| ctx.prefs[*kind] == true) {
        return;
    }
    let mut watches: Vec<_> = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter()
        .filter_map(|hive| Watch::new(hive).map(|w| (hive, w))).collect();
    let mut previous: Option<Snapshot> = None;
    let mut last = Value::Null;
    while !ctx.stop.stopped() {
        if watches.is_empty() {
            ctx.publish(json!({"sensors":[],"error":"无法订阅 Windows 传感器记录"}));
            return;
        }
        let mut partial = watches.len() != 2;
        let mut current = Snapshot::default();
        let mut handles = vec![ctx.stop.raw()];
        for (hive, watch) in &watches {
            handles.push(watch.event);
            for (i, (kind, _)) in SENSORS.iter().enumerate() {
                if ctx.stop.stopped() { return; }
                if ctx.prefs[*kind] != true { continue; }
                match Key::open(*hive, &format!(r"{STORE}\{kind}"), KEY_ENUMERATE_SUB_KEYS) {
                    Ok(k) => partial |= !k.collect(false, &mut current[i], &|| ctx.stop.stopped()),
                    Err(ERROR_FILE_NOT_FOUND) => (),
                    Err(_) => partial = true,
                }
            }
        }
        if ctx.stop.stopped() { return; }
        if previous.as_ref() != Some(&current) || partial != last["error"].is_string() {
            let mut value = snapshot(&ctx.prefs, &current, previous.as_ref(), partial);
            ctx.publish(value.clone());
            if let Some(obj) = value.as_object_mut() { obj.remove("alert"); }
            last = value;
        }
        previous = Some(current);
        let result = unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, INFINITE) };
        if result == WAIT_OBJECT_0 { return; }
        let idx = (result - WAIT_OBJECT_0 - 1) as usize;
        let Some((_, watch)) = watches.get(idx) else {
            ctx.publish(json!({"sensors":[],"error":"传感器监听中断"}));
            return;
        };
        if !watch.arm() { watches.remove(idx); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_explicit_zero_stop_and_positive_start() {
        let start = Some(116_444_736_012_340_000);
        assert_eq!(active_since(start, Some(0)), Some(1234));
        assert_eq!(active_since(None, Some(0)), None);
        assert_eq!(active_since(Some(0), Some(0)), None);
        assert_eq!(active_since(start, None), None);
        assert_eq!(active_since(start, start), None);
    }

    #[test]
    fn redacts_before_publish_and_only_alerts_new_apps() {
        let id = r"C:#Users#PRIVATE#Camera.exe";
        let mut current = Snapshot::default();
        current[0].insert(id.into(), 200);
        current[2].insert("Disabled".into(), 100);
        let mut prefs = json!({"webcam":true, "microphone":true, "hideAppNames":true});
        let first = snapshot(&prefs, &current, None, false);
        assert!(first["alert"].is_null());
        assert_eq!(first["sensors"].as_array().unwrap().len(), 2);
        assert_eq!(first["sensors"][0]["active"], true);
        assert_eq!(first["sensors"][1]["active"], false);
        assert!(snapshot(&prefs, &current, Some(&current), false)["alert"].is_null());
        let prev = Snapshot::default();
        let hidden = snapshot(&prefs, &current, Some(&prev), false);
        assert!(!hidden["alert"].is_null());
        assert!(!hidden.to_string().contains("Camera"));
        prefs["hideAppNames"] = json!(false);
        let visible = snapshot(&prefs, &current, Some(&prev), false);
        assert_eq!(visible["sensors"][0]["apps"][0]["name"], "Camera.exe");
        assert!(!visible.to_string().contains("PRIVATE"));
        assert!(!visible.to_string().contains("Disabled"));
        assert_eq!(display_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        assert!(snapshot(&prefs, &prev, Some(&current), false)["alert"].is_null());
    }
}
