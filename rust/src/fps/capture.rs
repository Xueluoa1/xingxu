use crate::{
    config,
    host::{Bus, Event},
    taskbar::binary,
};
use serde_json::json;
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{self, BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Local {
    worker: Option<(u32, Child, String)>,
    failed: Option<(u32, Instant)>,
}
impl Local {
    pub fn set(&mut self, pid: u32, slot: usize, bus: &Bus) -> io::Result<()> {
        if let Some((old, child, _)) = &mut self.worker {
            if child.try_wait()?.is_some() {
                let failed = *old;
                self.stop();
                self.failed = Some((failed, Instant::now()));
                if pid == failed {
                    return Err(io::Error::other("PresentMon 已退出，请检查采集权限"));
                }
            }
        }
        if self.worker.as_ref().is_some_and(|w| w.0 == pid) {
            return Ok(());
        }
        self.stop();
        if pid == 0
            || self
                .failed
                .is_some_and(|(p, t)| p == pid && t.elapsed() < Duration::from_secs(5))
        {
            return Ok(());
        }
        let guid =
            unsafe { windows::Win32::System::Com::CoCreateGuid() }.map_err(io::Error::other)?;
        let session = format!("XingXuRustFPS-{guid:?}");
        let exe = binary("presentmon", "PresentMon.exe")?;
        let mut child = Command::new(exe)
            .args([
                "--output_stdout",
                "--no_console_stats",
                "--no_track_gpu",
                "--no_track_input",
                "--exclude_dropped",
                "--qpc_time_ms",
                "--terminate_on_proc_exit",
                "--session_name",
                &session,
                "--process_id",
                &pid.to_string(),
            ])
            .creation_flags(0x08000000)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|_| self.failed = Some((pid, Instant::now())))?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("无法读取 PresentMon 输出"));
        };
        let bus = bus.clone();
        std::thread::spawn(move || read_csv(stdout, Some((slot, pid)), bus));
        self.worker = Some((pid, child, session));
        self.failed = None;
        Ok(())
    }
    pub fn stop(&mut self) {
        let Some((_, mut child, session)) = self.worker.take() else {
            return;
        };
        let _ = child.kill();
        let _ = child.wait();
        let Ok(exe) = binary("presentmon", "PresentMon.exe") else { return };
        let _ = Command::new(exe)
            .args(["--session_name", &session, "--terminate_existing_session"])
            .creation_flags(0x08000000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|mut c| std::thread::spawn(move || c.wait()));
    }
}

#[derive(Default)]
struct Parser {
    pid: u32,
    cols: Option<(usize, usize, usize)>,
    last: HashMap<String, f64>,
    groups: HashMap<String, Vec<f64>>,
    first: Option<(f64, u64)>,
    bucket: u64,
    last_frame: Option<Instant>,
}

impl Parser {
    fn flush(&mut self) -> Option<(Vec<f64>, u64)> {
        let best = self.groups.drain().max_by_key(|(_, v)| v.len())?.1;
        Some((best, self.first?.1 + self.bucket * 500))
    }
    fn line(&mut self, expected: u32, line: &str) -> Option<(Vec<f64>, u64)> {
        let fields: Vec<_> = if line.contains('"') {
            let mut fields = vec![String::new()];
            let mut quoted = false;
            let mut chars = line.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '"' if quoted && chars.peek() == Some(&'"') => {
                        chars.next();
                        fields.last_mut()?.push('"');
                    }
                    '"' => quoted = !quoted,
                    ',' if !quoted => fields.push(String::new()),
                    _ => fields.last_mut()?.push(c),
                }
            }
            fields.into_iter().map(Cow::Owned).collect()
        } else {
            line.split(',').map(Cow::Borrowed).collect()
        };
        if self.pid != expected || fields.iter().any(|s| s == "ProcessID") {
            *self = Parser {
                pid: expected,
                ..Self::default()
            };
            self.cols = Some((
                fields.iter().position(|s| s == "ProcessID")?,
                fields.iter().position(|s| s == "SwapChainAddress")?,
                fields
                    .iter()
                    .position(|s| s.starts_with("CPUStartQPCTime"))?,
            ));
            return None;
        }
        let (p, c, t) = self.cols?;
        if fields.get(p)?.parse::<u32>().ok()? != expected {
            return None;
        }
        let chain = fields.get(c)?;
        let t = fields.get(t)?.parse::<f64>().ok()?;
        if !t.is_finite() || t <= 0. || chain.is_empty() {
            return None;
        }
        let first = self.first.get_or_insert_with(|| (t, config::now())).0;
        let ms = t - self.last.insert(chain.to_string(), t)?;
        if t - first < 1000. || !(1.0..1000.0).contains(&ms) {
            return None;
        }
        let bucket = ((t - first) / 500.) as u64;
        if bucket < self.bucket {
            return None;
        }
        let frames = if bucket != self.bucket {
            self.flush()
        } else {
            None
        };
        self.bucket = bucket;
        self.groups.entry(chain.to_string()).or_default().push(ms);
        self.last_frame=Some(Instant::now());
        frames
    }
}

