use crate::{config, shell};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

const GRACE: Duration = Duration::from_secs(120);
const MAX_ICON: u64 = 4 * 1024 * 1024;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
pub(crate) fn plain(path: &Path, folder: bool) -> bool {
    path.symlink_metadata().is_ok_and(|m| {
        m.file_attributes() & 0x400 == 0 && if folder { m.is_dir() } else { m.is_file() }
    })
}
pub fn private_folder(profile: &Path, name: &str) -> io::Result<PathBuf> {
    let folder = profile.join(name);
    if !plain(profile, true) {
        return Err(config::invalid("素材目录无效"));
    }
    fs::create_dir_all(&folder)?;
    if !plain(&folder, true) {
        return Err(config::invalid("素材目录不能是链接"));
    }
    Ok(folder)
}
fn icon_name(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(PNG) || bytes.len() as u64 > MAX_ICON {
        return None;
    }
    digest(bytes).map(|hash| hash + ".png")
}
pub(crate) fn digest(bytes: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let rc = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            bytes.len() as u32,
            hash.as_mut_ptr(),
            32,
        )
    };
    if rc < 0 {
        return None;
    }
    Some(hash.iter().map(|v| format!("{v:02x}")).collect())
}
fn as_path(s: &str) -> Option<PathBuf> {
    if !s.starts_with("file:///") {
        return None;
    }
    url::Url::parse(s).ok()?.to_file_path().ok()
}
fn managed(name: &str, icons: bool) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    let hex = stem.bytes().all(|c| c.is_ascii_hexdigit());
    if icons {
        return stem.len() == 64 && hex && ext == "png";
    }
    matches!(
        ext,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "avif" | "ico" | "apng" | "svg"
    ) && (matches!(stem.len(), 16 | 64) && hex
        || stem.strip_prefix("custom_").is_some_and(|id| id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()))
        || (9..=11).contains(&stem.len())
            && stem.starts_with('k')
            && stem[1..]
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}
fn owned_icon(profile: &Path, src: &Value) -> Option<PathBuf> {
    let p = as_path(src.as_str()?)?;
    let folder = profile.join("icons");
    if !p
        .parent()?
        .as_os_str()
        .eq_ignore_ascii_case(folder.as_os_str())
        || !managed(p.file_name()?.to_str()?, true)
        || !plain(&folder, true)
        || !plain(&p, false)
    {
        return None;
    }
    Some(p)
}
pub(crate) fn visit_items(v: &mut Value, mut visit: impl FnMut(&mut Value)) {
    if let Some(items) = v.pointer_mut("/island/shelf").and_then(Value::as_array_mut) {
        for item in items {
            visit(item);
        }
    }
    if let Some(widgets) = v["widgets"].as_array_mut() {
        for w in widgets {
            match w["type"].as_str() {
                Some("photo") => {
                    if let Some(link) = w.get_mut("link") {
                        visit(link);
                    }
                }
                Some("folder" | "organizer" | "launch") => {
                    if let Some(items) = w["items"].as_array_mut() {
                        for item in items {
                            visit(item);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
type Snapshot=Vec<(PathBuf, u64, std::time::SystemTime)>;
fn history_stamp(dir:&Path)->io::Result<Snapshot>{
    let files=match fs::read_dir(dir){
        Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(vec![]),
        other=>other?,
    };
    if !plain(dir,true){return Err(config::invalid("历史目录无效"))}
    let mut result=vec![];
    for file in files {
        let path=file?.path();
        if path.extension().is_some_and(|s|s.eq_ignore_ascii_case("json")){
            if !plain(&path,false){return Err(config::invalid("历史记录无效"))}
            let meta=path.metadata()?;
            result.push((path,meta.len(),meta.modified()?));
        }
    }
    result.sort_unstable();
    Ok(result)
}

struct Scan {
    history:Option<Snapshot>,
    references:HashSet<String>,
    candidates:Vec<(bool,String,PathBuf,std::time::SystemTime)>,
}
impl Scan {
    // The worker only lists candidates. Deletion is serialized with edits and undo.
    fn collect(profile:&Path)->Self{
        let fps=profile.join("fps");
        let mut names=HashSet::new();
        let history=history_stamp(&fps).ok().filter(|_|history_refs(&fps,&mut names).is_ok());
        let mut candidates=vec![];
        for (folder,icons) in [("img",false),("icons",true)] {
            let dir=profile.join(folder);
            if (icons&&history.is_none()) || !plain(profile,true) || !plain(&dir,true){continue}
            let Ok(entries)=fs::read_dir(dir) else{continue};
            for entry in entries.flatten(){
                let name=entry.file_name().to_string_lossy().to_ascii_lowercase();
                if !managed(&name,icons) || !plain(&entry.path(),false){continue}
                if let Ok(modified)=entry.metadata().and_then(|m|m.modified()){
                    candidates.push((icons,name,entry.path(),modified));
                }
            }
        }
        Self{history,references:names,candidates}
    }
}
#[derive(Default)]
pub struct Cache {
    scan: Option<std::thread::JoinHandle<Scan>>,
    pending: HashMap<String, Instant>,
    next: Option<Instant>,
}
impl Cache {
    pub fn changed(&mut self) {
        self.next = Some(Instant::now() + Duration::from_secs(2));
    }
    pub fn protect(&mut self, url: &str) {
        if let Some(name) =
            as_path(url).and_then(|p| Some(p.file_name()?.to_str()?.to_ascii_lowercase()))
        {
            self.pending.insert(name, Instant::now());
            self.changed();
        }
    }
    fn store(&mut self, profile: &Path, png: &[u8]) -> Option<String> {
        let name = icon_name(png)?;
        let file = private_folder(profile, "icons").ok()?.join(name);
        if file.symlink_metadata().is_ok() {
            if !plain(&file, false) {
                return None;
            }
            if file.metadata().ok()?.len() != png.len() as u64 || fs::read(&file).ok()? != png {
                config::atomic(&file, png).ok()?;
            }
        } else {
            config::atomic(&file, png).ok()?;
        }
        let url = url::Url::from_file_path(file).ok()?.to_string();
        self.protect(&url);
        Some(url)
    }
    pub fn entry(&mut self, profile: &Path, path: &str) -> Value {
        if let Some(large) = shell::icon_png(path, 128).and_then(|png| self.store(profile, &png)) {
            let small = shell::icon_png(path, 48)
                .and_then(|png| self.store(profile, &png))
                .unwrap_or_else(|| large.clone());
            json!({"icon":large,"icon48":small,"iconVersion":3})
        } else {
            let icon = shell::icon(path);
            json!({"icon":icon,"icon48":icon,"iconVersion":1})
        }
    }
    pub fn refresh(&mut self, profile: &Path, state: &mut Value) {
        let mut entries = HashMap::new();
        visit_items(state, |item| {
            if !item.is_object() {
                return;
            }
            for key in ["icon", "icon48"] {
                if let Some(src) = item[key]
                    .as_str()
                    .and_then(|s| s.strip_prefix("data:image/png;base64,"))
                {
                    if src.len() <= (MAX_ICON as usize * 4).div_ceil(3) + 4 {
                        if let Some(url) = STANDARD
                            .decode(src)
                            .ok()
                            .and_then(|b| self.store(profile, &b))
                        {
                            item[key] = json!(url);
                        }
                    }
                }
            }
            let cached = owned_icon(profile, &item["icon"]).is_some();
            if cached
                && item["iconVersion"].as_u64().unwrap_or(0) >= 3
                && (item["icon48"].as_str().unwrap_or("").is_empty()
                    || owned_icon(profile, &item["icon48"]).is_some())
            {
                return;
            }
            let Some(path) = item["p"].as_str().and_then(config::local) else {
                return;
            };
            let path = path.to_string_lossy();
            let entry = entries.entry(config::key(&path)).or_insert_with(|| {
                if Path::new(path.as_ref()).exists() {
                    self.entry(profile, &path)
                } else {
                    Value::Null
                }
            });
            if entry["icon"].as_str().is_some_and(|s| !s.is_empty())
                && (!cached || entry["iconVersion"] == 3)
            {
                for k in ["icon", "icon48", "iconVersion"] {
                    item[k] = entry[k].clone();
                }
            }
        });
    }
    pub fn tick(&mut self, profile: &Path, state: &Value, live_fps: &Value) {
        if self.next.is_none_or(|t| t > Instant::now()) {return}
        if self.scan.is_none(){
            let root=profile.to_owned();
            self.scan=std::thread::Builder::new().name("asset-scan".into())
                .spawn(move||Scan::collect(&root)).ok();
            if self.scan.is_none(){self.changed();}
            return
        }
        if self.scan.as_ref().is_some_and(|t|t.is_finished()) { self.finish_scan(profile,state,live_fps); }
    }
    fn finish_scan(&mut self,profile:&Path,state:&Value,live_fps:&Value){
        let Some(Ok(scan))=self.scan.take().map(|s|s.join()) else{self.changed();return};
        let mut refs=scan.references;
        references(state,&mut refs);
        references(live_fps,&mut refs);
        let same=scan.history.is_some() && history_stamp(&profile.join("fps")).ok()==scan.history;
        self.pending.retain(|name,t|!refs.contains(name)&&t.elapsed()<GRACE);
        self.next=self.pending.values().min().map(|t|*t+GRACE);
        if !plain(profile,true){return}
        for (icon,name,path,modified) in scan.candidates {
            if (icon&&!same) || refs.contains(&name) || self.pending.contains_key(&name){continue}
            if path.parent().is_some_and(|p|plain(p,true)) && plain(&path,false)
                && path.metadata().and_then(|m|m.modified()).ok()==Some(modified){
                let _=fs::remove_file(path);
            }
        }
    }
}
fn references(value: &Value, names: &mut HashSet<String>) {
    match value {
        Value::String(s) => {
            if let Some(file) = as_path(s) {
                if let Some(name) = file.file_name().and_then(|v| v.to_str()) {
                    names.insert(name.to_ascii_lowercase());
                }
            } else if !s.contains(['/', '\\']) && s.len() <= 70 {
                let name = s.to_ascii_lowercase();
                if managed(&name, false) || managed(&name, true) {
                    names.insert(name);
                }
            }
        }
        Value::Array(rows) => {
            for row in rows {
                references(row, names);
            }
        }
        Value::Object(obj) => {
            for row in obj.values() {
                references(row, names);
            }
        }
        _ => {}
    }
}
fn history_refs(dir: &Path, names: &mut HashSet<String>) -> io::Result<()> {
    let files = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    if !plain(dir, true) {
        return Err(config::invalid("历史目录无效"));
    }
    for f in files {
        let p = f?.path();
        if !p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        if !plain(&p, false) || p.metadata()?.len() > 4 * 1024 * 1024 {
            return Err(config::invalid("历史记录无效"));
        }
        references(&serde_json::from_slice(&fs::read(p)?)?, names);
    }
    Ok(())
}
pub fn export(profile: &Path, state: &mut Value) {
    visit_items(state, |item| {
        for k in ["icon", "icon48"] {
            if let Some(p) = owned_icon(profile, &item[k]) {
                if p.metadata().is_ok_and(|m| m.len() <= MAX_ICON) {
                    if let Ok(bytes) = fs::read(&p) {
                        if icon_name(&bytes).as_deref() == p.file_name().and_then(|n| n.to_str()) {
                            item[k] =
                                json!(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reclaim_only_unreferenced_managed_assets_after_grace() {
        let profile = std::env::temp_dir().join(format!("xingxu-cache-{}", std::process::id()));
        fs::create_dir_all(&profile).unwrap();
        let img = private_folder(&profile, "img").unwrap();
        let icons = private_folder(&profile, "icons").unwrap();
        let fps = private_folder(&profile, "fps").unwrap();
        let keep = "kmf123456.jpg";
        let stale = "deadbeefdeadbeef.png";
        let pending = "f000000000000000.jpg";
        let sticker = "custom_a123456789abcdefa123456789abcdef.svg";
        let stale_sticker = "custom_b123456789abcdefa123456789abcdef.apng";
        let file_icon = icons.join(format!("{}.png", "a".repeat(64)));
        for name in [keep, stale, pending, sticker, stale_sticker, "my-own-photo.jpg"] {
            fs::write(img.join(name), b"photo").unwrap();
        }
        fs::write(&file_icon, b"icon").unwrap();
        let state = json!({"widgets":[{"s":{"img":url::Url::from_file_path(profile.join("legacy").join(keep)).unwrap().to_string()}}],"island":{"customStickers":[{"src":url::Url::from_file_path(img.join(sticker)).unwrap().to_string()}]}});
        let mut cache = Cache::default();
        cache.protect(
            url::Url::from_file_path(img.join(pending))
                .unwrap()
                .as_str(),
        );
        let history = fps.join("history.json");
        fs::write(&history, b"invalid json").unwrap();
        cache.next = Some(Instant::now());
        cache.tick(&profile, &state, &Value::Null);
        cache.finish_scan(&profile, &state, &Value::Null);
        assert!(
            file_icon.exists()
                && img.join(keep).exists()
                && img.join(pending).exists()
                && img.join("my-own-photo.jpg").exists()
        );
        assert!(!img.join(stale).exists());
        assert!(img.join(sticker).exists());
        assert!(!img.join(stale_sticker).exists());
        fs::write(
            &history,
            serde_json::to_vec(
                &json!({"icon":url::Url::from_file_path(&file_icon).unwrap().to_string()}),
            )
            .unwrap(),
        )
        .unwrap();
        cache.pending.get_mut(pending).map(|t| *t -= GRACE).unwrap();
        cache.next = Some(Instant::now());
        cache.tick(&profile, &state, &Value::Null);
        cache.finish_scan(&profile, &state, &Value::Null);
        assert!(file_icon.exists() && !img.join(pending).exists());
        fs::remove_file(history).unwrap();
        cache.next = Some(Instant::now());
        cache.tick(&profile, &state, &Value::Null);
        cache.finish_scan(&profile, &state, &Value::Null);
        assert!(!file_icon.exists());
        fs::remove_dir_all(profile).unwrap();
    }
    #[test]
    fn import_export_organizer_icons_and_retain_missing_target() {
        let profile = std::env::temp_dir().join(format!("xingxu-icons-{}", std::process::id()));
        fs::create_dir_all(&profile).unwrap();
        let path = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap()
            .join("System32/notepad.exe");
        let item = json!({"p":path,"iconVersion":1,"icon":""});
        let mut state = json!({"widgets":[{"type":"organizer","items":[item.clone(),item,{"p":"C:\\Missing-XingXu-QA\\a","icon":"previous"}]}]});
        let mut cache = Cache::default();
        unsafe {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        cache.refresh(&profile, &mut state);
        let rows = &state["widgets"][0]["items"];
        assert_eq!(rows[0], rows[1]);
        assert_eq!(rows[2]["icon"], "previous");
        assert_eq!(rows[0]["iconVersion"], 3);
        let saved = state.clone();
        for field in ["icon", "icon48"] {
            assert!(owned_icon(&profile, &rows[0][field]).is_some());
        }
        export(&profile, &mut state);
        assert!(state["widgets"][0]["items"][0]["icon"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        cache.refresh(&profile, &mut state);
        assert_eq!(saved, state);
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
        fs::remove_dir_all(profile).unwrap();
    }
}
