//! Fully portable configuration backups. Only assets referenced by the UI and
//! user-bound lyrics belong here. Never walk or serialize the credential store.
use super::{atomic, invalid, local, migrate_checked, now, save, string, write_atomic, Repairs};
use crate::asset_cache::{self, digest, plain, private_folder};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};
use url::Url;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

const MIB: usize = 1024 * 1024;
const MAX_ARCHIVE: usize = 256 * MIB;
use super::MAX_CONFIG;
const MAX_IMG: usize = 32 * MIB;
const MAX_LRC: usize = 2 * MIB;
const REFERENCE: &str = "xingxu-asset:";

fn read_asset(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !plain(path, false)
        || !path.parent().is_some_and(|dir| plain(dir, true))
        || path.metadata()?.len() > limit as u64
    {
        return Err(invalid("找不到素材文件，或文件超出大小限制"));
    }
    Ok(fs::read(path)?)
}

fn same_parent(path: &Path, root: &Path) -> bool {
    path.parent()
        .is_some_and(|parent| parent.as_os_str().eq_ignore_ascii_case(root.as_os_str()))
}

fn local_url(src: &str) -> Option<PathBuf> {
    if !src.starts_with("file:///") {
        return None;
    }
    let path = Url::parse(src).ok()?.to_file_path().ok()?;
    local(path.to_str()?)
}

fn as_url(path: &Path, source: &str) -> io::Result<String> {
    let mut url = Url::from_file_path(path).map_err(|_| invalid("图片路径无效"))?;
    if let Ok(previous) = Url::parse(source) {
        url.set_query(previous.query());
        url.set_fragment(previous.fragment());
    }
    Ok(url.to_string())
}

fn visit_media(
    state: &mut Value,
    mut visit: impl FnMut(&str, &str) -> io::Result<Option<String>>,
) -> io::Result<()> {
    let mut field = |name: &str, v: Option<&mut Value>| -> io::Result<()> {
        if let Some(Value::String(s)) = v {
            if let Some(next) = visit(name, s)? {
                *s = next;
            }
        }
        Ok(())
    };
    field("img", state.pointer_mut("/settings/frostImg"))?;
    if let Some(stickers) = state
        .pointer_mut("/island/customStickers")
        .and_then(Value::as_array_mut)
    {
        for sticker in stickers {
            field("img", sticker.get_mut("src"))?;
        }
    }
    if let Some(widgets) = state["widgets"].as_array_mut() {
        for widget in widgets {
            field("img", widget.pointer_mut("/s/img"))?;
            field("img", widget.get_mut("photo"))?;
        }
    }
    let mut result = Ok(());
    asset_cache::visit_items(state, |item| {
        for key in ["icon", "icon48"] {
            if result.is_ok() {
                result = field("icons", item.get_mut(key));
            }
        }
    });
    result
}

fn checksum(bytes: &[u8]) -> io::Result<String> {
    digest(bytes).ok_or_else(|| invalid("无法计算素材校验值"))
}
fn store_exact(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if !path.try_exists()? {
        write_atomic(path, bytes, false)?;
    }
    if read_asset(path, MAX_IMG)? != bytes {
        return Err(invalid("本地存在同名不同内容的素材，已保留原文件"));
    }
    Ok(())
}

fn extension(p: &Path) -> io::Result<String> {
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "avif" | "apng" | "svg" | "ico"
    ) {
        return Err(invalid("配置内含不支持的图片格式"));
    }
    Ok(ext)
}

// A matching filename alone isn't evidence that a file belongs to a widget.
pub(super) fn relocate(state: &mut Value, old: &Path, new: &Path) -> io::Result<bool> {
    let mut changed = false;
    visit_media(state, |folder, src| {
        let Some(original) = local_url(src) else {
            return Ok(None);
        };
        if !same_parent(&original, &old.join(folder)) || !original.try_exists()? {
            return Ok(None);
        }
        let ext = extension(&original)?;
        let bytes = read_asset(&original, MAX_IMG)?;
        let dir = private_folder(new, folder)?;
        let mut dest = dir.join(
            original
                .file_name()
                .ok_or_else(|| invalid("图片文件名无效"))?,
        );
        if dest.try_exists()? && read_asset(&dest, MAX_IMG)? != bytes {
            dest = dir.join(format!("{}.{ext}", checksum(&bytes)?));
        }
        store_exact(&dest, &bytes)?;
        changed = true;
        Ok(Some(as_url(&dest, src)?))
    })?;
    Ok(changed)
}

