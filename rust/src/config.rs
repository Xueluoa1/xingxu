use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
mod backup;
pub use backup::{export, read_import, PendingImport, ImportedLyrics, repair_legacy};
use std::{
    collections::{HashMap,HashSet},
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const PRESETS: [&str; 13] = [
    "classic", "neu", "glass", "glass2", "amber", "dark", "gold", "aurora", "jade", "sand",
    "minimal", "mono", "liquid",
];
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn string(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub trait ValueExt {
    fn num(&self, default: f64) -> f64;
}
impl ValueExt for Value {
    fn num(&self, default: f64) -> f64 {
        self.as_f64().unwrap_or(default)
    }
}
pub fn defaults(width: i32) -> Value {
    let mut v: Value = serde_json::from_str(include_str!("../assets/defaults.json"))
        .expect("embedded defaults.json must pass the configuration schema tests");
    let offset = (i64::from(width) - 340).max(700) - 1580;
    for w in v["widgets"].as_array_mut().into_iter().flatten() {
        w["x"] = json!(w["x"].as_i64().unwrap_or_default().saturating_add(offset).max(0));
    }
    v["on"]["island"] = json!(false);
    v["on"]["tbw"] = json!(true);
    v["settings"]["city"] = json!("深圳");
    let i = &mut v["island"];
    for (k, x) in [
        ("display", json!("follow")),
        ("form", json!("capsule")),
        ("style", json!("workbench")),
        ("preset", Value::Null),
        ("clipboardEnabled", json!(true)),
        ("clipboardAlerts", json!(true)),
        ("alerts", json!(true)),
        ("osdAlerts", json!(true)),
    ] {
        i[k] = x;
    }
    v
}
fn fill(v: &mut Value, d: &Value) {
    let different = std::mem::discriminant(v) != std::mem::discriminant(d);
    match (v.as_object_mut(), d.as_object()) {
        (Some(obj), Some(fields)) => {
            for (k, val) in fields {
                if let Some(old) = obj.get_mut(k) {
                    fill(old, val)
                } else {
                    obj.insert(k.clone(), val.clone());
                }
            }
        }
        _ if !d.is_null() && different => *v = d.clone(),
        _ => {}
    }
}
pub fn local(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    if b.len() < 3
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || !matches!(b[2], b'/' | b'\\')
        || s[2..].chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
    {
        return None;
    }
    let p = PathBuf::from(s.replace('/', "\\"));
    for part in p.components() {
        if part == Component::ParentDir {
            return None;
        }
        if let Component::Normal(c) = part {
            let name = c.to_string_lossy();
            let head = name.split('.').next()?.trim_end().to_uppercase();
            if name.ends_with([' ', '.'])
                || matches!(head.as_str(), "CON" | "NUL" | "AUX" | "PRN")
                || (["COM", "LPT"].iter().any(|s| {
                    head.strip_prefix(s)
                        .is_some_and(|n| n.len() == 1 && "123456789".contains(n))
                }))
            {
                return None;
            }
        }
    }
    Some(p)
}
pub fn key(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
// Three-way merge keeps edits made after a renderer received its snapshot.
pub fn merge(before: &Value, after: &Value, live: &Value) -> Value {
    if before == after {
        return live.clone();
    }
    if live == before {
        return after.clone();
    }
    if let (Some(old), Some(new), Some(mut result)) = (
        before.as_object(),
        after.as_object(),
        live.as_object().cloned(),
    ) {
        for (k, v) in new {
            if old.get(k) != Some(v) {
                let merged = merge(old.get(k).unwrap_or(&Value::Null), v, &live[k]);
                result.insert(k.clone(), merged);
            }
        }
        for (k, v) in old {
            if !new.contains_key(k) && result.get(k) == Some(v) {
                result.remove(k);
            }
        }
        return Value::Object(result);
    }
    if let (Some(old), Some(new), Some(current)) =
        (before.as_array(), after.as_array(), live.as_array())
    {
        fn key(v:&Value)->Option<&str> {
            v.get("id").or_else(||v.get("p")).and_then(Value::as_str)
        }
        if old.iter().chain(new).chain(current).all(|v|key(v).is_some()) {
            // Preserve first match semantics for duplicate keys and retain input order.
            fn index(rows:&[Value])->HashMap<&str,&Value> {
                let mut map=HashMap::with_capacity(rows.len());
                for v in rows {map.entry(key(v).unwrap()).or_insert(v);}
                map
            }
            let old_index=index(old);
            let live_index=index(current);
            let mut seen=HashSet::with_capacity(new.len());
            let mut rows=Vec::with_capacity(new.len());
            for v in new {
                let k=key(v).unwrap();
                seen.insert(k);
                match (old_index.get(k).copied(),live_index.get(k).copied()) {
                    (Some(a),Some(b))=>rows.push(merge(a,v,b)),
                    (None,Some(b))=>rows.push(b.clone()),
                    (None,None)=>rows.push(v.clone()),
                    _=>{}
                }
            }
            for v in current {
                let k=key(v).unwrap();
                if !seen.contains(k) && old_index.get(k).copied()!=Some(v) {rows.push(v.clone());}
            }
            return Value::Array(rows);
        }
    }
    live.clone()
}
pub fn migrate(s: Value, width: i32) -> io::Result<Value> {
    migrate_checked(s, width, &mut Repairs::default())
}

#[derive(Default)]
struct Repairs {
    identifiers: usize,
    geometry: usize,
    entries: usize,
}
impl Repairs {
    fn summary(&self) -> Option<String> {
        (self.identifiers + self.geometry + self.entries > 0).then(|| {
            format!(
                "检测到配置需要修复。\n\n重新分配 {} 个无效或重复的插件标识\n校正 {} 个插件的尺寸或位置\n修复 {} 个无效条目或已停用挂件\n\n是否使用修复后的配置？",
                self.identifiers, self.geometry, self.entries
            )
        })
    }
}

fn check_widgets(s: &mut Value, taskbar: bool, repairs: &mut Repairs) -> io::Result<()> {
    let rows = s[if taskbar { "tbw" } else { "widgets" }].as_array_mut().ok_or_else(|| invalid("插件列表无效"))?;
    let original = rows.len();
    rows.retain(|w| w.is_object() && !(taskbar && matches!(string(&w["type"]), "music" | "quick")));
    repairs.entries += original - rows.len();
    let mut used = HashSet::with_capacity(rows.len());
    for (i, w) in rows.iter_mut().enumerate() {
        let kind = string(&w["type"]);
        let known = if taskbar {
            matches!(kind, "time" | "date" | "weather" | "lyric" | "sys" | "notify")
        } else {
            matches!(kind, "clock" | "weather" | "sys" | "music" | "lyrics" | "todo"
                | "privacy" | "notify" | "translate" | "ai_quota" | "bilibili" | "launch" | "folder" | "organizer" | "calendar" | "fps" | "photo" | "sysentry")
        };
        if !known {
            let label = if taskbar { "任务栏挂件" } else { "桌面插件" };
            return Err(invalid(&format!("第 {} 个{label}类型无法识别，已保留原配置。", i + 1)));
        }
        let has_items = matches!(kind, "folder" | "organizer" | "launch");
        let id = string(&w["id"]);
        if id.is_empty() || id.len() > 128
            || !id.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            || !used.insert(id.to_owned())
        {
            let prefix = if taskbar { "bar" } else { "widget" };
            let mut id = format!("{prefix}-{}-{i}", now());
            while !used.insert(id.clone()) {
                id.push('_');
            }
            w["id"] = json!(id);
            repairs.identifiers += 1;
        }
        if taskbar {
            if w["width"].as_f64().is_none_or(|v| !(0.0..=16384.0).contains(&v)) {
                w["width"] = json!(0);
                repairs.geometry += 1;
            }
            continue;
        }
        let mut adjusted = false;
        for (key, min, max, default) in [
            ("x", -65536.0, 65536.0, 24),
            ("y", -65536.0, 65536.0, 24),
            ("w", 80.0, 16384.0, 300),
            ("h", 70.0, 16384.0, 180),
        ] {
            if w[key].as_f64().is_none_or(|n| !(min..=max).contains(&n)) {
                w[key] = json!(default);
                adjusted = true;
            }
        }
        repairs.geometry += usize::from(adjusted);
        if has_items && !w["items"].is_array() {
            w["items"] = json!([]);
            repairs.entries += 1;
        }
        if has_items {
            let items = w["items"].as_array_mut().ok_or_else(|| invalid("插件条目无效"))?;
            let old = items.len();
            items.retain(|item| item["p"].is_string());
            repairs.entries += old - items.len();
        }
    }
    Ok(())
}

fn normalize_extensions(s: &mut Value, d: &Value) -> io::Result<()> {
    let i = &mut s["island"];
    if !matches!(string(&i["renderer"]), "native" | "webview") { i["renderer"] = json!("native"); }
    if i["fpsCap"] != "auto" && !matches!(i["fpsCap"].as_u64(), Some(30|60|120|165)) {
        i["fpsCap"] = json!("auto");
    }
    if !matches!(string(&i["weatherView"]), "week"|"hourly"|"details") { i["weatherView"]=json!("week"); }
    // Strict public preferences only. Never pass unrecognized credential fields
    // through the renderer state, exports or the recovery profile.
    let schema = d["extensions"].as_object().ok_or_else(|| invalid("缺少扩展默认值"))?;
    let ext = s["extensions"].as_object_mut().ok_or_else(|| invalid("扩展配置无效"))?;
    let mut removed_all_sources=false;
    ext.retain(|name,_| schema.contains_key(name));
    for (name, prefs) in ext.iter_mut() {
        let allowed=schema.get(name).ok_or_else(||invalid("未知扩展"))?;
        let obj=prefs.as_object_mut().ok_or_else(||invalid("扩展选项无效"))?;
        obj.retain(|key,_| allowed.get(key).is_some());
        if allowed.get("consented").is_some() && prefs["consented"]!=true {prefs["enabled"]=json!(false);}
        match name.as_str() {
            "bilibili"|"ai_quota"|"translate"=>*prefs=crate::widgets::normalized(name,prefs),
            "notify" => if let Some(apps)=prefs["apps"].as_array_mut() {
                apps.retain(|a| a.as_str().is_some_and(|s| !s.is_empty() && s.len()<=256 && !s.chars().any(char::is_control)));
                // Strip obsolete sources on load and backup import. Never
                // subscribe to a replacement app without consent.
                let before=apps.len();
                apps.retain(|a|{
                    let id=string(a).trim().to_ascii_lowercase();
                    !matches!(id.split('!').next().unwrap_or_default(),
                        "qq"|"qq.exe"|"qqnt"|"qqnt.exe"|"tencent.qq"|"tencent.qqnt"|
                        "wechat"|"wechat.exe"|"weixin"|"weixin.exe"|"tencent.wechat"|"tencent.weixin")
                });
                removed_all_sources=before>0 && apps.is_empty();
                apps.truncate(64);
            },
            _=>{}
        }
    }
    if removed_all_sources {
        s["extensions"]["notify"]["enabled"]=json!(false);
        s["extensions"]["notify"]["consented"]=json!(false);
        s["island"]["notifyAlerts"]=json!(false);
    }
    Ok(())
}

fn migrate_checked(mut s: Value, width: i32, repairs: &mut Repairs) -> io::Result<Value> {
    if s["v"] != 1 || !s["widgets"].is_array() || !s["settings"].is_object() {
        return Err(invalid("无法读取此版本的星叙配置"));
    }
    if let Some(island) = s["island"].as_object_mut() {
        // Consume the old keys before filling defaults so repeated loads are idempotent.
        let avoid = island.remove("avoid");
        let mini = island.remove("miniFps");
        let fullscreen = island.get("fullscreen").and_then(Value::as_str);
        if !matches!(fullscreen, Some("hide" | "mini" | "show")) {
            let fullscreen = if avoid.as_ref().and_then(Value::as_bool) == Some(false) {
                "show"
            } else if mini.as_ref().and_then(Value::as_bool) == Some(true) {
                "mini"
            } else {
                "hide"
            };
            island.insert("fullscreen".into(), json!(fullscreen));
        }
        if avoid.is_some() {
            if let Some(offset) = island.get("offset").and_then(Value::as_f64) {
                // JavaScript Math.round rounds negative half steps toward positive infinity.
                let adjusted = (offset * 0.45 + 0.5).floor().clamp(-45., 45.) as i64;
                island.insert("offset".into(), json!(adjusted));
            }
        }
    }
    // fpsCap accepts both the string "auto" and numeric caps. Preserve numbers
    // before fill() repairs mismatched types against the string default.
    let fps_cap = s["island"]["fpsCap"].as_u64().filter(|n| matches!(n,30|60|120|165));
    let d = defaults(width);
    // The M1 placeholders had no consent bit and no user-facing controls.
    if let Some(ext)=s["extensions"].as_object_mut(){
        for k in ["bilibili","translate","ai_quota"]{
            if ext.get(k).is_some_and(|p|!p["consented"].is_boolean()){ext.remove(k);}
        }
    }
    fill(&mut s, &d);
    if s["settings"]["barRenderer"]!="webview"{s["settings"]["barRenderer"]=json!("native");}
    if let Some(cap) = fps_cap { s["island"]["fpsCap"] = json!(cap); }
    normalize_extensions(&mut s, &d)?;
    if !PRESETS.contains(&string(&s["preset"])) {
        s["preset"] = json!("sand");
    }
    check_widgets(&mut s, false, repairs)?;
    check_widgets(&mut s, true, repairs)?;
    for w in s["widgets"].as_array_mut().into_iter().flatten() {
        fill(&mut w["s"], &d["widgets"][0]["s"]);
        if !w["s"]["preset"].is_null() && !PRESETS.contains(&string(&w["s"]["preset"])) {
            w["s"]["preset"] = json!("sand")
        }
    }
    let tb = &mut s["tb"];
    if tb["fill"] == "blur" {
        tb["fill"] = json!("translucent")
    }
    match string(&tb["style"]) {
        "neu" => tb["style"] = json!("classic"),
        "mono" => tb["style"] = json!("dark"),
        s if !PRESETS.contains(&s) => {
            tb["style"] = json!("sand");
            tb["fill"] = json!("translucent");
            tb["op"] = json!(78);
            tb["c1"] = json!("#f3ece0")
        }
        _ => {}
    }
    let mut ids = HashSet::new();
    let todos = s["todos"].as_array_mut().ok_or_else(|| invalid("待办列表无效"))?;
    todos.retain(Value::is_object);
    for (i, t) in todos.iter_mut().enumerate() {
        let id = string(&t["id"]);
        if id.is_empty() || !ids.insert(id.to_owned()) {
            let mut id = format!("rust-{}-{i}", now());
            while !ids.insert(id.clone()) {
                id.push('_')
            }
            t["id"] = json!(id);
        }
    }
    let i = &mut s["island"];
    i["mailboxes"] = crate::mailbox::sanitize(&i["mailboxes"]);
    for (k, min, max) in [
        ("liquidFusion", 0, 100),
        ("scale", 80, 135),
        ("gap", 0, 24),
        ("offset", -45, 45),
        ("op", 20, 100),
        ("delay", 100, 800),
        ("cycleSeconds", 2, 60),
        ("thickness", 3, 8),
    ] {
        i[k] = json!(i[k]
            .as_i64()
            .or_else(|| d["island"][k].as_i64()).ok_or_else(|| invalid("灵动岛默认值无效"))?
            .clamp(min, max));
    }
    let mut paths = HashSet::new();
    let shelf = i["shelf"].as_array_mut().ok_or_else(|| invalid("中转站列表无效"))?;
    shelf.retain(|e| local(string(&e["p"])).is_some() && paths.insert(key(string(&e["p"]))));
    shelf.truncate(24);
    Ok(s)
}
pub fn atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic(path, data, true)
}
pub(crate) fn write_atomic(path: &Path, data: &[u8], replace: bool) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("缺少目录"))?;
    fs::create_dir_all(parent)?;
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = parent.join(format!(".xingxu-{}-{}-{sequence}.tmp", std::process::id(), now()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let saved = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        if replace {
            fs::rename(&tmp, path)
        } else {
            let ok = unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(
                crate::native::wide(&tmp).as_ptr(), crate::native::wide(path).as_ptr()) };
            if ok != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
        }
    })();
    if saved.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    saved
}
const MAX_CONFIG: usize = 64 * 1024 * 1024;
fn checked_config_len(bytes: usize) -> io::Result<()> {
    if bytes > MAX_CONFIG {Err(invalid("配置超过 64 MiB，原文件已保留"))} else {Ok(())}
}
fn write_config(path:&Path,state:&Value)->io::Result<()> {
    public_config(state)?;
    let bytes=serde_json::to_vec_pretty(state)?;
    checked_config_len(bytes.len())?;
    atomic(path,&bytes)
}
pub fn read(path: &Path, width: i32) -> io::Result<Value> {
    if fs::metadata(path)?.len() > MAX_CONFIG as u64 {
        return Err(invalid("配置文件过大"));
    }
    let raw = fs::read_to_string(path)?;
    migrate(
        serde_json::from_str(raw.trim_start_matches('\u{feff}'))?,
        width,
    )
}
// Last line of defence for command handlers bypassing import normalisation.
// Check field names, never content (a user's note may legitimately say "token").
fn public_config(value: &Value) -> io::Result<()> {
    match value {
        Value::Object(map) => for (key, v) in map {
            if matches!(key.to_ascii_lowercase().replace(['-', '_'], "").as_str(),
                "cookie" | "cookies" | "sessioncookie" | "sessdata" | "bilijct" | "apikey" | "secret" |
                "clientsecret" | "authorization" | "password" | "token" | "accesstoken" | "refreshtoken") {
                return Err(invalid("配置中含有凭据字段，请通过凭据库保存"));
            }
            public_config(v)?;
        },
        Value::Array(items) => for v in items { public_config(v)?; },
        _ => {}
    }
    Ok(())
}
pub fn save(dir: &Path, s: &Value) -> io::Result<()> {
    write_config(&dir.join("config.json"),s)
}
const RECOVERY_FILE: &str = "config.recovery.json";

