use crate::{config, native::wide};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io, path::Path, ptr};
use windows_sys::Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::*};

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const KEYS: [(&str, &str); 5] = [
    (PERSONALIZE, "SystemUsesLightTheme"),
    (PERSONALIZE, "ColorPrevalence"),
    (PERSONALIZE, "EnableTransparency"),
    (ACCENT, "AccentPalette"),
    (ACCENT, "AccentColorMenu"),
];
const PALETTE: [u8; 32] = [
    0x99, 0xeb, 0xff, 0, 0x4c, 0xc2, 0xff, 0, 0, 0x91, 0xf8, 0, 0, 0x78, 0xd4, 0, 0, 0x67, 0xc0, 0,
    0, 0x3e, 0x92, 0, 0, 0x1a, 0x68, 0, 0xf7, 0x63, 0x0c, 0,
];
type Raw = Option<(u32, Vec<u8>)>;
type Values = BTreeMap<usize, Raw>;
fn dword(value: u32) -> Raw {
    Some((REG_DWORD, value.to_le_bytes().to_vec()))
}
fn read_key(index: usize) -> io::Result<Raw> {
    let (sub, name) = KEYS[index];
    read_value(sub, name)
}
fn read_value(sub: &str, name: &str) -> io::Result<Raw> {
    let (sub, name) = (wide(sub), wide(name));
    let (mut ty, mut len) = (0, 0);
    unsafe {
        let get = |ty: &mut u32, data, len: &mut u32| {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY | RRF_NOEXPAND,
                ty,
                data,
                len,
            )
        };
        match get(&mut ty, ptr::null_mut(), &mut len) {
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            ERROR_SUCCESS => (),
            e => return Err(io::Error::from_raw_os_error(e as i32)),
        }
        if len > 65536 {
            return Err(config::invalid("系统配色注册表值过长"));
        }
        let mut buf = vec![0u8; len as usize];
        let rc = get(&mut ty, buf.as_mut_ptr().cast(), &mut len);
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        buf.truncate(len as usize);
        Ok(Some((ty, buf)))
    }
}
fn write_key(index: usize, value: &Raw) -> io::Result<()> {
    let (sub, name) = KEYS[index];
    write_value(sub, name, value)
}
fn write_value(sub: &str, name: &str, value: &Raw) -> io::Result<()> {
    unsafe {
        let mut key = ptr::null_mut();
        let rc = if value.is_some() {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(sub).as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_SET_VALUE,
                ptr::null(),
                &mut key,
                ptr::null_mut(),
            )
        } else {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                wide(sub).as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut key,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND && value.is_none() {
            return Ok(());
        }
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let rc = match value {
            Some((ty, data)) => RegSetValueExW(
                key,
                wide(name).as_ptr(),
                0,
                *ty,
                data.as_ptr(),
                data.len() as u32,
            ),
            None => RegDeleteValueW(key, wide(name).as_ptr()),
        };
        RegCloseKey(key);
        if rc != 0 && !(rc == ERROR_FILE_NOT_FOUND && value.is_none()) {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
    }
    Ok(())
}
fn broadcast() {
    unsafe {
        SendNotifyMessageW(HWND_BROADCAST, WM_SYSCOLORCHANGE, 0, 0);
        SendNotifyMessageW(HWND_BROADCAST, WM_THEMECHANGED, 0, 0);
    }
    std::thread::spawn(|| unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide("ImmersiveColorSet").as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            100,
            ptr::null_mut(),
        );
        SendNotifyMessageW(HWND_BROADCAST, WM_DWMCOLORIZATIONCOLORCHANGED, 0, 0);
    });
}
pub enum Mode<'a> {
    Restore,
    Theme(bool),
    Fallback(&'a Value),
}
fn desired(mode: Mode<'_>, original: &Values, current: &Values) -> Values {
    let mut result = Values::new();
    match mode {
        Mode::Restore => {}
        Mode::Theme(light) => {
            result.insert(0, dword(light as u32));
        }
        Mode::Fallback(tb) => {
            let color = tb["c1"]
                .as_str()
                .and_then(|v| v.strip_prefix('#'))
                .filter(|v| v.len() == 6)
                .and_then(|v| u32::from_str_radix(v, 16).ok())
                .unwrap_or(0x202020);
            let rgb = [(color >> 16) as u8, (color >> 8) as u8, color as u8];
            let light = 299 * rgb[0] as u32 + 587 * rgb[1] as u32 + 114 * rgb[2] as u32 > 150000;
            let mut palette = original
                .get(&3)
                .and_then(Option::as_ref)
                .filter(|(t, b)| *t == REG_BINARY && b.len() >= 24)
                .map(|(_, b)| b.clone())
                .unwrap_or_else(|| PALETTE.to_vec());
            if !light {
                palette[20..24].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 0]);
            }
            let menu = current
                .get(&4)
                .and_then(Option::as_ref)
                .filter(|(t, _)| *t == REG_DWORD)
                .and_then(|(_, b)| b.as_slice().try_into().ok())
                .map(u32::from_le_bytes)
                .unwrap_or(0xffd47800);
            result.insert(0, dword(light as u32));
            result.insert(1, dword((!light) as u32));
            result.insert(
                2,
                dword(tb["fill"].as_str().is_some_and(|s| s != "solid") as u32),
            );
            result.insert(3, Some((REG_BINARY, palette)));
            result.insert(4, dword(menu ^ 1));
        }
    }
    result
}
pub fn sync(file: &Path, mode: Mode<'_>) -> io::Result<()> {
    if transition(file, mode, read_key, write_key)? {
        broadcast();
    }
    Ok(())
}
fn transition(
    file: &Path,
    mode: Mode<'_>,
    mut read: impl FnMut(usize) -> io::Result<Raw>,
    mut write: impl FnMut(usize, &Raw) -> io::Result<()>,
) -> io::Result<bool> {
    let mut backup: Values = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Values::new(),
        Err(e) => return Err(e),
    };
    if backup.keys().any(|i| *i >= KEYS.len()) {
        return Err(config::invalid("系统配色备份无效"));
    }
    let keys = match mode {
        Mode::Restore => 0,
        Mode::Theme(_) => 1,
        Mode::Fallback(_) => 5,
    };
    let mut current = Values::new();
    for i in 0..KEYS.len() {
        if i < keys || backup.contains_key(&i) {
            current.insert(i, read(i)?);
        }
    }
    let mut expanded = false;
    for i in 0..keys {
        if let std::collections::btree_map::Entry::Vacant(e) = backup.entry(i) {
            e.insert(current[&i].clone());
            expanded = true;
        }
    }
    if expanded {
        config::atomic(file, &serde_json::to_vec(&backup)?)?;
    }
    let next = desired(mode, &backup, &current);
    let mut changed = false;
    for i in [3, 4, 0, 2, 1] {
        if let Some(value) = next.get(&i).or_else(|| backup.get(&i)) {
            if current.get(&i) != Some(value) {
                write(i, value)?;
                changed = true;
            }
        }
    }
    if backup.keys().any(|i| *i >= keys) {
        backup.retain(|i, _| *i < keys);
        if backup.is_empty() {
            fs::remove_file(file)?
        } else {
            config::atomic(file, &serde_json::to_vec(&backup)?)?;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_theme_restore_preserves_missing_and_binary_values() {
        use std::cell::RefCell;
        let original = Values::from([
            (0, None),
            (1, dword(0)),
            (2, dword(1)),
            (3, Some((REG_BINARY, vec![42; 32]))),
            (4, None),
        ]);
        let live = RefCell::new(original.clone());
        let journal = std::env::temp_dir().join(format!(
            "xx-taskbar-{}-{}.json",
            std::process::id(),
            crate::config::now()
        ));
        let apply = |mode| {
            transition(
                &journal,
                mode,
                |i| Ok(live.borrow()[&i].clone()),
                |i, v| {
                    live.borrow_mut().insert(i, v.clone());
                    Ok(())
                },
            )
            .unwrap()
        };
        let dark = serde_json::json!({"c1":"#122133","fill":"solid"});
        let light = serde_json::json!({"c1":"#f1f1f1","fill":"clear"});
        apply(Mode::Fallback(&dark));
        assert_eq!(
            &live.borrow()[&3].as_ref().unwrap().1[20..24],
            &[0x12, 0x21, 0x33, 0]
        );
        assert_eq!(live.borrow()[&1], dword(1));
        apply(Mode::Fallback(&light));
        assert_eq!(live.borrow()[&3], original[&3]);
        assert_eq!(live.borrow()[&0], dword(1));
        apply(Mode::Theme(false));
        assert_eq!(live.borrow()[&0], dword(0));
        assert_eq!(live.borrow()[&4], None);
        apply(Mode::Restore);
        assert_eq!(*live.borrow(), original);
        assert!(!journal.exists());
    }
    #[test]
    fn registry_round_trip_in_disposable_key() {
        let key = format!(
            "Software\\XingXuTests-{}-{}",
            std::process::id(),
            config::now()
        );
        let file = std::env::temp_dir().join(format!(
            "xx-colors-reg-{}-{}.json",
            std::process::id(),
            config::now()
        ));
        let read = |i: usize| read_value(&key, KEYS[i].1);
        let write = |i: usize, v: &Raw| write_value(&key, KEYS[i].1, v);
        assert!(read(0).unwrap().is_none());
        write(0, &dword(1)).unwrap();
        let palette = Some((REG_BINARY, (1..=32).collect()));
        write(3, &palette).unwrap();
        let dark = serde_json::json!({"c1":"#2c1023","fill":"solid"});
        transition(&file, Mode::Fallback(&dark), read, write).unwrap();
        assert_eq!(read(0).unwrap(), dword(0));
        assert_eq!(read(1).unwrap(), dword(1));
        assert_eq!(&read(3).unwrap().unwrap().1[20..24], &[44, 16, 35, 0]);
        transition(&file, Mode::Theme(true), read, write).unwrap();
        assert_eq!(read(3).unwrap(), palette);
        assert_eq!(read(1).unwrap(), None);
        transition(&file, Mode::Restore, read, write).unwrap();
        assert_eq!(read(0).unwrap(), dword(1));
        assert_eq!(read(4).unwrap(), None);
        assert!(!file.exists());
        unsafe {
            assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(key).as_ptr()), 0);
        }
    }
}