pub fn repair_legacy(profile: &Path, old: &Path, state: &mut Value) -> io::Result<()> {
    let mut updated = state.clone();
    if relocate(&mut updated, old, profile)? {
        // Persist only path changes. Missing defaults or other legacy settings
        // normalized in memory should not be rewritten merely by starting the app.
        let file = profile.join("config.json");
        if file.try_exists()? {
            let raw = fs::read_to_string(&file)?;
            let mut persisted: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;
            if !relocate(&mut persisted, old, profile)? {
                return Err(invalid("配置在迁移过程中已变更，请重新启动后重试"));
            }
            save(profile, &persisted)?;
        } else {
            save(profile, &updated)?;
        }
        *state = updated;
    }
    Ok(())
}

fn valid_lyric_name(name: &str) -> bool {
    name.ends_with(".lrc")
        && name.len() <= 255
        && !name.contains(['/', '\\'])
        && local(&format!(r"C:\{name}")).is_some()
}

fn encode(bytes: &[u8], used: &mut usize) -> io::Result<String> {
    *used += bytes.len().div_ceil(3) * 4;
    if *used > MAX_ARCHIVE {
        return Err(invalid("完整备份超过 256 MiB，请减少素材后重试"));
    }
    Ok(STANDARD.encode(bytes))
}

fn decode(encoded: &Value, hash: &str, limit: usize) -> io::Result<Vec<u8>> {
    let data = encoded.as_str().ok_or_else(|| invalid("备份内缺少素材"))?;
    if data.len() > limit.div_ceil(3) * 4 {
        return Err(invalid("素材过大"));
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| invalid("备份素材编码错误"))?;
    if bytes.len() > limit || checksum(&bytes)? != hash {
        return Err(invalid("备份素材校验失败"));
    }
    Ok(bytes)
}

pub fn export(path: &Path, profile: &Path, state: &Value, full: bool) -> io::Result<()> {
    let mut s = state.clone();
    crate::mailbox::export_config(&mut s);
    super::public_config(&s)?;
    asset_cache::export(profile, &mut s);
    let mut used = serde_json::to_vec_pretty(&s)?.len();
    if used > MAX_CONFIG {
        return Err(invalid("导出配置超过 64 MiB"));
    }
    if !full {
        return atomic(path, &serde_json::to_vec_pretty(&s)?);
    }

    let mut images = Map::new();
    visit_media(&mut s, |folder, src| {
        if src.is_empty() || src.starts_with("data:image/") {
            return Ok(None);
        }
        let Some(file) = local_url(src) else {
            if folder == "icons" {
                return Ok(None);
            }
            return Err(invalid("含有无法备份的图片引用"));
        };
        if !same_parent(&file, &profile.join(folder)) {
            return Err(invalid("素材尚未迁入星叙目录，无法完成完整备份"));
        }
        let ext = extension(&file)?;
        let bytes = read_asset(&file, MAX_IMG)?;
        crate::assets::image_type(&file, &bytes).ok_or_else(|| invalid("无法识别待备份的图片"))?;
        let key = format!("{}.{ext}", checksum(&bytes)?);
        if !images.contains_key(&key) {
            images.insert(key.clone(), Value::String(encode(&bytes, &mut used)?));
        }
        let suffix = src.find(['?', '#']).map(|i| &src[i..]).unwrap_or_default();
        Ok(Some(format!("{REFERENCE}{key}{suffix}")))
    })?;

    let mut lyrics = Map::new();
    let dir = profile.join("lyrics");
    if dir.try_exists()? {
        if !plain(&dir, true) {
            return Err(invalid("歌词目录无效"));
        }
        for file in fs::read_dir(dir)? {
            let file = file?;
            let name = file.file_name().to_string_lossy().into_owned();
            if !valid_lyric_name(&name) {
                continue;
            }
            let bytes = read_asset(&file.path(), MAX_LRC)?;
            lyrics.insert(
                name,
                json!({"sha256":checksum(&bytes)?, "data":encode(&bytes, &mut used)?}),
            );
        }
    }
    let mut backup = Map::new();
    backup.insert("xingxuBackup".into(), json!(1));
    backup.insert("state".into(), s);
    backup.insert("images".into(), Value::Object(images));
    backup.insert("lyrics".into(), Value::Object(lyrics));
    let bytes = serde_json::to_vec(&backup)?;
    if bytes.len() > MAX_ARCHIVE {
        return Err(invalid("完整备份超过 256 MiB"));
    }
    atomic(path, &bytes)
}