pub(super) fn read_csv(source: impl Read, local: Option<(usize, u32)>, bus: Bus) {
    use std::sync::{mpsc, Mutex};
    let parsers = Mutex::new([Parser::default(), Parser::default()]);
    let (done, wait) = mpsc::channel::<()>();
    let send = |slot: usize, pid: u32, (frames, at): (Vec<f64>, u64)| {
        bus.send(Event::Service("fps".into(), json!([pid, frames, at, slot])));
    };
    std::thread::scope(|scope| {
    let (state,emit)=(&parsers,&send);
    scope.spawn(move || loop {
        match wait.recv_timeout(Duration::from_millis(350)) {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let Ok(mut parsers) = state.lock() else { break };
                for (slot, parser) in parsers.iter_mut().enumerate() {
                    if parser.last_frame.is_some_and(|t|t.elapsed()>=Duration::from_millis(600)) {
                        if let Some(data)=parser.flush() {emit(slot,parser.pid,data);}
                    }
                }
            }
            _ => break,
        }
    });
    for line in BufReader::new(source).lines().map_while(Result::ok) {
        let (slot, pid, csv) = if let Some((slot, pid)) = local {
            (slot, pid, line.as_str())
        } else {
            let mut parts = line.splitn(3, '|');
            let (Some(slot @ (0 | 1)), Some(pid), Some(csv)) = (
                parts.next().and_then(|s| s.parse::<usize>().ok()),
                parts.next().and_then(|s| s.parse::<u32>().ok()),
                parts.next(),
            ) else {
                continue;
            };
            (slot, pid, csv)
        };
        let Ok(mut parsers) = parsers.lock() else { break };
        let Some(parser) = parsers.get_mut(slot) else { continue };
        if let Some(data) = parser.line(pid, csv) {
            send(slot, pid, data);
        }
    }
    drop(done);
    });
    let Ok(mut parsers) = parsers.into_inner() else { return };
    for (slot, parser) in parsers.iter_mut().enumerate() {
        if let Some(data) = parser.flush() {
            send(slot, parser.pid, data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_uses_etw_time_and_keeps_two_process_streams_independent() {
        let mut slots=[Parser::default(),Parser::default()];
        for (i,pid) in [44,55].into_iter().enumerate() {
            slots[i].line(pid,"Application,ProcessID,SwapChainAddress,CPUStartQPCTimeInMs");
        }
        let mut batches=[Vec::new(),Vec::new()];
        for t in (100..2200).step_by(10) {
            for (i,(pid,ms)) in [(44,10),(55,20)].into_iter().enumerate() {
                if (t-100)%ms==0 {
                    let line=format!("\"game,client\",{pid},a,{t}");
                    if let Some((frames,_))=slots[i].line(pid,&line) {batches[i].extend(frames);}
                }
            }
        }
        for (i,p) in slots.iter_mut().enumerate() {batches[i].extend(p.flush().unwrap().0);}
        assert_eq!(batches[0],vec![10.;110]);
        assert_eq!(batches[1],vec![20.;55]);
    }
}
