//! Per-user DPAPI records. Only ciphertext reaches the atomic file writer.
use crate::config;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

type VaultResult<T> = Result<T, &'static str>;
const MAX_SEALED: usize = 64 * 1024;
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
pub(crate) fn crypt(input: &[u8], encrypt: bool, entropy: &[u8]) -> VaultResult<Vec<u8>> {
    if input.is_empty() || input.len() > MAX_SEALED || entropy.len() > 256 {
        return Err("凭据大小无效");
    }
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
            return Err("当前 Windows 用户无法保护或解锁凭据");
        }
        let bytes = std::slice::from_raw_parts_mut(out.data, out.len as usize);
        let result = bytes.to_vec();
        wipe(bytes);
        LocalFree(out.data.cast());
        Ok(result)
    }
}

/// No Debug, Display or Clone. Scope the borrow so plaintext is wiped on early returns too.
pub(crate) struct Secret<T: Wipe>(pub(crate) T);
pub(crate) trait Wipe { fn erase(&mut self); }
impl Wipe for Vec<u8> {
    fn erase(&mut self) { wipe(self); }
}
impl Wipe for String {
    fn erase(&mut self) {
        // Zero bytes are valid UTF-8 and the reference remains exclusive.
        unsafe { wipe(self.as_bytes_mut()); }
    }
}
impl<T: Wipe> Drop for Secret<T> {
    fn drop(&mut self) { self.0.erase(); }
}

fn ordinary(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
pub(crate) fn read_sealed(path: &Path, limit: usize) -> VaultResult<Vec<u8>> {
    let f = OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path).map_err(|_| "请重新绑定凭据")?;
    let meta = f.metadata().map_err(|_| "无法读取凭据")?;
    if !ordinary(&meta) || !meta.is_file() || meta.len() == 0 || meta.len() > limit as u64 {
        return Err("凭据文件无效");
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    f.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|_| "无法读取凭据")?;
    if bytes.len() as u64 != meta.len() { return Err("凭据文件已变化"); }
    Ok(bytes)
}

/// Future account components use this API. The mailbox adapter keeps its historical
/// filename, entropy and endpoint-bound payload so existing installations keep working.
#[allow(dead_code)]
pub(crate) struct Entry {
    path: PathBuf,
    entropy: Vec<u8>,
}
#[allow(dead_code)]
impl Entry {
    pub fn new(dir: &Path, namespace: &str, key: &str) -> VaultResult<Self> {
        if !(1..=32).contains(&namespace.len())
            || !namespace.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !(1..=80).contains(&key.len())
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err("凭据标识无效");
        }
        // Encode key bytes to avoid collisions on case-insensitive volumes.
        use std::fmt::Write;
        let mut name = format!("vault-{namespace}-");
        for byte in key.bytes() { write!(name,"{byte:02x}").map_err(|_|"凭据标识无效")?; }
        let path = dir.join(format!("{name}.dpapi"));
        let entropy = format!("XingXu.Vault.v1:{namespace}:{key}").into_bytes();
        Ok(Self { path, entropy })
    }
    fn check(&self) -> VaultResult<()> {
        let parent = self.path.parent().ok_or("凭据目录无效")?;
        if !parent.symlink_metadata().is_ok_and(|m| m.is_dir() && ordinary(&m)) {
            return Err("凭据目录无效");
        }
        match self.path.symlink_metadata() {
            Ok(m) if ordinary(&m) && m.is_file() => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err("凭据文件无效"),
        }
    }
    pub fn write(&self, secret: Secret<Vec<u8>>) -> VaultResult<()> {
        self.check()?;
        let sealed = crypt(&secret.0, true, &self.entropy)?;
        drop(secret);
        if sealed.len() > MAX_SEALED { return Err("凭据过大"); }
        config::atomic(&self.path, &sealed).map_err(|_|"凭据无法保存")
    }
    pub fn read(&self) -> VaultResult<Secret<Vec<u8>>> {
        self.check()?;
        let sealed = read_sealed(&self.path, MAX_SEALED)?;
        crypt(&sealed, false, &self.entropy).map(Secret)
    }
    pub fn delete(&self) -> VaultResult<()> {
        self.check()?;
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("凭据无法删除"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_entries_roundtrip_tamper_and_delete() {
        let dir = std::env::temp_dir().join(format!("xx-vault-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let a = Entry::new(&dir,"translate","Test_01").unwrap();
        let b = Entry::new(&dir,"ai_quota","Test_01").unwrap();
        let c = Entry::new(&dir,"translate","test_01").unwrap();
        let plain=b"fixture-not-a-real-credential";
        a.write(Secret(plain.to_vec())).unwrap();
        assert_eq!(a.read().unwrap().0, plain);
        let mut sealed=fs::read(&a.path).unwrap();
        assert!(!sealed.windows(plain.len()).any(|w| w==plain));
        for other in [&b,&c] {
            fs::write(&other.path,&sealed).unwrap();
            assert!(other.read().is_err());
            other.delete().unwrap();
        }
        let last=sealed.len()-1;
        sealed[last]^=1;
        fs::write(&a.path,&sealed).unwrap();
        assert!(a.read().is_err());
        fs::write(&a.path,vec![0; MAX_SEALED+1]).unwrap();
        assert!(a.read().is_err());
        a.write(Secret(b"replacement".to_vec())).unwrap();
        assert_eq!(a.read().unwrap().0,b"replacement");
        a.delete().unwrap();
        a.delete().unwrap();
        assert!(a.read().is_err());
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn reject_path_injection_and_clear_buffers() {
        for bad in ["", "..", "a/b", "d:x", "foo\\bar", "a.b", "NUL ", "\0"] {
            assert!(Entry::new(Path::new("."),bad,"id").is_err());
            assert!(Entry::new(Path::new("."),"demo",bad).is_err());
        }
        let mut bytes=b"fixture".to_vec();
        bytes.erase();
        assert_eq!(bytes,[0;7]);
        let mut text=String::from("验证");
        text.erase();
        assert_eq!(text.as_bytes(),[0;6]);
    }
}