#[derive(Default)]
pub struct ImportedLyrics(Vec<(String, Vec<u8>)>);

impl ImportedLyrics {
    // The caller invokes this only after mailbox checks and the configuration commit.
    pub fn install(self, profile: &Path) -> io::Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let dir = private_folder(profile, "lyrics")?;
        for (name, bytes) in self.0 {
            let target = dir.join(&name);
            if target.try_exists()? {
                let original = read_asset(&target, MAX_LRC)?;
                if original == bytes {
                    continue;
                }
                let prior = private_folder(profile, "lyrics-backup")?.join(format!(
                    "{}-{}.lrc",
                    now(),
                    checksum(&original)?
                ));
                store_exact(&prior, &original)?;
                atomic(&target, &bytes)?;
            } else {
                write_atomic(&target, &bytes, false)?;
            }
        }
        Ok(())
    }
}

fn unpack(bundle: &Value, profile: &Path, state: &mut Value) -> io::Result<ImportedLyrics> {
    let mut pending = ImportedLyrics::default();
    let lyrics = bundle["lyrics"]
        .as_object()
        .ok_or_else(|| invalid("备份歌词清单缺失"))?;
    for (name, item) in lyrics {
        if !valid_lyric_name(name) {
            return Err(invalid("歌词文件名无效"));
        }
        pending.0.push((
            name.clone(),
            decode(&item["data"], string(&item["sha256"]), MAX_LRC)?,
        ));
    }
    let images = bundle["images"]
        .as_object()
        .ok_or_else(|| invalid("备份图片清单缺失"))?;
    // Validate every entry before materializing any new file. No paths supplied by
    // the backup are used as destinations; they are rebuilt from the content hash.
    let mut checked = HashMap::new();
    for (key, data) in images {
        let (hash, _) = key.split_once('.').ok_or_else(|| invalid("图片清单无效"))?;
        let ext = extension(Path::new(key))?;
        let bytes = decode(data, hash, MAX_IMG)?;
        if key != &format!("{hash}.{ext}")
            || crate::assets::image_type(Path::new(key), &bytes).is_none()
        {
            return Err(invalid("备份图片格式无效"));
        }
        checked.insert(key.as_str(), bytes);
    }
    visit_media(state, |folder, src| {
        let Some(token) = src.strip_prefix(REFERENCE) else {
            if folder == "img" && !src.is_empty() && !src.starts_with("data:image/") {
                return Err(invalid("完整备份存在未打包的图片"));
            }
            return Ok(None);
        };
        let key = token.split(['?', '#']).next().unwrap_or_default();
        let bytes = checked
            .get(key)
            .ok_or_else(|| invalid("备份中缺少引用的图片"))?;
        let dest = private_folder(profile, folder)?.join(key);
        store_exact(&dest, bytes)?;
        Ok(Some(as_url(&dest, src)?))
    })?;
    Ok(pending)
}

pub struct PendingImport {
    source: Value,
    state: Value,
    full: bool,
    summary: Option<String>,
}

#[cfg(test)]
fn import(path:&Path, width:i32, profile:&Path, isolated:bool, hwnd:HWND)->io::Result<(Value, ImportedLyrics)> {
    let plan=read_import(path,width)?;
    plan.confirm(hwnd)?;
    plan.extract(profile,isolated)
}

