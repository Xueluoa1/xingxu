use crate::{
    config::{self, key},
    native::wide,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs, mem,
    path::{Path, PathBuf},
    ptr,
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
};
struct Open;
impl Open {
    fn new(hwnd: HWND) -> Option<Self> {
        (unsafe { OpenClipboard(hwnd) } != 0).then(|| Self)
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
fn format(s: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(wide(s).as_ptr()) }
}
fn has(f: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(f) != 0 }
}
fn bytes(f: u32, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let h = GetClipboardData(f);
        if h.is_null() {
            return None;
        }
        let n = GlobalSize(h);
        if n == 0 || n > limit {
            return None;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(p as *const u8, n).to_vec();
        GlobalUnlock(h);
        Some(data)
    }
}
fn put(f: u32, bytes: &[u8]) -> bool {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
        GlobalUnlock(h);
        if SetClipboardData(f, h).is_null() {
            GlobalFree(h);
            false
        } else {
            true
        }
    }
}
enum Image {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}
const MAX_PNG: usize = 15 * 1024 * 1024;
const MAX_DIB: usize = 64 * 1024 * 1024;
impl Image {
    fn len(&self) -> usize {
        match self {
            Self::Png(b) | Self::Dib(b) => b.len(),
        }
    }
    fn save(self, dir: &Path, at: u64) -> Option<Value> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let png = match self {
            Self::Png(bytes) => bytes,
            Self::Dib(bytes) => crate::bitmap::dib_png(&bytes)?,
        };
        if png.len() > MAX_PNG || png.len() < 24 || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let width = u32::from_be_bytes(png[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(png[20..24].try_into().ok()?);
        if width == 0 || height == 0 {
            return None;
        }
        let mut h = DefaultHasher::new();
        png.hash(&mut h);
        let id = format!("clip-{:016x}", h.finish());
        let p = dir.join(format!("{id}.png"));
        let url = url::Url::from_file_path(&p).ok()?.to_string();
        config::atomic(&p, &png).ok()?;
        Some(json!({"id":id,"p":p,"url":url,"width":width,"height":height,"at":at}))
    }
}

struct Capture {
    seq: u32,
    at: u64,
    image: Option<Image>,
    text: Option<Vec<u8>>,
}
struct InFlight {
    thread: JoinHandle<Option<Value>>,
    sample: Capture,
    discard: bool,
}

pub struct Clips {
    pub texts: Vec<Value>,
    pub images: Vec<Value>,
    seq: Option<u32>,
    rev: u64,
    dir: PathBuf,
    listener: Option<HWND>,
    pending: Option<(Instant, bool)>,
    waiting: VecDeque<Capture>,
    running: Option<InFlight>,
}
impl Clips {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            texts: vec![],
            images: vec![],
            seq: None,
            rev: 0,
            dir,
            listener: None,
            pending: None,
            waiting: VecDeque::new(),
            running: None,
        }
    }
    pub fn listen(&mut self, owner: Option<HWND>) {
        if self.listener == owner {
            if owner.is_none() && self.seq.is_some() {
                self.clear();
            }
            return;
        }
        if let Some(old) = self.listener.take() {
            unsafe {
                RemoveClipboardFormatListener(old);
            }
            self.clear();
        }
        if let Some(hwnd) = owner {
            if unsafe { AddClipboardFormatListener(hwnd) } != 0 {
                self.listener = Some(hwnd);
                self.seq = Some(unsafe { GetClipboardSequenceNumber() });
            }
        }
    }
    pub fn changed(&mut self, now: Instant) {
        if crate::widgets::translate::temporary_copy(){self.seq=Some(unsafe{GetClipboardSequenceNumber()});self.pending=None;return;}
        if self.listener.is_some() {
            self.pending = Some((now + Duration::from_millis(80), false));
        }
    }
    pub fn polling_fallback(&self) -> bool {
        self.listener.is_none()
    }
    fn take_due(&mut self, now: Instant) -> Option<bool> {
        let (deadline, retry) = self.pending?;
        if now < deadline {
            return None;
        }
        self.pending = None;
        Some(retry)
    }
    pub fn capture_event(&mut self, now: Instant) -> Option<(bool, String)> {
        // Also pump jobs submitted by the polling fallback, which has no listener.
        if let Some(result) = self.poll_images() {
            return Some(result);
        }
        let owner = self.listener?;
        if self.full() {
            return None;
        }
        let retry = self.take_due(now)?;
        if let Some(detail) = self.capture(owner, true) {
            return Some((true, detail));
        }
        let seq = unsafe { GetClipboardSequenceNumber() };
        if seq != 0 && self.seq != Some(seq) {
            if retry {
                self.seq = Some(seq);
                return Some((false, "剪贴板正忙或内容受限".into()));
            }
            self.pending = Some((now + Duration::from_millis(60), true));
        }
        None
    }
    pub fn snapshot(&self) -> Value {
        json!({"texts":self.texts,"images":self.images,"revision":self.rev})
    }
    pub fn copy_otp(&mut self, owner: HWND, code: &str) -> bool {
        if !(4..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return false;
        }
        self.copy_private(owner,code)
    }
    pub fn copy_private(&mut self,owner:HWND,code:&str)->bool{
        if code.is_empty()||code.len()>131072||code.contains('\0'){return false}
        let Some(lock)=Open::new(owner)else{return false};
        let data = wide(code)
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let ok = unsafe { EmptyClipboard() != 0 }
            && put(
                format("ExcludeClipboardContentFromMonitorProcessing"),
                &0u32.to_le_bytes(),
            )
            && put(13, &data);
        drop(lock);
        self.seq = Some(unsafe { GetClipboardSequenceNumber() });
        ok
    }
    fn unlink(&self, v: &Value) {
        if let Some(p) = v["p"].as_str() {
            let p = PathBuf::from(p);
            if p.parent() == Some(self.dir.as_path()) {
                let _ = fs::remove_file(p);
            }
        }
    }
    pub fn clear(&mut self) {
        self.pending = None;
        self.waiting.clear();
        if let Some(job) = &mut self.running {
            job.discard = true;
            job.sample.text = None;
        }
        for v in mem::take(&mut self.images) {
            self.unlink(&v)
        }
        self.texts.clear();
        self.rev += 1;
        self.seq = None;
    }
    pub fn clear_system(&mut self, owner: HWND) -> bool {
        self.clear();
        let Some(_lock) = Open::new(owner) else {
            return false;
        };
        let ok = unsafe { EmptyClipboard() != 0 };
        drop(_lock);
        self.seq = Some(unsafe { GetClipboardSequenceNumber() });
        ok
    }
    pub fn remove(&mut self, id: &Value) -> bool {
        if let Some(i) = self.images.iter().position(|v| v["id"] == *id) {
            let old = self.images.remove(i);
            self.unlink(&old);
            self.rev += 1;
            return true;
        }
        if let Some(i) = self.texts.iter().position(|v| v["id"] == *id) {
            self.texts.remove(i);
            self.rev += 1;
            return true;
        }
        false
    }
    pub fn capture(&mut self, owner: HWND, enabled: bool) -> Option<String> {
        if crate::widgets::translate::temporary_copy(){self.seq=Some(unsafe{GetClipboardSequenceNumber()});self.pending=None;return None;}
        if !enabled {
            if self.seq.is_some() {
                self.clear()
            }
            return None;
        }
        let seq = unsafe { GetClipboardSequenceNumber() };
        if self.seq.is_none() || seq == 0 {
            self.seq = Some(seq);
            return None;
        }
        if self.seq == Some(seq) || self.full() {
            return None;
        }
        let lock = Open::new(owner)?;
        // The source may have changed while waiting for OpenClipboard.
        let seq = unsafe { GetClipboardSequenceNumber() };
        if self.seq == Some(seq) {
            return None;
        }
        self.seq = Some(seq);
        if has(15)
            || has(format("ExcludeClipboardContentFromMonitorProcessing"))
            || has(format("ClipboardViewerIgnore"))
        {
            return None;
        }
        let flag = format("CanIncludeInClipboardHistory");
        if has(flag)
            && bytes(flag, 16)
                .and_then(|b| b.first().copied())
                .unwrap_or(0)
                == 0
        {
            return None;
        }
        // Own the bytes before releasing the system clipboard. No conversion,
        // hashing, preview formatting or disk I/O occurs while it is locked.
        let image = bytes(format("PNG"), MAX_PNG).map(Image::Png).or_else(|| {
            [17, 8]
                .into_iter()
                .find_map(|f| bytes(f, MAX_DIB))
                .map(Image::Dib)
        });
        let text = bytes(13, 40004);
        drop(lock);
        self.submit(Capture {
            seq,
            at: config::now(),
            image,
            text,
        })
    }

    fn full(&self) -> bool {
        // One active conversion. Up to four small captures may wait; a large
        // DIB gets at most one waiting slot. Leave subsequent changes pending
        // on the system clipboard rather than growing the queue indefinitely.
        self.waiting.len() >= 4
            || self
                .waiting
                .iter()
                .filter_map(|c| c.image.as_ref())
                .map(Image::len)
                .sum::<usize>()
                >= 8 * 1024 * 1024
    }

    fn submit(&mut self, sample: Capture) -> Option<String> {
        if sample.image.is_none() && sample.text.is_none() {
            return None;
        }
        if self.running.is_none() && self.waiting.is_empty() && sample.image.is_none() {
            return self.commit(sample, None);
        }
        self.waiting.push_back(sample);
        self.start_image();
        None
    }

    fn start_image(&mut self) {
        if self.running.is_some() || !self.waiting.front().is_some_and(|s| s.image.is_some()) {
            return;
        }
        let Some(mut sample) = self.waiting.pop_front() else { return };
        let Some(image) = sample.image.take() else {
            self.waiting.push_front(sample);
            return;
        };
        let dir = self.dir.clone();
        let at = sample.at;
        match std::thread::Builder::new()
            .name("xingxu-clip".into())
            .spawn(move || image.save(&dir, at))
        {
            Ok(thread) => {
                self.running = Some(InFlight {
                    thread,
                    sample,
                    discard: false,
                })
            }
            // Preserve the text portion even if Windows cannot start the worker.
            Err(_) => self.waiting.push_front(sample),
        }
    }

    fn poll_images(&mut self) -> Option<(bool, String)> {
        self.start_image();
        if self
            .running
            .as_ref()
            .is_some_and(|job| !job.thread.is_finished())
        {
            return None;
        }
        let result = if let Some(job) = self.running.take() {
            let image = job.thread.join().ok().flatten();
            if job.discard {
                if let Some(v) = image {
                    self.unlink(&v);
                }
                None
            } else {
                Some(self.commit(job.sample, image).map_or_else(
                    || (false, "剪贴板图片无法保存或超出大小限制".to_owned()),
                    |detail| (true, detail),
                ))
            }
        } else {
            let sample = self.waiting.pop_front()?;
            self.commit(sample, None).map(|detail| (true, detail))
        };
        self.start_image();
        result
    }

    fn commit(&mut self, sample: Capture, image: Option<Value>) -> Option<String> {
        let mut detail = None;
        if let Some(row) = image {
            let width = &row["width"];
            let height = &row["height"];
            detail = Some(format!("图片 · {width}×{height}"));
            self.images.retain(|v| v["id"] != row["id"]);
            self.images.insert(0, row);
            if self.images.len() > 12 {
                if let Some(old) = self.images.pop() { self.unlink(&old); }
            }
        }
        let seq = sample.seq;
        if let Some(b) = sample.text {
            let words = b
                .chunks_exact(2)
                .map(|a| u16::from_le_bytes([a[0], a[1]]))
                .take_while(|n| *n != 0)
                .collect::<Vec<_>>();
            let text = String::from_utf16_lossy(&words);
            if !text.trim().is_empty() && words.len() <= 20000 {
                let preview: String = text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(72)
                    .collect();
                let id = self
                    .texts
                    .iter()
                    .find(|v| v["text"] == text)
                    .map(|v| v["id"].clone())
                    .unwrap_or_else(|| json!(format!("t-{seq}")));
                self.texts.retain(|v| v["text"] != text);
                self.texts.insert(
                    0,
                    json!({"id":id,"text":text,"preview":preview,"at":sample.at}),
                );
                self.texts.truncate(30);
                detail = Some(preview);
            }
        }
        if detail.is_some() {
            self.rev += 1
        }
        detail
    }
    pub fn copy(&mut self, owner: HWND, id: &Value) -> Value {
        // Prepare both formats before opening the clipboard, including reads
        // from our history directory and the potentially expensive PNG decode.
        let (format_id, bytes, dib) = if let Some(t) = self.texts.iter().find(|v| v["id"] == *id) {
            let bytes = wide(t["text"].as_str().unwrap_or(""))
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            (13, bytes, None)
        } else if let Some(img) = self.images.iter().find(|v| v["id"] == *id) {
            let Ok(bytes) = fs::read(img["p"].as_str().unwrap_or("")) else {
                return json!({"ok":false});
            };
            let dib = crate::bitmap::png_dib(&bytes);
            (format("PNG"), bytes, dib)
        } else {
            return json!({"ok":false});
        };
        let Some(lock) = Open::new(owner) else {
            return json!({"ok":false});
        };
        if unsafe { EmptyClipboard() } == 0 {
            return json!({"ok":false});
        }
        let primary = put(format_id, &bytes);
        let alternate = dib.as_ref().is_some_and(|b| put(17, b));
        let ok = primary || alternate;
        drop(lock);
        if ok {
            let written = unsafe { GetClipboardSequenceNumber() };
            if unsafe { GetClipboardOwner() } == owner {
                self.seq = Some(written)
            }
        }
        json!({"ok":ok})
    }
    pub fn owns(&self, p: &str) -> bool {
        self.images
            .iter()
            .any(|v| v["p"].as_str().is_some_and(|s| key(s) == key(p)))
    }
}
impl Drop for Clips {
    fn drop(&mut self) {
        self.listen(None);
        self.clear();
        // Never leave a temporary screenshot behind on shutdown.
        if let Some(job) = self.running.take() {
            if let Ok(Some(row)) = job.thread.join() {
                self.unlink(&row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clip_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xingxu-clip-test-{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid().unwrap()
        }));
        fs::create_dir(&dir).unwrap();
        dir
    }
    fn sample(seq: u32, text: &str, image: Option<Image>) -> Capture {
        Capture {
            seq,
            at: seq as u64,
            text: (!text.is_empty())
                .then(|| wide(text).into_iter().flat_map(u16::to_le_bytes).collect()),
            image,
        }
    }
    fn fake_dib(red: u8) -> Image {
        let mut src = vec![];
        {
            let mut enc = png::Encoder::new(&mut src, 1, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[red, 9, 12, 128])
                .unwrap();
        }
        Image::Dib(crate::bitmap::png_dib(&src).unwrap())
    }
    fn drain(clips: &mut Clips) -> Vec<(bool, String)> {
        let mut events = vec![];
        let until = Instant::now() + Duration::from_secs(5);
        while clips.running.is_some() || !clips.waiting.is_empty() {
            if let Some(event) = clips.poll_images() {
                events.push(event);
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(2));
        }
        events
    }
    #[test]
    fn background_clip_images_keep_order_deduplicate_and_release_files() {
        let dir = clip_dir();
        let mut clips = Clips::new(dir.clone());
        assert!(clips
            .submit(sample(1, "first", Some(fake_dib(8))))
            .is_none());
        assert!(clips.submit(sample(2, "second", None)).is_none());
        assert!(clips
            .submit(sample(3, "third", Some(fake_dib(32))))
            .is_none());
        assert!(clips
            .submit(sample(4, "first", Some(fake_dib(8))))
            .is_none());
        assert!(clips
            .submit(sample(5, "", Some(Image::Dib(vec![]))))
            .is_none());
        assert!(clips.full());
        let results = drain(&mut clips);
        assert_eq!(results.len(), 5);
        assert_eq!(
            &results[..4],
            &[
                (true, "first".into()),
                (true, "second".into()),
                (true, "third".into()),
                (true, "first".into())
            ]
        );
        assert!(!results[4].0);
        assert_eq!(clips.rev, 4);
        assert_eq!(clips.images.len(), 2);
        assert_eq!(clips.images[0]["at"], 4);
        assert_eq!(clips.texts.len(), 3);
        assert_eq!(clips.texts[0]["text"], "first");
        assert_eq!(clips.texts[0]["id"], "t-1");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let png = fs::read(clips.images[0]["p"].as_str().unwrap()).unwrap();
        assert_eq!(
            &crate::bitmap::png_dib(&png).unwrap()[124..],
            &[12, 9, 8, 128]
        );
        assert!(!clips.full());
        drop(clips);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn clearing_while_image_conversion_runs_does_not_restore_private_content() {
        let dir = clip_dir();
        let mut clips = Clips::new(dir.clone());
        clips.submit(sample(1, "private", Some(fake_dib(9))));
        clips.submit(sample(2, "", Some(Image::Dib(vec![0; 8 * 1024 * 1024]))));
        assert!(clips.full());
        clips.clear();
        assert!(drain(&mut clips).is_empty());
        assert!(clips.images.is_empty() && clips.texts.is_empty());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        clips.submit(sample(3, "private", Some(fake_dib(8))));
        drop(clips);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn clipboard_notifications_separate_quick_copies_and_coalesce_format_changes() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        crate::native::initialize();
        let window = crate::native::Window::new(
            "control",
            "clipboard message fixture",
            crate::native::rect(0, 0, 1, 1),
        )
        .unwrap();
        let mut clips = Clips::new(std::env::temp_dir());
        // Only exercise this window's own messages and deadlines; the test never reads or writes clipboard data.
        clips.listener = Some(window.0);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let notify = |clips: &mut Clips, time| unsafe {
            SendMessageW(window.0, WM_CLIPBOARDUPDATE, 0, 0);
            let mut msg = mem::zeroed();
            assert_ne!(
                PeekMessageW(
                    &mut msg,
                    std::ptr::null_mut(),
                    crate::native::CLIPBOARD_CHANGE,
                    crate::native::CLIPBOARD_CHANGE,
                    PM_REMOVE
                ),
                0
            );
            clips.changed(at(time));
        };
        notify(&mut clips, 0);
        notify(&mut clips, 15);
        assert_eq!(clips.take_due(at(80)), None);
        assert_eq!(clips.take_due(at(96)), Some(false));
        notify(&mut clips, 205);
        assert_eq!(clips.take_due(at(300)), Some(false));
        assert_eq!(clips.take_due(at(320)), None);
        clips.listener = None;
    }
    #[test]
    #[ignore = "requires permission to create a new private Windows window station"]
    fn private_station_clipboard_roundtrip() {
        const CHILD: &str = "XINGXU_TEST_CLIPBOARD_CHILD";
        if std::env::var_os(CHILD).is_none() {
            // A window station is process-wide. Keep every other test on its original station.
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "clipboard::tests::private_station_clipboard_roundtrip",
                    "--ignored",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{}{}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        use windows_sys::Win32::{
            Foundation::GENERIC_ALL,
            System::{StationsAndDesktops::*, Threading::GetCurrentThreadId},
        };
        unsafe {
            let old = GetProcessWindowStation();
            // CWF_CREATE_ONLY prevents opening any existing station, including the interactive one.
            let name = wide(format!(
                "XingXuClipboardTest-{}-{}",
                std::process::id(),
                config::now()
            ));
            let mut station = CreateWindowStationW(name.as_ptr(), 1, GENERIC_ALL, ptr::null());
            if station.is_null() {
                let named = std::io::Error::last_os_error();
                station = CreateWindowStationW(ptr::null(), 1, GENERIC_ALL, ptr::null());
                assert!(!station.is_null(), "private station: {named}, unnamed: {}", std::io::Error::last_os_error());
            }
            assert_ne!(station, old);
            assert_ne!(SetProcessWindowStation(station), 0);
            let desk = CreateDesktopW(
                wide("Fixture").as_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                GENERIC_ALL,
                ptr::null(),
            );
            assert!(!desk.is_null());
            assert_ne!(SetThreadDesktop(desk), 0);
            assert_eq!(GetProcessWindowStation(), station);
            assert_eq!(GetThreadDesktop(GetCurrentThreadId()), desk);
        }
        crate::native::initialize();
        let w = crate::native::Window::new(
            "control",
            "Clipboard fixture",
            crate::native::rect(0, 0, 1, 1),
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("xingxu-private-clips-{}", std::process::id()));
        let mut clips = Clips::new(path.clone());
        clips.listen(Some(w.0));
        assert!(!clips.polling_fallback());
        // This branch only runs after both the private station and its desktop were verified above.
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        for text in ["first quick copy", "second quick copy"] {
            {
                let _guard = Open::new(w.0).unwrap();
                assert_ne!(unsafe { EmptyClipboard() }, 0);
                assert!(put(
                    13,
                    &wide(text)
                        .into_iter()
                        .flat_map(u16::to_le_bytes)
                        .collect::<Vec<_>>()
                ));
            }
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                unsafe {
                    let mut msg = mem::zeroed();
                    while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == crate::native::CLIPBOARD_CHANGE {
                            clips.changed(Instant::now());
                        } else {
                            DispatchMessageW(&msg);
                        }
                    }
                }
                if let Some(v) = clips.capture_event(Instant::now()) {
                    assert_eq!(v, (true, text.to_owned()));
                    break;
                }
                assert!(Instant::now() < until, "未收到独立剪贴板的更新通知");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(clips.texts.len(), 2);
        assert_eq!(clips.texts[1]["text"], "first quick copy");
        assert!(clips.clear_system(w.0));
        let txt: Vec<u8> = wide("123456")
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[24, 32, 48, 127])
                .unwrap();
        }
        let write = |secret: bool| {
            let _guard = Open::new(w.0).unwrap();
            assert_ne!(unsafe { EmptyClipboard() }, 0);
            assert!(put(13, &txt));
            assert!(put(format("PNG"), &png));
            if secret {
                assert!(put(
                    format("CanIncludeInClipboardHistory"),
                    &0u32.to_le_bytes()
                ));
            }
        };
        write(true);
        assert!(
            clips.capture(w.0, true).is_none() && clips.texts.is_empty() && clips.images.is_empty()
        );
        write(false);
        assert!(clips.capture(w.0, true).is_none());
        assert_eq!(drain(&mut clips), vec![(true, "123456".to_owned())]);
        assert_eq!(clips.texts[0]["text"], "123456");
        let image = clips.images[0]["id"].clone();
        let rev = clips.rev;
        assert_eq!(clips.copy(w.0, &image)["ok"], true);
        assert!(clips.capture(w.0, true).is_none());
        assert_eq!(clips.rev, rev);
        {
            let _guard = Open::new(w.0).unwrap();
            assert_eq!(bytes(format("PNG"), 4096), Some(png.clone()));
            assert!(has(17));
        }
        clips.capture(w.0, false);
        assert!(clips.images.is_empty() && clips.texts.is_empty() && has(format("PNG")));
        assert!(clips.copy_otp(w.0, "X7K92"));
        assert!(clips.capture(w.0, true).is_none() && clips.texts.is_empty());
        {
            let _guard = Open::new(w.0).unwrap();
            assert_eq!(
                bytes(13, 32).unwrap(),
                wide("X7K92")
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>()
            );
            assert!(has(format("ExcludeClipboardContentFromMonitorProcessing")));
        }
        assert!(clips.clear_system(w.0));
        assert!(!has(format("PNG")) && !has(13));
        drop(clips);
        fs::remove_dir(path).unwrap();
    }
}
