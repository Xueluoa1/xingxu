use super::file_data;
use crate::native::wide;
use std::{
    fs,
    time::{Duration, Instant},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::POINTL,
        System::{
            Ole::{IDropTarget, OleInitialize, OleUninitialize, DROPEFFECT_COPY},
            SystemServices::{MK_CONTROL, MK_LBUTTON},
        },
        UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName},
    },
};

#[test]
fn shell_folder_copies_files_and_cancel_preserves_source() {
    let dir = std::env::temp_dir().join(format!(
        "xingxu-drop-{}-{}",
        std::process::id(),
        crate::config::now()
    ));
    let source = dir.join("源 文件");
    let dest = dir.join("接收");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let files = ["sample.txt", "第二个 文件.txt"];
    for (i, f) in files.iter().enumerate() {
        fs::create_dir_all(source.join(i.to_string())).unwrap();
        fs::write(source.join(i.to_string()).join(f), format!("星叙 {i}")).unwrap();
    }
    let paths = files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            source
                .join(i.to_string())
                .join(f)
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    unsafe {
        OleInitialize(None).unwrap();
        {
            let target: IShellItem =
                SHCreateItemFromParsingName(PCWSTR(wide(&dest).as_ptr()), None).unwrap();
            let receiver: IDropTarget = target.BindToHandler(None, &BHID_SFUIObject).unwrap();
            let pt = POINTL { x: 0, y: 0 };
            let data = file_data(&paths).unwrap();
            let mut effect = DROPEFFECT_COPY;
            receiver
                .DragEnter(&data, MK_CONTROL | MK_LBUTTON, pt, &mut effect)
                .unwrap();
            receiver.DragLeave().unwrap();
            assert!(!dest.join(files[0]).exists());
            assert!(source.join("0").join(files[0]).exists());
            effect = DROPEFFECT_COPY;
            receiver
                .DragEnter(&data, MK_CONTROL | MK_LBUTTON, pt, &mut effect)
                .unwrap();
            receiver.Drop(&data, MK_CONTROL, pt, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_COPY);
        }
        OleUninitialize();
    }
    let start = Instant::now();
    while files.iter().any(|f| !dest.join(f).is_file()) && start.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(30));
    }
    for (i, f) in files.iter().enumerate() {
        let expected = format!("星叙 {i}");
        assert_eq!(fs::read_to_string(dest.join(f)).unwrap(), expected);
        assert_eq!(
            fs::read_to_string(source.join(i.to_string()).join(f)).unwrap(),
            expected
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