pub fn read_import(path:&Path, width:i32)->io::Result<PendingImport>{
    let size = fs::metadata(path)?.len() as usize;
    if size > MAX_ARCHIVE {
        return Err(invalid("备份文件超过 256 MiB"));
    }
    let mut source: Value = {
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(raw.trim_start_matches('\u{feff}'))?
    };
    let full = source.get("xingxuBackup").is_some();
    let config = if full {
        if source["xingxuBackup"] != 1 {
            return Err(invalid("暂不支持此备份版本"));
        }
        source["state"].take()
    } else {
        if size > MAX_CONFIG {
            return Err(invalid("配置文件超过 64 MiB"));
        }
        source.take()
    };
    let mut repairs = Repairs::default();
    let state = migrate_checked(config, width, &mut repairs)?;
    Ok(PendingImport{source,state,full,summary:repairs.summary()})
}

impl PendingImport {
    pub fn confirm(&self,hwnd:HWND)->io::Result<()> {
    if let Some(summary) = self.summary.as_deref() {
        if hwnd.is_null() {
            return Err(invalid(&summary));
        }
        let choice = unsafe {
            MessageBoxW(
                hwnd,
                crate::native::wide(summary).as_ptr(),
                crate::native::wide("星叙 · 导入检查").as_ptr(),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            )
        };
        if choice != IDYES {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "已取消导入"));
        }
    }
        Ok(())
    }
    pub fn extract(self,profile:&Path,isolated:bool)->io::Result<(Value,ImportedLyrics)> {
    let Self{source,mut state,full,..}=self;
    let lyrics = if full {
        unpack(&source, profile, &mut state)?
    } else {
        if !isolated {
            if let Some(root) = std::env::var_os("APPDATA") {
                relocate(&mut state, &PathBuf::from(root).join("XingXu"), profile)?;
            }
        }
        ImportedLyrics::default()
    };
    if serde_json::to_vec_pretty(&state)?.len() > MAX_CONFIG {
        return Err(invalid("导入后的配置超过 64 MiB"));
    }
    Ok((state, lyrics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults;
    use std::ptr;

    const PNG: &[u8] = include_bytes!("../../assets/logo.png");

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "xingxu-backup-{name}-{}-{}", std::process::id(), now()
        ));
        fs::create_dir(&dir).unwrap();
        dir
    }

    fn photo_state(photo: &Path) -> Value {
        let mut s = defaults(1920);
        let url = format!("{}?v=14#crop", Url::from_file_path(photo).unwrap());
        s["widgets"] = json!([{
            "id":"frame1","type":"photo","vis":true,
            "x":42,"y":22,"w":102.4,"h":131.8,
            "s":{"img":url,"crop":{"cx":0.25,"cy":0.4,"z":1.3}}
        }]);
        s["island"]["customStickers"] = json!([{"id":"custom_01","src":url}]);
        s["settings"]["frostImg"] = json!(url);
        s
    }

    #[test]
    fn existing_profiles_repair_paths_without_replacing_unrelated_materials() {
        let dir = fixture("repair");
        let old = private_folder(&dir, "legacy").unwrap();
        let new = private_folder(&dir, "rust").unwrap();
        let photo = private_folder(&old, "img").unwrap().join("旧相框.png");
        let duplicate = private_folder(&new, "img").unwrap().join("旧相框.png");
        fs::write(&photo, PNG).unwrap();
        fs::write(&duplicate, b"unrelated material").unwrap();
        let mut s = photo_state(&photo);
        save(&new, &s).unwrap();
        repair_legacy(&new, &old, &mut s).unwrap();
        let url = string(&s["widgets"][0]["s"]["img"]);
        assert!(url.ends_with("?v=14#crop"));
        let dest = local_url(url).unwrap();
        assert!(same_parent(&dest, &new.join("img")));
        assert_eq!(fs::read(&dest).unwrap(), PNG);
        assert_eq!(fs::read(&photo).unwrap(), PNG);
        assert_eq!(fs::read(&duplicate).unwrap(), b"unrelated material");
        assert_eq!(s["settings"]["frostImg"], url);
        assert_eq!(s["island"]["customStickers"][0]["src"], url);
        assert!(!relocate(&mut s, &old, &new).unwrap());
        let saved: Value = serde_json::from_slice(&fs::read(new.join("config.json")).unwrap()).unwrap();
        assert_eq!(saved, s);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn portable_and_light_exports_keep_binding_metadata_and_restore_media_across_profiles() {
        let dir = fixture("portable");
        let original = private_folder(&dir, "source").unwrap();
        let target = private_folder(&dir, "destination").unwrap();
        let photo = private_folder(&original, "img").unwrap().join("图片.png");
        fs::write(&photo, PNG).unwrap();
        let mut s = photo_state(&photo);
        s["island"]["mailboxes"] = json!([
            {"id":"mb_a00","email":"a@example.test","host":"imap.example.test","port":993,"secret":"secret-a"},
            {"id":"mb_b00","email":"b@example.test","host":"imap.example.test","port":993,"secret":"secret-b"}
        ]);
        fs::write(original.join("mail-otp-mb_a00.dpapi"), b"private sentinel").unwrap();
        let lyrics = private_folder(&original, "lyrics").unwrap().join("sample.lrc");
        fs::write(&lyrics, b"[00:00]fixture").unwrap();
        let light = dir.join("light.json");
        let full = dir.join("full.json");
        export(&light, &original, &s, false).unwrap();
        export(&full, &original, &s, true).unwrap();
        for file in [&light, &full] {
            let data = fs::read_to_string(file).unwrap();
            assert!(!data.contains("secret-a") && !data.contains("secret-b"));
            assert!(!data.contains("private sentinel"));
        }
        let (plain_state, empty) = import(&light, 1920, &target, true, ptr::null_mut()).unwrap();
        assert!(empty.0.is_empty());
        assert_eq!(plain_state["widgets"][0]["s"]["img"], s["widgets"][0]["s"]["img"]);
        let archive: Value = serde_json::from_slice(&fs::read(&full).unwrap()).unwrap();
        assert_eq!(archive["images"].as_object().unwrap().len(), 1);
        assert_eq!(archive["lyrics"].as_object().unwrap().len(), 1);
        fs::remove_dir_all(&original).unwrap();
        let existing = private_folder(&target, "lyrics").unwrap().join("sample.lrc");
        fs::write(&existing, b"existing lyrics").unwrap();
        let (mut restored, queued) = import(&full, 1920, &target, true, ptr::null_mut()).unwrap();
        crate::mailbox::import_config(&mut restored, &s["island"]["mailboxes"]).unwrap();
        assert_eq!(restored["island"]["mailboxes"].as_array().unwrap().len(), 2);
        let url = string(&restored["widgets"][0]["s"]["img"]);
        assert!(url.ends_with("?v=14#crop"));
        let photo = local_url(url).unwrap();
        assert!(same_parent(&photo, &target.join("img")));
        assert_eq!(fs::read(photo).unwrap(), PNG);
        assert_eq!(restored["widgets"][0]["s"]["crop"], s["widgets"][0]["s"]["crop"]);
        assert_eq!(restored["island"]["customStickers"][0]["src"], url);
        assert_eq!(restored["settings"]["frostImg"], url);
        assert_eq!(fs::read(&existing).unwrap(), b"existing lyrics");
        queued.install(&target).unwrap();
        assert_eq!(fs::read(&existing).unwrap(), b"[00:00]fixture");
        let prior = fs::read_dir(target.join("lyrics-backup")).unwrap().next().unwrap().unwrap();
        assert_eq!(fs::read(prior.path()).unwrap(), b"existing lyrics");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_backups_do_not_install_bad_assets_or_lyrics() {
        let root = fixture("invalid");
        let name = format!("{}.png", checksum(PNG).unwrap());
        let mut state = photo_state(&root.join("dummy.png"));
        state["widgets"][0]["s"]["img"] = json!(format!("{REFERENCE}{name}"));
        state["settings"]["frostImg"] = Value::Null;
        state["island"]["customStickers"] = json!([]);
        let mut bundle = json!({"images":{}, "lyrics":{}});
        assert!(unpack(&bundle, &root, &mut state).is_err());
        bundle["images"][&name] = json!(STANDARD.encode(b"non-matching data"));
        assert!(unpack(&bundle, &root, &mut state).is_err());
        bundle["images"][&name] = json!(STANDARD.encode(PNG));
        bundle["lyrics"]["sample.lrc"] = json!({"data":"QUJD","sha256":"wrong"});
        assert!(unpack(&bundle, &root, &mut state).is_err());
        bundle["lyrics"] = json!({"../invalid.lrc":{"data":"QUJD","sha256":checksum(b"ABC").unwrap()}});
        assert!(unpack(&bundle, &root, &mut state).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
