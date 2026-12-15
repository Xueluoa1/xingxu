use crate::native::{cursor, down, primary_button, wide};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        System::{
            Com::IDataObject,
            Ole::{OleInitialize, OleUninitialize},
        },
        UI::Shell::{
            BHID_DataObject, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::*,
};
#[cfg(test)]
#[path = "shell_test.rs"]
mod shell_test;
#[link(name = "shell32")]
extern "system" {
    fn SHDoDragDrop(
        hwnd: HWND,
        data: *mut c_void,
        source: *mut c_void,
        effect: u32,
        result: *mut u32,
    ) -> i32;
}
pub struct DropResult {
    pub dropped: bool,
    pub target: Option<String>,
}
pub fn run(
    owner: isize,
    paths: &[String],
    targets: &[(String, isize)],
) -> Result<DropResult, String> {
    unsafe {
        OleInitialize(None).map_err(|e| e.to_string())?;
        let result = (|| {
            let empty = DropResult {
                dropped: false,
                target: None,
            };
            if !down(primary_button()) || down(27) {
                return Ok(empty);
            }
            let data = file_data(paths)?;
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner as HWND,
                null_mut(),
                null_mut(),
                null(),
            );
            if h.is_null() {
                return Err("无法创建拖放窗口".into());
            }
            SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA);
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            let mut effect = 0;
            let hr = if down(primary_button()) && !down(27) {
                SHDoDragDrop(h, data.as_raw(), null_mut(), 1 | 4, &mut effect)
            } else {
                0x40101
            };
            let (x, y) = cursor();
            let under = WindowFromPoint(POINT { x, y });
            let target = targets
                .iter()
                .find(|(_, hwnd)| *hwnd as HWND == under || IsChild(*hwnd as HWND, under) != 0)
                .map(|(role, _)| role.clone());
            DestroyWindow(h);
            if hr < 0 {
                return Err(format!("Windows 拖放错误 {hr:#x}"));
            }
            Ok(DropResult {
                dropped: hr == 0x40100 && effect & 5 != 0,
                target,
            })
        })();
        OleUninitialize();
        result
    }
}

unsafe fn file_data(paths: &[String]) -> Result<IDataObject, String> {
    let ids: Vec<*const windows::Win32::UI::Shell::Common::ITEMIDLIST> = paths
        .iter()
        .map(|p| ILCreateFromPathW(PCWSTR(wide(p).as_ptr())) as *const _)
        .collect();
    let array = if ids.iter().any(|p| p.is_null()) {
        None
    } else {
        SHCreateShellItemArrayFromIDLists(&ids).ok()
    };
    for id in ids {
        ILFree(Some(id))
    }
    let data: IDataObject = array
        .ok_or("无法读取拖放文件")?
        .BindToHandler(None, &BHID_DataObject)
        .map_err(|e| e.to_string())?;
    Ok(data)
}