pub fn damaged(err: &io::Error) -> bool {
    matches!(err.kind(), io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof)
}

pub fn read_startup(dir: &Path, width: i32) -> io::Result<(Value, bool)> {
    match read(&dir.join("config.json"), width) {
        Ok(state) => Ok((state, false)),
        Err(err) if damaged(&err) => {
            let state = match read(&dir.join(RECOVERY_FILE), width) {
                Ok(saved) => saved,
                Err(err) if err.kind() == io::ErrorKind::NotFound || damaged(&err) => defaults(width),
                Err(err) => return Err(err),
            };
            Ok((state, true))
        }
        Err(err) => Err(err),
    }
}

pub fn save_recovery(dir: &Path, state: &Value) -> io::Result<()> {
    write_config(&dir.join(RECOVERY_FILE),state)
}

pub fn finish_recovery(dir: &Path, state: &Value) -> io::Result<()> {
    let mut original = fs::File::open(dir.join("config.json"))?;
    let backup = dir.join(format!("config.damaged-{}-{}.json", now(), std::process::id()));
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(backup)?;
    io::copy(&mut original, &mut out)?;
    out.sync_all()?;
    drop(out);
    drop(original);
    save(dir, state)?;
    let _ = fs::remove_file(dir.join(RECOVERY_FILE));
    Ok(())
}
pub fn copy_legacy(dir: &Path, legacy: &Path, width: i32) -> io::Result<Value> {
    let mut s = read(&legacy.join("config.json"), width)?;
    fs::create_dir_all(dir)?;
    for folder in ["img", "icons", "lyrics", "fps"] {
        let from = legacy.join(folder);
        if !crate::asset_cache::plain(&from, true) {
            continue;
        }
        for file in fs::read_dir(&from)? {
            let f = file?;
            if !f.file_type()?.is_file() {
                continue;
            }
            let p = f.path();
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let allowed = match folder {
                "lyrics" => ext == "lrc",
                "fps" => ext == "json",
                _ => matches!(
                    ext.as_str(),
                    "jpg"
                        | "jpeg"
                        | "png"
                        | "gif"
                        | "webp"
                        | "bmp"
                        | "avif"
                        | "ico"
                        | "svg"
                        | "apng"
                ),
            };
            if !allowed {
                continue;
            }
            let dest = crate::asset_cache::private_folder(dir, folder)?.join(f.file_name());
            if !dest.exists() {
                write_atomic(&dest, &fs::read(p)?, false)?;
            }
        }
    }
    backup::relocate(&mut s, legacy, dir)?;
    Ok(s)
}
pub(crate) fn native_bar_view(s:&Value)->Value{
    let total=list(&s["todos"]).iter().filter(|t|t["d"]!=true).count();
    json!({"tbw":s["tbw"],"tbOff":s["tbOff"],"tb":s["tb"],"on":s["on"],"ly":s["ly"],
        "settings":{"city":s["settings"]["city"]},"todoCount":total})
}
pub fn view(s: &Value, role: &str) -> Value {
    if role != "island" {
        let mut state = s.clone();
        if role != "cc" {
            if let Some(i) = state.get_mut("island").and_then(Value::as_object_mut) { i.remove("mailboxes"); }
        }
        return state;
    }
    let mut island = s["island"].clone();
    if let Some(i) = island.as_object_mut() { i.remove("mailboxes"); }
    json!({"preset":s["preset"],"todos":s["todos"],"ly":s["ly"],"settings":{"city":s["settings"]["city"]},"island":island})
}
pub fn known(s: &Value, p: &str) -> bool {
    let k = key(p);
    let same = |v: &Value| key(string(&v["p"])) == k;
    list(&s["island"]["shelf"]).iter().any(same)
        || list(&s["widgets"])
            .iter()
            .any(|w| same(&w["link"]) || list(&w["items"]).iter().any(same))
}
pub fn save_image(dir: &Path, data: &str) -> io::Result<String> {
    let (head, body) = data
        .split_once(",")
        .ok_or_else(|| invalid("图片格式错误"))?;
    let ext = match head {
        "data:image/png;base64" => "png",
        "data:image/jpeg;base64" => "jpg",
        "data:image/gif;base64" => "gif",
        "data:image/webp;base64" => "webp",
        "data:image/avif;base64" => "avif",
        "data:image/bmp;base64" => "bmp",
        _ => return Err(invalid("不支持此图片格式")),
    };
    if body.len() > 32 * 1024 * 1024 {
        return Err(invalid("图片过大"));
    }
    let bytes = STANDARD.decode(body).map_err(|_| invalid("图片编码无效"))?;
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let file = crate::asset_cache::private_folder(dir, "img")?
        .join(format!("{:016x}.{ext}", hash.finish()));
    atomic(&file, &bytes)?;
    url::Url::from_file_path(file).map(|u| u.to_string()).map_err(|_| invalid("图片路径无效"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_updates_preserve_concurrent_edits_and_size_boundary() {
        assert!(checked_config_len(64*1024*1024).is_ok());
        assert!(checked_config_len(64*1024*1024+1).is_err());
        let old=json!({"todos":[{"id":"a","t":"old","d":false},{"id":"b"}]});
        let new=json!({"todos":[{"id":"a","t":"new","d":false}]});
        let live=json!({"preset":"dark","todos":[{"id":"a","t":"old","d":true},{"id":"b"},{"id":"c"}]});
        assert_eq!(merge(&old,&new,&live),json!({"preset":"dark","todos":[{"id":"a","t":"new","d":true},{"id":"c"}]}));
        let rows=json!([{"id":"x","a":1},{"id":"x","a":2}]);
        assert_eq!(merge(&json!([]),&json!([{"id":"x"}]),&rows),json!([{"id":"x","a":1}]));
    }
    #[test]
    fn secrets_never_reach_config_recovery_or_export() {
        let dir = std::env::temp_dir().join(format!("xingxu-config-guard-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let mut state = defaults(1920);
        state["settings"]["description"] = json!("cookie token api_key");
        save(&dir, &state).unwrap();
        let original = fs::read(dir.join("config.json")).unwrap();
        for key in ["Cookie", "SESSION_COOKIE", "SESSDATA", "bili_jct", "apiKey", "API-KEY", "access_token", "refreshToken", "authorization"] {
            state["extensions"]["translate"]["profiles"] = json!([{(key):"fixture-plaintext"}]);
            assert!(save(&dir, &state).is_err());
            assert!(save_recovery(&dir, &state).is_err());
            assert!(backup::export(&dir.join("export.json"), &dir, &state, false).is_err());
            assert_eq!(fs::read(dir.join("config.json")).unwrap(), original);
            assert!(!dir.join(RECOVERY_FILE).exists() && !dir.join("export.json").exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn migrate_preserves_legacy_widgets_mail_and_themes() {
        // Optional real-world fixture is read only. No addresses, paths or tokens
        // are ever printed on a mismatch. The normal suite uses synthetic data.
        let old = if let Some(path) = std::env::var_os("XINGXU_M1_CONFIG_FIXTURE") {
            let raw = fs::read(path).unwrap();
            serde_json::from_slice::<Value>(&raw).unwrap()
        } else {
            let mut s = defaults(1920);
            s["widgets"] = Value::Array((0..15).map(|n| {
                let mut widget = s["widgets"][0].clone();
                widget["id"] = json!(format!("widget-{n}"));
                widget["vis"] = json!(true);
                widget["x"] = json!(n*40);
                widget
            }).collect());
            s["island"]["mailboxes"] = json!([
                {"id":"mail_a","email":"a@example.test","host":"imap.example.test","port":993,"enabled":true},
                {"id":"mail_b","email":"b@example.test","host":"imap.example.test","port":993,"enabled":false}
            ]);
            s.as_object_mut().unwrap().remove("extensions");
            for field in ["renderer", "fpsCap", "liquidFusion", "weatherView"] {
                s["island"].as_object_mut().unwrap().remove(field);
            }
            s
        };
        let loaded = migrate(old.clone(),1920).unwrap();
        assert_eq!(list(&loaded["widgets"]).iter().filter(|w| w["vis"] == true).count(),15);
        assert_eq!(list(&loaded["island"]["mailboxes"]).len(),2);
        assert!(loaded["island"]["mailboxes"] == old["island"]["mailboxes"]);
        assert!(loaded["widgets"] == old["widgets"]);
        assert!(loaded["tbw"] == old["tbw"]);
        public_config(&loaded).unwrap();
        assert!(migrate(loaded.clone(),1920).unwrap() == loaded);
        for preset in PRESETS {
            let mut s = loaded.clone();
            s["preset"] = json!(preset);
            assert_eq!(migrate(s,1920).unwrap()["preset"],preset);
        }
    }
    #[test]
    fn compatible_render_settings_and_disabled_extensions() {
        let old = json!({"v":1,"settings":{},"widgets":[],"island":{"form":"notch"}});
        let base = migrate(old,1920).unwrap();
        assert_eq!(base["island"]["renderer"],"native");
        assert_eq!(base["settings"]["barRenderer"],"native");
        assert_eq!(base["island"]["fpsCap"],"auto");
        assert_eq!(base["island"]["liquidFusion"],100);
        assert_eq!(base["island"]["form"],"notch");
        for k in ["privacy","bilibili","translate","notify","ai_quota"] {
            assert_eq!(base["extensions"][k]["enabled"],false);
        }
        for k in ["privacyAlerts","bilibiliAlerts","translateAlerts","notifyAlerts","aiQuotaAlerts"] {
            assert_eq!(base["island"][k],false);
        }
        for cap in [json!("auto"),json!(30),json!(60),json!(120),json!(165)] {
            let mut s = base.clone();
            s["island"]["fpsCap"]=cap;
            s["island"]["renderer"]=json!("webview");
            s["island"]["liquidFusion"]=json!(0);
            assert_eq!(migrate(s.clone(),1920).unwrap(),s);
        }
        let mut s=base.clone();
        s["island"]["fpsCap"]=json!("165");
        s["island"]["renderer"]=json!("unknown");
        s["island"]["liquidFusion"]=json!(200);
        s["extensions"]["bilibili"]=json!({"cookie":"fixture-plaintext","pollSeconds":12});
        s["extensions"]["translate"]=json!({"apiKey":"fixture-plaintext","enabled":"yes"});
        s["extensions"]["ai_quota"]=json!({"cards":[{"token":"fixture-plaintext"}]});
        s["extensions"]["notify"]["apps"]=json!([{"secret":"fixture-plaintext"}]);
        let clean=migrate(s,1920).unwrap();
        assert_eq!(clean,base);
        assert!(!clean.to_string().contains("fixture-plaintext"));
    }
    #[test]
    fn removed_senders_do_not_enable_another_app_or_reset_other_preferences(){
        let mut s=defaults(1920);
        s["extensions"]["notify"]=json!({"enabled":true,"consented":true,"dnd":true,
            "muteFullscreen":false,"apps":["QQ","WeChat","Outlook","Custom.App!Main"]});
        s["island"]["notifyAlerts"]=json!(true);
        s["island"]["fpsCap"]=json!(60);
        let mut expected=s.clone();
        expected["extensions"]["notify"]["apps"]=json!(["Outlook","Custom.App!Main"]);
        assert_eq!(migrate(s.clone(),1920).unwrap(),expected);
        s["extensions"]["notify"]["apps"]=json!(["QQ","WeChat","Tencent.QQ","WEIXIN.EXE"]);
        expected["extensions"]["notify"]["apps"]=json!([]);
        expected["extensions"]["notify"]["enabled"]=json!(false);
        expected["extensions"]["notify"]["consented"]=json!(false);
        expected["island"]["notifyAlerts"]=json!(false);
        let clean=migrate(s,1920).unwrap();
        assert_eq!(clean,expected);
        assert_eq!(migrate(clean,1920).unwrap(),expected);
    }
    #[test]
    fn import_repairs_geometry_and_ids_once_and_rejects_unknown_types() {
        let mut s = defaults(1920);
        s["widgets"] = json!([
            {"type":"photo","id":"a","x":-5.5,"y":0,"w":102.4,"h":132.8},
            {"type":"photo","id":"a","x":900000,"y":"bad","w":-1,"h":90000},
            {"type":"folder","id":"","items":[{"p":"keep"},null]},
            null
        ]);
        s["tbw"] = json!([
            {"type":"notify","id":"b","width":0},
            {"type":"date","id":"b","width":-1}
        ]);
        let mut repairs = Repairs::default();
        let mut result = migrate_checked(s, 1920, &mut repairs).unwrap();
        assert!(repairs.summary().is_some());
        assert_eq!((repairs.identifiers, repairs.geometry, repairs.entries), (3, 3, 2));
        let widgets = list(&result["widgets"]);
        assert_eq!(widgets.len(), 3);
        assert_eq!(widgets[0]["id"], "a");
        assert_eq!(widgets[0]["x"], -5.5);
        assert_eq!(widgets[0]["w"], 102.4);
        assert_eq!(widgets[1]["w"], 300);
        assert_eq!(widgets[1]["x"], 24);
        assert_eq!(widgets[2]["items"], json!([{"p":"keep"}]));
        assert_eq!(widgets.iter().map(|w| string(&w["id"])).collect::<HashSet<_>>().len(), 3);
        assert_ne!(result["tbw"][0]["id"], result["tbw"][1]["id"]);
        assert_eq!(result["tbw"][1]["width"], 0);
        let mut clean = Repairs::default();
        assert_eq!(migrate_checked(result.clone(), 1920, &mut clean).unwrap(), result);
        assert!(clean.summary().is_none());
        result["widgets"][0]["type"] = json!("unsupported_widget");
        assert!(migrate(result, 1920).is_err());
    }
    #[test]
    fn earlier_island_avoidance_and_offset_migrate_once() {
        for (old, fullscreen, offset) in [
            (json!({"avoid":false,"offset":80}), "show", 36),
            (json!({"miniFps":true}), "mini", 0),
            (json!({"avoid":true,"miniFps":true,"offset":-50}), "mini", -22),
            (json!({"avoid":false,"miniFps":true,"fullscreen":"hide","offset":160}), "hide", 45),
            (json!({"offset":-40,"fullscreen":"show"}), "show", -40),
        ] {
            let input = json!({"v":1,"settings":{},"widgets":[],"island":old});
            let current = migrate(input, 1920).unwrap();
            assert_eq!(current["island"]["fullscreen"], fullscreen);
            assert_eq!(current["island"]["offset"], offset);
            assert!(current["island"].get("avoid").is_none());
            assert!(current["island"].get("miniFps").is_none());
            assert_eq!(migrate(current.clone(), 1920).unwrap(), current);
        }
    }
    #[test]
    fn damaged_configuration_survives_restart_and_explicit_recovery() {
        let dir = std::env::temp_dir().join(format!("xingxu-recovery-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config.json");
        let broken = br#"{"v":1,"widgets":"#;
        fs::write(&path, broken).unwrap();
        let (mut state, recovering) = read_startup(&dir, 1920).unwrap();
        assert!(recovering);
        assert_eq!(state, defaults(1920));
        state["preset"] = json!("jade");
        save_recovery(&dir, &state).unwrap();
        let (reopened, recovering) = read_startup(&dir, 1920).unwrap();
        assert!(recovering);
        assert_eq!(reopened["preset"], "jade");
        assert_eq!(fs::read(&path).unwrap(), broken);
        finish_recovery(&dir, &reopened).unwrap();
        let (real, recovering) = read_startup(&dir, 1920).unwrap();
        assert!(!recovering);
        assert_eq!(real, reopened);
        assert!(!dir.join(RECOVERY_FILE).exists());
        let backup = fs::read_dir(&dir).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("config.damaged-")).unwrap();
        assert_eq!(fs::read(backup.path()).unwrap(), broken);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn parallel_window_edits() {
        let old = json!({"todos":[{"id":"a","d":false}],"preset":"glass"});
        let view = json!({"todos":[{"id":"a","d":true}],"preset":"glass"});
        let live = json!({"todos":[{"id":"a","d":false},{"id":"b","d":false}],"preset":"sand"});
        let s = merge(&old, &view, &live);
        assert_eq!(s["preset"], "sand");
        assert_eq!(s["todos"][0]["d"], true);
        assert_eq!(s["todos"][1]["id"], "b");
    }
    #[test]
    fn compatibility() {
        let mut v = defaults(1920);
        v["preset"] = json!("gone");
        v["widgets"][0]["s"]["preset"] = Value::Null;
        v["tbw"][0]["type"] = json!("quick");
        v["island"]["mailboxes"] = json!([{"id":"private"}]);
        let v = migrate(v, 1920).unwrap();
        assert_eq!(v["preset"], "sand");
        assert!(v["widgets"][0]["s"]["preset"].is_null());
        assert_eq!(list(&v["tbw"]).len(), 2);
        assert!(view(&v, "island")["island"].get("mailboxes").is_none());
    }
    #[test]
    fn path_rules() {
        for p in [
            r"\\host\share\a",
            r"C:\NUL.txt",
            r"C:\a.jpg:hidden",
            r"C:\..\a",
        ] {
            assert!(local(p).is_none());
        }
        assert_ne!(key(r"C:\A\sample.txt"), key(r"C:\B\sample.txt"));
        assert!(local(r"C:\A\sample.txt").is_some());
    }
    #[test]
    fn migrate_local_profile_and_keep_source_intact() {
        let root =
            std::env::temp_dir().join(format!("xingxu-migrate-{}-{}", std::process::id(), now()));
        let old = root.join("旧配置");
        let new = root.join("Rust");
        let mut state = defaults(1920);
        let picture = old.join("img/样例.png");
        for (folder, file) in [
            ("img", "样例.png"),
            ("icons", "a.ico"),
            ("lyrics", "sample.lrc"),
            ("fps", "history.json"),
        ] {
            fs::create_dir_all(old.join(folder)).unwrap();
            fs::write(old.join(folder).join(file), file.as_bytes()).unwrap();
        }
        fs::write(old.join("mail-secrets.json"), b"fixture").unwrap();
        let original = url::Url::from_file_path(&picture).unwrap().to_string();
        state["widgets"][0]["photo"] = json!(original);
        save(&old, &state).unwrap();
        let migrated = copy_legacy(&new, &old, 1920).unwrap();
        save(&new, &migrated).unwrap();
        let dst = url::Url::parse(string(&migrated["widgets"][0]["photo"]))
            .unwrap()
            .to_file_path()
            .unwrap();
        assert_eq!(dst, new.join("img/样例.png"));
        assert_eq!(fs::read(dst).unwrap(), fs::read(picture).unwrap());
        assert_eq!(
            read(&old.join("config.json"), 1920).unwrap()["widgets"][0]["photo"],
            original
        );
        assert_eq!(read(&new.join("config.json"), 1920).unwrap(), migrated);
        for p in ["icons/a.ico", "lyrics/sample.lrc", "fps/history.json"] {
            assert_eq!(
                fs::read(old.join(p)).unwrap(),
                fs::read(new.join(p)).unwrap()
            );
        }
        assert!(!new.join("mail-secrets.json").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
