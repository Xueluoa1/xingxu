use crate::native::{cursor, wide};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
pub fn icon_png(p: &str, edge: i32) -> Option<Vec<u8>> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::SIZE,
            UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
        },
    };
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: edge, cy: edge }, SIIGBF_ICONONLY)
            .ok()?
            .0;
        let mut desc: BITMAP = zeroed();
        let png = (|| {
            if GetObjectW(
                bitmap,
                size_of::<BITMAP>() as i32,
                (&mut desc as *mut BITMAP).cast(),
            ) == 0
                || !(1..=edge).contains(&desc.bmWidth)
                || !(1..=edge).contains(&desc.bmHeight)
            {
                return None;
            }
            let mut info: BITMAPINFO = zeroed();
            let header = &mut info.bmiHeader;
            header.biSize = 40;
            header.biWidth = desc.bmWidth;
            header.biHeight = desc.bmHeight;
            header.biPlanes = 1;
            header.biBitCount = 32;
            let mut dib = vec![0; 40 + (desc.bmWidth * desc.bmHeight * 4) as usize];
            dib[..40].copy_from_slice(std::slice::from_raw_parts(
                (header as *const BITMAPINFOHEADER).cast(),
                40,
            ));
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let lines = GetDIBits(
                dc,
                bitmap,
                0,
                desc.bmHeight as u32,
                dib[40..].as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            DeleteDC(dc);
            if lines != desc.bmHeight {
                return None;
            }
            for pixel in dib[40..].chunks_exact_mut(4) {
                let alpha = u16::from(pixel[3]);
                if alpha > 0 && alpha < 255 {
                    for channel in &mut pixel[..3] {
                        *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
            crate::bitmap::dib_png(&dib)
        })();
        DeleteObject(bitmap);
        png
    }
}
pub fn icon(p: &str) -> String {
    unsafe {
        let mut info: SHFILEINFOW = zeroed();
        if SHGetFileInfoW(
            wide(p).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        ) == 0
        {
            return String::new();
        }
        let mut bm: BITMAPINFO = zeroed();
        let h = &mut bm.bmiHeader;
        h.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        h.biWidth = 32;
        h.biHeight = 32;
        h.biPlanes = 1;
        h.biBitCount = 32;
        h.biCompression = BI_RGB;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bm, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bits.is_null() {
            DeleteDC(dc);
            DestroyIcon(info.hIcon);
            return String::new();
        }
        let old = SelectObject(dc, bmp);
        DrawIconEx(dc, 0, 0, info.hIcon, 32, 32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        // A single ICO entry retains the 32-bit alpha channel and the Shell mask.
        let pixels = std::slice::from_raw_parts(bits as *const u8, 4096);
        let mut data = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
        data.extend(&(40u32 + 4096 + 128).to_le_bytes());
        data.extend(&22u32.to_le_bytes());
        bm.bmiHeader.biHeight = 64;
        data.extend(std::slice::from_raw_parts(
            &bm.bmiHeader as *const _ as *const u8,
            40,
        ));
        data.extend(pixels);
        data.resize(data.len() + 128, 0);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        DestroyIcon(info.hIcon);
        format!("data:image/x-icon;base64,{}", STANDARD.encode(data))
    }
}
pub fn reveal(p: &str) -> bool {
    unsafe {
        use windows::{
            core::PCWSTR,
            Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
        };
        let id = ILCreateFromPathW(PCWSTR(wide(p).as_ptr()));
        if id.is_null() {
            return false;
        }
        let ok = SHOpenFolderAndSelectItems(id, None, 0).is_ok();
        ILFree(Some(id));
        ok
    }
}
type Choice = (&'static str, &'static str);
const FORMS: &[Choice] = &[
    ("capsule", "居中胶囊"),
    ("strip", "呼吸条"),
    ("notch", "贴边刘海"),
    ("split", "双端胶囊"),
];
const STYLES: &[Choice] = &[
    ("workbench", "工作台"),
    ("glow", "曜石光带"),
    ("pixel", "像素萌宠"),
    ("terminal", "极客终端"),
    ("vinyl", "纯粹黑胶"),
];

#[derive(Debug, PartialEq)]
pub enum IslandAction {
    Command(&'static str),
    Appearance(&'static str, &'static str),
}

fn island_choice(id: usize) -> IslandAction {
    for (base, key, rows) in [(10, "form", FORMS), (20, "style", STYLES)] {
        if let Some(&(value, _)) = id.checked_sub(base).and_then(|n| rows.get(n)) {
            return IslandAction::Appearance(key, value);
        }
    }
    IslandAction::Command(match id {
        1 => "open",
        2 => "reveal",
        3 => "remove",
        5 => "hide",
        6 => "click-through",
        _ => "",
    })
}

fn build_island_menu(file: bool, form: &str, style: &str) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return menu;
        }
        if file {
            for (id, text) in [(1, "打开"), (2, "在文件夹中显示"), (3, "从中转站移除")] {
                AppendMenuW(menu, MF_STRING, id, wide(text).as_ptr());
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        for (title, base, choices, current) in [
            ("收起态形态", 10, FORMS, form),
            ("展开风格", 20, STYLES, style),
        ] {
            let sub = CreatePopupMenu();
            if sub.is_null() {
                continue;
            }
            for (i, &(value, label)) in choices.iter().enumerate() {
                let flags = if value == current { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(sub, MF_STRING | flags, base + i, wide(label).as_ptr());
            }
            // Windows destroys attached submenus with their parent.
            if AppendMenuW(menu, MF_POPUP, sub as usize, wide(title).as_ptr()) == 0 {
                DestroyMenu(sub);
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, wide("打开控制中心").as_ptr());
        AppendMenuW(menu, MF_STRING, 5, wide("暂时隐藏灵动岛").as_ptr());
        AppendMenuW(menu, MF_STRING, 6, wide("鼠标穿透（从托盘恢复）").as_ptr());
        menu
    }
}

pub fn island_menu(hwnd: HWND, file: bool, form: &str, style: &str) -> IslandAction {
    unsafe {
        let menu = build_island_menu(file, form, style);
        if menu.is_null() {
            return island_choice(0);
        }
        let (x, y) = cursor();
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, hwnd, null());
        DestroyMenu(menu);
        if id == 4 {
            PostMessageW(hwnd, crate::native::SHOW_CC, 0, 0);
        }
        island_choice(id as usize)
    }
}

#[test]
fn island_submenus_check_current_and_dispatch_each_choice() {
    unsafe {
        for file in [false, true] {
            for &(form, _) in FORMS {
                for &(style, _) in STYLES {
                    let menu = build_island_menu(file, form, style);
                    let start = if file { 4 } else { 0 };
                    assert_eq!(GetMenuItemCount(menu), start + 6);
                    if file {
                        assert_eq!(GetMenuItemID(menu, 2), 3);
                    }
                    for (pos, key, rows, current) in [
                        (start, "form", FORMS, form),
                        (start + 1, "style", STYLES, style),
                    ] {
                        let sub = GetSubMenu(menu, pos);
                        assert_eq!(GetMenuItemCount(sub), rows.len() as i32);
                        for (i, &(value, _)) in rows.iter().enumerate() {
                            let id = GetMenuItemID(sub, i as i32);
                            assert_eq!(island_choice(id as usize), IslandAction::Appearance(key, value));
                            let flags = GetMenuState(sub, id, MF_BYCOMMAND);
                            assert_ne!(flags, u32::MAX);
                            assert_eq!(flags & MF_CHECKED != 0, value == current);
                        }
                    }
                    assert_ne!(DestroyMenu(menu), 0);
                }
            }
        }
        assert_eq!(island_choice(0), IslandAction::Command(""));
    }
}
