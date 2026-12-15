use std::{
    mem::{size_of_val, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::Devices::Display::*;
// Chromium uses the adapter LUID plus target ID for Electron display preferences.
// The hash works on ASCII identifiers produced by QueryDisplayConfig.
fn persistent(bytes: &[u8]) -> u32 {
    let mut hash = bytes.len() as u32;
    let mut blocks = bytes.chunks_exact(4);
    let word = |a: &[u8]| u16::from_le_bytes([a[0], a[1]]) as u32;
    for b in &mut blocks {
        hash = hash.wrapping_add(word(b));
        let mix = (word(&b[2..]) << 11) ^ hash;
        hash = (hash << 16) ^ mix;
        hash = hash.wrapping_add(hash >> 11);
    }
    match blocks.remainder() {
        [a, b, c] => {
            hash = hash.wrapping_add(word(&[*a, *b]));
            hash ^= hash << 16;
            hash ^= u32::from(*c) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        [a, b] => {
            hash = hash.wrapping_add(word(&[*a, *b]));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        [a] => {
            hash = hash.wrapping_add(u32::from(*a));
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash.wrapping_add(hash >> 6)
}
pub fn monitor(name: &str) -> String {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) == 0 {
            let mut paths = vec![zeroed(); np as usize];
            let mut modes = vec![zeroed(); nm as usize];
            if QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                null_mut(),
            ) == 0
            {
                for p in paths.iter().take(np as usize) {
                    let mut n: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
                    n.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
                    n.header.size = size_of_val(&n) as u32;
                    n.header.adapterId = p.sourceInfo.adapterId;
                    n.header.id = p.sourceInfo.id;
                    if DisplayConfigGetDeviceInfo(&mut n.header) == 0 {
                        let dev = String::from_utf16_lossy(
                            &n.viewGdiDeviceName[..n
                                .viewGdiDeviceName
                                .iter()
                                .position(|c| *c == 0)
                                .unwrap_or(32)],
                        );
                        if dev.eq_ignore_ascii_case(name) {
                            let id = p.targetInfo.adapterId;
                            return persistent(
                                format!("{}/{}/{}", id.LowPart, id.HighPart, p.targetInfo.id)
                                    .as_bytes(),
                            )
                            .to_string();
                        }
                    }
                }
            }
        }
        persistent(name.as_bytes()).to_string()
    }
}
