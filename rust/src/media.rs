use crate::config;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    core::{Error, Result, RuntimeType},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{
        Foundation::E_ABORT,
        System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    },
};
use windows_future::{AsyncStatus, IAsyncOperation};

fn complete<T: RuntimeType>(operation: IAsyncOperation<T>) -> Result<T> {
    let start = Instant::now();
    while operation.Status()? == AsyncStatus::Started {
        if start.elapsed() >= Duration::from_secs(3) {
            let _ = operation.Cancel();
            return Err(Error::from_hresult(E_ABORT));
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    operation.GetResults()
}
fn cover(props: &Properties, path: &Path) -> Option<PathBuf> {
    let stream = complete(props.Thumbnail().ok()?.OpenReadAsync().ok()?).ok()?;
    let size = stream.Size().ok()?;
    if !(1..=12 * 1024 * 1024).contains(&size) {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if complete(reader.LoadAsync(size as u32).ok()?).ok()? != size as u32 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    config::atomic(path, &bytes).ok()?;
    Some(path.to_owned())
}
#[derive(Default)]
struct Artwork {
    key: String,
    path: Option<PathBuf>,
    slot: bool,
}
fn snapshot(mgr: &Manager, dir: &Path, art: &mut Artwork) -> Result<Value> {
    let session = mgr.GetCurrentSession()?;
    let props = complete(session.TryGetMediaPropertiesAsync()?)?;
    let title = props.Title()?.to_string();
    if title.is_empty() {
        return Ok(Value::Null);
    }
    let artist = props.Artist().unwrap_or_default().to_string();
    let key = format!("{title}|{artist}");
    if key != art.key {
        art.slot = !art.slot;
        art.path = cover(
            &props,
            &dir.join(if art.slot { "cover1.img" } else { "cover0.img" }),
        );
        art.key = key;
    }
    let tl = session.GetTimelineProperties().ok();
    let start = tl
        .as_ref()
        .and_then(|t| t.StartTime().ok())
        .map_or(0, |v| v.Duration);
    let seconds = |v: i64| v.saturating_sub(start).max(0) as f64 / 1e7;
    let position = tl
        .as_ref()
        .and_then(|t| t.Position().ok())
        .map_or(0., |v| seconds(v.Duration));
    let duration = tl
        .as_ref()
        .and_then(|t| t.EndTime().ok())
        .map_or(0., |v| seconds(v.Duration));
    let updated = tl
        .and_then(|t| t.LastUpdatedTime().ok())
        .map_or(0, |v| v.UniversalTime / 10000 - 11644473600000);
    Ok(
        json!({"title":title,"artist":artist,"album":props.AlbumTitle().unwrap_or_default().to_string(),
        "app":session.SourceAppUserModelId().unwrap_or_default().to_string(),
        "playing":session.GetPlaybackInfo().and_then(|i|i.PlaybackStatus()).ok()==Some(Status::Playing),
        "pos":position,"dur":duration,"upd":updated,"thumb":art.path}),
    )
}
fn command(session: &Session, request: &Value) -> Result<()> {
    if let Some(expected) = request["app"].as_str().filter(|s| !s.is_empty()) {
        if session.SourceAppUserModelId()?.to_string() != expected {
            return Ok(());
        }
    }
    let cmd = request["cmd"].as_str().unwrap_or("");
    let op = match cmd {
        "play" if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing => {
            session.TryPauseAsync()?
        }
        "play" => session.TryPlayAsync()?,
        "next" => session.TrySkipNextAsync()?,
        "prev" => session.TrySkipPreviousAsync()?,
        _ => {
            let Some(sec) = cmd
                .strip_prefix("seek:")
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n >= 0.)
            else {
                return Ok(());
            };
            let props = complete(session.TryGetMediaPropertiesAsync()?)?;
            if request["track"] != format!("{}|{}", props.Title()?, props.Artist()?) {
                return Ok(());
            }
            let tl = session.GetTimelineProperties()?;
            let pos = tl
                .StartTime()?
                .Duration
                .saturating_add((sec * 1e7).round() as i64);
            if pos > tl.EndTime()?.Duration {
                return Ok(());
            }
            session.TryChangePlaybackPositionAsync(pos)?
        }
    };
    complete(op)?;
    Ok(())
}
fn serve(dir: &Path) -> Result<()> {
    let manager = complete(Manager::RequestAsync()?)?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(io::Result::ok) {
            if let Ok(cmd) = serde_json::from_str::<Value>(&line) {
                if tx.send(cmd).is_err() {
                    break;
                }
            }
        }
    });
    let mut art = Artwork::default();
    let mut output = io::stdout().lock();
    let mut sent_empty = false;
    loop {
        let media = snapshot(&manager, dir, &mut art).unwrap_or(Value::Null);
        if media.is_null() {
            art.key.clear();
            art.path = None;
        }
        // Keep polling for a new session, but avoid waking the UI for repeated silence.
        if !media.is_null() || !sent_empty {
            sent_empty = media.is_null();
            if writeln!(output, "{}", json!({"media":media}))
                .and_then(|_| output.flush())
                .is_err()
            {
                return Ok(());
            }
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(cmd) => {
                if let Ok(session) = manager.GetCurrentSession() {
                    let _ = command(&session, &cmd);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}
pub fn run(profile: &Path) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? }
    let result = serve(&profile.join("tmp"));
    unsafe { RoUninitialize() }
    result
}
