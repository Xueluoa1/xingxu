use serde_json::{json, Value};
use std::collections::HashMap;
pub fn device_message(action: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, PostMessageW, RegisterWindowMessageW,
    };
    unsafe {
        let hwnd = FindWindowW(
            crate::native::wide("DeviceBatteryTrayWnd").as_ptr(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return false;
        }
        let name = match action {
            "probe" => return true,
            "refresh" => "DeviceBatteryTray_RefreshNow",
            "monitor" => "DeviceBatteryTray_OpenUI",
            _ => return false,
        };
        let msg = RegisterWindowMessageW(crate::native::wide(name).as_ptr());
        msg != 0 && PostMessageW(hwnd, msg, 0, 0) != 0
    }
}
use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
pub fn network() -> HashMap<u32, (u64, u64)> {
    unsafe {
        let mut table = std::ptr::null_mut();
        let mut rows = HashMap::new();
        if GetIfTable2(&mut table) == 0 && !table.is_null() {
            let count = (*table).NumEntries as usize;
            for entry in std::slice::from_raw_parts((*table).Table.as_ptr(), count) {
                if entry.OperStatus == 1 && entry.Type != 24 {
                    rows.insert(entry.InterfaceIndex, (entry.InOctets, entry.OutOctets));
                }
            }
            FreeMibTable(table.cast());
        }
        rows
    }
}
pub fn volume(command: &str, step: i64) -> windows::core::Result<Value> {
    unsafe {
        use windows::Win32::{
            Media::Audio::{
                eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
                MMDeviceEnumerator,
            },
            System::Com::{CoCreateInstance, CLSCTX_ALL},
        };
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        if command == "volume-mute" {
            volume.SetMute(!volume.GetMute()?.as_bool(), std::ptr::null())?;
        }
        if command == "volume-step" && matches!(step, -4 | -2 | 2 | 4) {
            let n = (volume.GetMasterVolumeLevelScalar()? + step as f32 / 100.).clamp(0., 1.);
            volume.SetMasterVolumeLevelScalar(n, std::ptr::null())?;
        }
        Ok(
            json!({"pct":(volume.GetMasterVolumeLevelScalar()?*100.).round() as i32,"muted":volume.GetMute()?.as_bool()}),
        )
    }
}
pub fn watch_audio(bus: crate::host::Bus, epoch: u64, stop: std::sync::mpsc::Receiver<()>) {
    use windows::Win32::{
        Media::Audio::{
            eCapture, eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
            MMDeviceEnumerator,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let en: Option<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let mut old = Value::Null;
        loop {
            let endpoint = |flow| -> Option<IAudioEndpointVolume> {
                en.as_ref()?
                    .GetDefaultAudioEndpoint(flow, eMultimedia)
                    .ok()?
                    .Activate(CLSCTX_ALL, None)
                    .ok()
            };
            let speaker=endpoint(eRender).and_then(|ep|Some(json!({"pct":(ep.GetMasterVolumeLevelScalar().ok()?*100.).round() as i32,"muted":ep.GetMute().ok()?.as_bool()})));
            let mic = endpoint(eCapture)
                .and_then(|ep| ep.GetMute().ok())
                .map(|v| v.as_bool());
            let state = json!({"speaker":speaker,"mic":mic,"caps":GetKeyState(VK_CAPITAL as i32)&1!=0,"num":GetKeyState(VK_NUMLOCK as i32)&1!=0});
            if state != old {
                bus.send(crate::host::Event::Service(
                    "island-audio".into(),
                    json!([epoch, state]),
                ));
                old = state;
            }
            if !matches!(
                stop.recv_timeout(std::time::Duration::from_millis(600)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        }
        drop(en);
        if com {
            CoUninitialize();
        }
    }
}
