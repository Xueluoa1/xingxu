//! Keep chart data off the hot path. A failed write owns its finished snapshot,
//! independent of the next game. A sibling recovery file survives a restart
//! when the history directory alone is blocked.
use crate::{asset_cache::private_folder, config};
use serde_json::Value;
use std::{
    cell::RefCell,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const KEEP: usize = 5;
const MAX_RECORD: u64 = 4 * 1024 * 1024;
const RETRY: Duration = Duration::from_secs(15);

struct Pending {
    id: String,
    // None means the payload has been flushed to the recovery file.
    bytes: Option<Vec<u8>>,
}

pub(super) struct Records {
    dir: PathBuf,
    summaries: RefCell<Option<Vec<Value>>>,
    pending: Vec<Pending>,
    retry_at: Option<Instant>,
    pub(super) warning: String,
    #[cfg(test)]
    pub(super) reads: std::cell::Cell<usize>,
}

fn key(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn load(file: &Path) -> io::Result<Vec<u8>> {
    let m = file.symlink_metadata()?;
    if !m.is_file() || m.file_attributes() & 0x400 != 0 || m.len() > MAX_RECORD {
        return Err(config::invalid("帧率记录无效"));
    }
    fs::read(file)
}

fn ids(dir: &Path) -> io::Result<Vec<String>> {
    let mut keys = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            if let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .filter(|s| key(s))
            {
                keys.push(id.to_owned());
            }
        }
    }
    Ok(keys)
}

// Retrying after a crash or a partial undo must never replace a different file.
fn write_once(file: &Path, bytes: &[u8]) -> io::Result<()> {
    match config::write_atomic(file, bytes, false) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && load(file)? == bytes => Ok(()),
        result => result,
    }
}

impl Records {
    pub(super) fn new(dir: PathBuf) -> Self {
        let mut store = Self {
            dir,
            summaries: RefCell::new(None),
            pending: Vec::new(),
            retry_at: None,
            warning: String::new(),
            #[cfg(test)]
            reads: Default::default(),
        };
        let recovery = store.dir.with_file_name("fps-pending");
        if recovery.is_dir() {
            if let Ok(keys) = store.folder("fps-pending").and_then(|p| ids(&p)) {
                store.pending = keys
                    .into_iter()
                    .map(|id| Pending { id, bytes: None })
                    .collect();
                store.retry();
            }
        }
        store
    }

    fn folder(&self, name: &str) -> io::Result<PathBuf> {
        let profile = self
            .dir
            .parent()
            .ok_or_else(|| config::invalid("帧率记录目录无效"))?;
        private_folder(profile, name)
    }

    pub(super) fn detail(&self, id: &str) -> Option<Value> {
        if !key(id) || !self.dir.is_dir() {
            return None;
        }
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
        let file = self.folder("fps").ok()?.join(format!("{id}.json"));
        let row: Value = serde_json::from_slice(&load(&file).ok()?).ok()?;
        (row["id"] == id).then_some(row)
    }

    fn ensure_index(&self) -> io::Result<()> {
        if self.summaries.borrow().is_some() {
            return Ok(());
        }
        let mut rows = Vec::new();
        if self.dir.try_exists()? {
            for id in ids(&self.folder("fps")?)? {
                if let Some(mut row) = self.detail(&id) {
                    let Some(fields) = row.as_object_mut() else { continue };
                    fields.remove("points");
                    rows.push(row);
                }
            }
        }
        rows.sort_by_key(|v| std::cmp::Reverse(v["end"].as_u64().unwrap_or(0)));
        self.summaries.replace(Some(rows));
        Ok(())
    }

    pub(super) fn recent(&self) -> Vec<Value> {
        if self.ensure_index().is_err() {
            return Vec::new();
        }
        self.summaries
            .borrow()
            .as_deref()
            .unwrap_or_default()
            .iter()
            .take(KEEP)
            .cloned()
            .collect()
    }

    fn insert(&self, mut row: Value) {
        if let Some(rows) = self.summaries.borrow_mut().as_mut() {
            let Some(fields) = row.as_object_mut() else { return };
            fields.remove("points");
            rows.retain(|r| r["id"] != row["id"]);
            rows.insert(0, row);
            rows.sort_by_key(|v| std::cmp::Reverse(v["end"].as_u64().unwrap_or(0)));
        }
    }

