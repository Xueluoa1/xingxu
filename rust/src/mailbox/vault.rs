use super::{Endpoint, MailResult};
use crate::config;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::Foundation::LocalFree;

#[repr(C)]
struct Blob {
    len: u32,
    data: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: *mut (),
        prompt: *mut (),
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *mut (),
        prompt: *mut (),
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}
pub(super) fn wipe(bytes: &mut [u8]) {
    for b in bytes {
        unsafe { ptr::write_volatile(b, 0) }
    }
}
const ENTROPY: &[u8] = b"XingXu.MailOtp.Rust.v1";
const LEGACY_ENTROPY: &[u8] = b"XingXu.MailOtp.v1";
fn crypt(input: &[u8], encrypt: bool, entropy: &[u8]) -> MailResult<Vec<u8>> {
    let as_blob = |v: &[u8]| Blob {
        len: v.len() as u32,
        data: v.as_ptr().cast_mut(),
    };
    let mut out = Blob {
        len: 0,
        data: ptr::null_mut(),
    };
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &as_blob(input),
                ptr::null(),
                &as_blob(entropy),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &as_blob(input),
                ptr::null_mut(),
                &as_blob(entropy),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut out,
            )
        };
        if ok == 0 || out.data.is_null() {
            return Err("当前 Windows 用户无法保护或解锁邮箱授权码");
        }
        let bytes = std::slice::from_raw_parts_mut(out.data, out.len as usize);
        let result = bytes.to_vec();
        wipe(bytes);
        LocalFree(out.data.cast());
        Ok(result)
    }
}
pub(super) fn valid_id(id: &str) -> bool {
    (4..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn file(dir: &Path, id: &str) -> MailResult<PathBuf> {
    if !valid_id(id) {
        return Err("邮箱标识无效");
    }
    Ok(dir.join(format!("mail-otp-{id}.dpapi")))
}
pub(super) fn protect(id: &str, endpoint: &Endpoint, secret: &str) -> MailResult<Vec<u8>> {
    // Seal the server identity together with the secret. A modified profile cannot redirect LOGIN.
    let mut plain =
        serde_json::to_vec(&(id, &endpoint.email, &endpoint.host, endpoint.port, secret))
            .map_err(|_| "授权码无法保存")?;
    let sealed = crypt(&plain, true, ENTROPY);
    wipe(&mut plain);
    sealed
}
pub(super) fn save(dir: &Path, id: &str, sealed: &[u8]) -> MailResult<()> {
    config::atomic(&file(dir, id)?, sealed).map_err(|_| "授权码无法保存")
}
pub(super) fn read(dir: &Path, id: &str, endpoint: &Endpoint) -> MailResult<String> {
    let p = file(dir, id)?;
    let meta = fs::symlink_metadata(&p).map_err(|_| "请重新绑定邮箱授权码")?;
    if !meta.is_file() || meta.len() > 16384 {
        return Err("授权码文件无效");
    }
    let sealed = fs::read(&p).map_err(|_| "授权码无法读取")?;
    unlock(&sealed, id, endpoint)
}
fn unlock(sealed: &[u8], id: &str, endpoint: &Endpoint) -> MailResult<String> {
    let mut plain = crypt(sealed, false, ENTROPY)?;
    let data = serde_json::from_slice::<(String, String, String, u16, String)>(&plain);
    wipe(&mut plain);
    let (i, e, h, p, mut secret) = data.map_err(|_| "授权码文件无效")?;
    if i == id && e == endpoint.email && h == endpoint.host && p == endpoint.port {
        return Ok(secret);
    }
    unsafe { wipe(secret.as_bytes_mut()) }
    Err("邮箱绑定信息已改变，请重新绑定")
}
pub(super) fn prune(dir: &Path, accounts: &Value) {
    let Ok(files) = fs::read_dir(dir) else { return };
    for entry in files.flatten() {
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_prefix("mail-otp-"))
            .and_then(|s| s.strip_suffix(".dpapi"))
        else {
            continue;
        };
        if valid_id(id) && !config::list(accounts).iter().any(|v| v["id"] == json!(id)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Re-seal only exact bindings shared by the two local profiles. Never replace an
/// existing Rust credential, including one created while migration is running.
pub fn migrate_legacy_secrets(profile: &Path, legacy: &Path, accounts: &Value) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::os::windows::fs::MetadataExt;
    let ordinary = |path: &Path, directory, max: u64| {
        path.symlink_metadata().is_ok_and(|m| {
            m.file_attributes() & 0x400 == 0
                && if directory {
                    m.is_dir()
                } else {
                    m.is_file() && m.len() <= max
                }
        })
    };
    let missing: Vec<_> = config::list(accounts)
        .iter()
        .filter_map(|record| {
            let id = record["id"].as_str()?;
            let dest = file(profile, id).ok()?;
            dest.symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                .then_some((id, record, dest))
        })
        .collect();
    if missing.is_empty() || !ordinary(profile, true, 0) || !ordinary(legacy, true, 0) {
        return;
    }
    let cfg = legacy.join("config.json");
    let store = legacy.join("mail-secrets.json");
    if !ordinary(&cfg, false, 64 * 1024 * 1024) || !ordinary(&store, false, 256 * 1024) {
        return;
    }
    let Ok(legacy_cfg) = config::read(&cfg, 1920) else {
        return;
    };
    let Some(secrets) = fs::read(&store)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return;
    };
    if secrets["v"] != 1 {
        return;
    }
    for (id, record, dest) in missing {
        let Ok(endpoint) = Endpoint::parse(record) else {
            continue;
        };
        let matched = config::list(&legacy_cfg["island"]["mailboxes"])
            .iter()
            .any(|a| a["id"] == id && Endpoint::parse(a).as_ref() == Ok(&endpoint));
        if !matched {
            continue;
        }
        let Some(cipher) = secrets["items"][id]
            .as_str()
            .filter(|s| s.len() <= 4096)
            .and_then(|s| STANDARD.decode(s).ok())
        else {
            continue;
        };
        let Ok(mut plain) = crypt(&cipher, false, LEGACY_ENTROPY) else {
            continue;
        };
        let sealed = std::str::from_utf8(&plain)
            .ok()
            .filter(|s| {
                !s.is_empty() && s.chars().count() <= 256 && !s.contains(['\0', '\r', '\n'])
            })
            .and_then(|secret| protect(id, &endpoint, secret).ok());
        wipe(&mut plain);
        if let Some(sealed) = sealed {
            if let Ok(mut check) = unlock(&sealed, id, &endpoint) {
                unsafe { wipe(check.as_bytes_mut()) };
                let _ = config::write_atomic(&dest, &sealed, false);
            }
        }
    }
}

#[cfg(test)]
pub(super) fn legacy_fixture(secret: &str) -> Vec<u8> {
    crypt(secret.as_bytes(), true, LEGACY_ENTROPY).unwrap()
}