    fn trim(&self) -> io::Result<()> {
        self.ensure_index()?;
        let mut index = self.summaries.borrow_mut();
        let rows = index.as_mut().ok_or_else(|| config::invalid("无法读取帧率索引"))?;
        while rows.len() > KEEP {
            let id = rows.last().and_then(|r| r["id"].as_str()).filter(|s| key(s))
                .ok_or_else(|| config::invalid("帧率记录编号无效"))?;
            match fs::remove_file(self.dir.join(format!("{id}.json"))) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                result => result?,
            }
            rows.pop();
        }
        Ok(())
    }

    pub(super) fn take(&self, id: &Value, removed: &mut Vec<(String, Vec<u8>)>) -> io::Result<()> {
        self.folder("fps")?;
        self.ensure_index()?;
        // Read every selected file first, before deleting any of them.
        let mut selected = Vec::new();
        for row in self.summaries.borrow().as_deref().ok_or_else(|| config::invalid("无法读取帧率索引"))? {
            if id.is_null() || *id == row["id"] {
                let key = row["id"].as_str().filter(|s| key(s))
                    .ok_or_else(|| config::invalid("帧率记录编号无效"))?;
                selected.push((key.to_owned(), load(&self.dir.join(format!("{key}.json")))?));
            }
        }
        for (id, data) in selected {
            if let Err(err) = fs::remove_file(self.dir.join(format!("{id}.json"))) {
                // Roll back what can be restored. Retain undo data for any that cannot.
                removed.retain(|(key, bytes)| {
                    write_once(&self.dir.join(format!("{key}.json")), bytes).is_err()
                });
                self.summaries.take();
                return Err(err);
            }
            self.summaries
                .borrow_mut()
                .as_mut()
                .ok_or_else(|| config::invalid("无法读取帧率索引"))?
                .retain(|r| r["id"] != id);
            removed.push((id, data));
        }
        Ok(())
    }

    pub(super) fn restore(&self, removed: &[(String, Vec<u8>)]) -> io::Result<()> {
        self.folder("fps")?;
        for (id, bytes) in removed {
            let row: Value = serde_json::from_slice(bytes)?;
            if !key(id) || row["id"] != *id {
                return Err(config::invalid("帧率记录编号无效"));
            }
            write_once(&self.dir.join(format!("{id}.json")), bytes)?;
            self.insert(row);
        }
        self.trim()
    }

    pub(super) fn save(&mut self, id: &str, row: Value) {
        let Ok(bytes) = serde_json::to_vec(&row) else { return };
        self.pending.push(Pending {
            id: id.to_owned(),
            bytes: Some(bytes),
        });
        self.retry();
    }

    fn archive(&self, pending: &Pending) -> io::Result<()> {
        let name = format!("{}.json", pending.id);
        let file = self.folder("fps")?.join(&name);
        let recovered;
        let bytes = if let Some(bytes) = &pending.bytes {
            bytes
        } else {
            recovered = load(&self.folder("fps-pending")?.join(&name))?;
            &recovered
        };
        let row: Value = serde_json::from_slice(bytes)?;
        if row["id"] != pending.id || !row["points"].is_array() {
            return Err(config::invalid("待保存的帧率记录损坏"));
        }
        write_once(&file, bytes)?;
        self.insert(row);
        if pending.bytes.is_none() {
            fs::remove_file(self.folder("fps-pending")?.join(&name))?;
        }
        Ok(())
    }

    pub(super) fn retry_due(&mut self, now: Instant) -> bool {
        if self.retry_at.is_some_and(|at| at <= now) {
            self.retry();
            return true;
        }
        false
    }

    pub(super) fn retry(&mut self) {
        if self.pending.is_empty() && self.retry_at.is_none() {
            return;
        }
        let mut message = String::new();
        let mut written = false;
        for mut entry in std::mem::take(&mut self.pending) {
            match self.archive(&entry) {
                Ok(()) => written = true,
                Err(e) => {
                    message = e.to_string();
                    if let Some(bytes) = &entry.bytes {
                        if self
                            .folder("fps-pending")
                            .and_then(|dir| {
                                write_once(&dir.join(format!("{}.json", entry.id)), bytes)
                            })
                            .is_ok()
                        {
                            entry.bytes = None;
                        }
                    }
                    self.pending.push(entry);
                }
            }
        }
        if !self.pending.is_empty() {
            let n = self.pending.len();
            let hint = if self.pending.iter().any(|p| p.bytes.is_some()) {
                "部分记录仅在内存中，请在退出前重试"
            } else {
                "已保留临时副本"
            };
            message = format!("{n} 局帧率记录未归档。{hint}，15 秒后自动重试。{message}");
        }
        if written || self.pending.is_empty() {
            if let Err(e) = self.folder("fps").and_then(|_| self.trim()) {
                message.push_str(&format!(" 已归档的帧率记录清理失败，将自动重试。{e}"));
            }
        }
        self.retry_at = (!message.is_empty()).then(|| Instant::now() + RETRY);
        self.warning = message;
    }
}
