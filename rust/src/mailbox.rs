mod imap;
mod otp;
#[cfg(test)]
mod tests;
mod vault;
pub use vault::migrate_legacy_secrets;

use crate::{
    config::{list, string},
    host::{App, Bus, Event},
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    net::{Shutdown, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
type MailResult<T> = Result<T, &'static str>;

#[derive(Clone, PartialEq)]
struct Endpoint {
    email: String,
    host: String,
    port: u16,
}
fn valid_host(host: &str) -> bool {
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    host.len() <= 128
        && (2..=24).contains(&tld.len())
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && !matches!(tld, "local" | "internal" | "lan" | "localhost" | "onion")
        && host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
impl Endpoint {
    fn parse(v: &Value) -> MailResult<Self> {
        let email = string(&v["email"]).trim().to_ascii_lowercase();
        let (user, domain) = email.split_once('@').ok_or("邮箱地址无效")?;
        if email.len() > 128
            || user.is_empty()
            || user.len() > 64
            || user
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || "@\"'\\<>".contains(c))
            || !valid_host(domain)
        {
            return Err("邮箱地址无效");
        }
        let mut host = string(&v["host"]).trim().to_ascii_lowercase();
        if host.is_empty() {
            host = match domain {
                "qq.com" | "foxmail.com" | "vip.qq.com" => "imap.qq.com".into(),
                "exmail.qq.com" => "imap.exmail.qq.com".into(),
                "gmail.com" | "googlemail.com" => "imap.gmail.com".into(),
                "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => {
                    "outlook.office365.com".into()
                }
                "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com".into(),
                "sina.cn" => "imap.sina.com".into(),
                "163.com" | "126.com" | "yeah.net" | "188.com" | "aliyun.com" | "sina.com"
                | "sohu.com" | "139.com" | "189.cn" | "wo.cn" | "2925.com" => {
                    format!("imap.{domain}")
                }
                _ => return Err("请在自定义服务器中填写 IMAP 地址"),
            }
        }
        if !valid_host(&host) {
            return Err("请输入有效的公网 IMAP 服务器域名");
        }
        let port = match &v["port"] {
            Value::Null => 993,
            Value::String(s) if s.is_empty() => 993,
            Value::String(s) => s.parse().map_err(|_| "端口无效")?,
            n => n
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .ok_or("端口无效")?,
        };
        if port == 0 {
            return Err("端口无效");
        }
        Ok(Self { email, host, port })
    }
    fn record(&self, id: &str, enabled: bool) -> Value {
        json!({"id":id,"email":self.email,"host":self.host,"port":self.port,"enabled":enabled})
    }
}
pub fn sanitize(v: &Value) -> Value {
    let mut ids = HashSet::new();
    let mut emails = HashSet::new();
    Value::Array(
        list(v)
            .iter()
            .filter_map(|item| {
                let id = string(&item["id"]);
                let ep = Endpoint::parse(item).ok()?;
                if !vault::valid_id(id) || emails.contains(&ep.email) || !ids.insert(id.to_ascii_lowercase()) {
                    return None;
                }
                emails.insert(ep.email.clone());
                Some(ep.record(id, item["enabled"] != false))
            })
            .take(8)
            .collect(),
    )
}

// Older Rust exports always contained an empty list, even when mailboxes were bound.
// Mark new backups so an explicitly empty backup can still be restored faithfully.
const BACKUP_VERSION: &str = "mailboxBackupVersion";

pub fn export_config(state: &mut Value) {
    state[BACKUP_VERSION] = json!(1);
    state["island"]["mailboxes"] = sanitize(&state["island"]["mailboxes"]);
}

pub fn import_config(state: &mut Value, current: &Value) -> MailResult<()> {
    let marked = state.as_object_mut().and_then(|o| o.remove(BACKUP_VERSION)) == Some(json!(1));
    let incoming = &mut state["island"]["mailboxes"]; // config::read already sanitized it.
    if list(incoming).is_empty() && !marked {
        *incoming = current.clone();
        return Ok(());
    }
    let existing = list(current);
    for item in incoming.as_array_mut().ok_or("邮箱配置无效")? {
        let endpoint = Endpoint::parse(item)?;
        if let Some(local) = existing.iter().find(|a| Endpoint::parse(a).as_ref() == Ok(&endpoint)) {
            // DPAPI seals the ID, email and destination together. A backup from another
            // installation can have a different ID for the very same binding.
            item["id"] = local["id"].clone();
        } else if existing.iter().any(|a| string(&a["id"]).eq_ignore_ascii_case(string(&item["id"]))) {
            let guid = windows::core::GUID::new().map_err(|_| "无法为导入的邮箱分配标识")?;
            item["id"] = json!(format!("mb_{:032x}", guid.to_u128()));
        }
    }
    Ok(())
}
#[derive(Default, Clone)]
struct Stop(Arc<(Mutex<(bool, Option<TcpStream>)>, Condvar)>);
impl Stop {
    fn stopped(&self) -> bool {
        self.0 .0.lock().unwrap().0
    }
    fn attach(&self, s: &TcpStream) -> MailResult<()> {
        let mut state = self.0 .0.lock().unwrap();
        if state.0 {
            return Err("已取消");
        }
        state.1 = Some(s.try_clone().map_err(|_| "邮箱连接失败")?);
        Ok(())
    }
    fn cancel(&self) {
        let mut s = self.0 .0.lock().unwrap();
        s.0 = true;
        if let Some(socket) = s.1.take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        self.0 .1.notify_all();
    }
    fn sleep(&self, d: Duration) -> bool {
        self.0
             .1
            .wait_timeout_while(self.0 .0.lock().unwrap(), d, |s| !s.0)
            .unwrap()
            .0
             .0
    }
}
struct Worker {
    token: u64,
    ep: Endpoint,
    stop: Stop,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.cancel()
    }
}
struct Job {
    serial: u64,
    id: u64,
    key: String,
    ep: Endpoint,
    sealed: Option<Vec<u8>>,
    stop: Stop,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.cancel()
    }
}
pub struct Mail {
    dir: PathBuf,
    serial: u64,
    workers: HashMap<String, Worker>,
    jobs: HashMap<u64, Job>,
    status: HashMap<String, Value>,
    recent: Vec<(String, Instant)>,
}
impl Mail {
    pub fn new(profile: &Path) -> Self {
        Self {
            dir: profile.into(),
            serial: 0,
            workers: HashMap::new(),
            jobs: HashMap::new(),
            status: HashMap::new(),
            recent: vec![],
        }
    }
    pub fn stop(&mut self) {
        self.workers.clear();
        for job in self.jobs.values() {
            job.stop.cancel();
        }
        self.status.clear();
        self.recent.clear();
    }
    pub fn finish_import(&mut self, accounts: &Value) {
        for job in self.jobs.values() {
            job.stop.cancel();
        }
        vault::prune(&self.dir, accounts)
    }
    fn token(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }
    pub fn statuses(&self, accounts: &Value) -> Value {
        Value::Array(
            list(accounts)
                .iter()
                .map(|a| {
                    let mut v = a.clone();
                    let status = self.status.get(string(&a["id"]));
                    let (s, d) = if a["enabled"] == false {
                        ("paused", "已暂停")
                    } else if let Some(st) = status {
                        (string(&st[0]), string(&st[1]))
                    } else {
                        ("idle", "待命")
                    };
                    v["state"] = json!(s);
                    v["detail"] = json!(d);
                    v
                })
                .collect(),
        )
    }
    pub fn sync(&mut self, accounts: &Value, active: bool, bus: &Bus) {
        self.workers.retain(|id, w| {
            active
                && list(accounts).iter().any(|a| {
                    a["enabled"] == true
                        && a["id"] == id.as_str()
                        && Endpoint::parse(a).ok().as_ref() == Some(&w.ep)
                })
        });
        self.status.retain(|id, _| self.workers.contains_key(id));
        if !active {
            return;
        }
        for a in list(accounts).iter().filter(|a| a["enabled"] == true) {
            let id = string(&a["id"]);
            if self.workers.contains_key(id) {
                continue;
            }
            let Ok(ep) = Endpoint::parse(a) else { continue };
            let token = self.token();
            let stop = Stop::default();
            self.workers.insert(
                id.into(),
                Worker {
                    token,
                    ep: ep.clone(),
                    stop: stop.clone(),
                },
            );
            let (dir, id, bus) = (self.dir.clone(), id.to_owned(), bus.clone());
            std::thread::spawn(move || {
                let mut after = None;
                let mut validity = None;
                let mut offline = Instant::now();
                let mut delay = 3;
                let status = |state: &str, detail: &str| {
                    bus.send(Event::Service(
                        "mail:status".into(),
                        json!([id, token, state, detail]),
                    ))
                };
                while !stop.stopped() {
                    status("connecting", "正在连接…");
                    let mut secret = match vault::read(&dir, &id, &ep) {
                        Ok(s) => s,
                        Err(e) => {
                            status("error", e);
                            break;
                        }
                    };
                    let opened = imap::connect(&ep, &secret, &stop);
                    unsafe { vault::wipe(secret.as_bytes_mut()) }
                    let result = opened.and_then(|mut session| {
                        if after.is_none()
                            || validity != session.validity
                            || offline.elapsed() > Duration::from_secs(300)
                        {
                            after = Some(session.max_uid)
                        }
                        validity = session.validity;
                        status(
                            "ready",
                            if session.idle {
                                "实时待命中"
                            } else {
                                "轮询待命中"
                            },
                        );
                        delay = 3;
                        while !stop.stopped() {
                            session.new_mail(after.as_mut().unwrap(), |code, source| {
                                if !stop.stopped() {
                                    bus.send(Event::Service(
                                        "mail:otp".into(),
                                        json!([id, token, code, source]),
                                    ))
                                }
                            })?;
                            offline = Instant::now();
                            session.wait(&stop)?;
                        }
                        Ok(())
                    });
                    if stop.stopped() {
                        break;
                    }
                    let e = result.err().unwrap_or("邮箱连接中断");
                    if e == imap::AUTH {
                        status("error", e);
                        break;
                    }
                    status("retrying", e);
                    if stop.sleep(Duration::from_secs(delay)) {
                        break;
                    }
                    delay = (delay * 2).min(60);
                }
            });
        }
    }
    fn verify(
        &mut self,
        serial: u64,
        id: u64,
        cmd: &str,
        arg: &Value,
        accounts: &Value,
        bus: &Bus,
    ) -> MailResult<()> {
        if !self.jobs.is_empty() {
            return Err("邮箱连接测试进行中，请稍后再试");
        }
        let bind = cmd == "mail-bind";
        let (ep, mut secret, key) = if bind {
            let ep = Endpoint::parse(arg)?;
            if list(accounts).len() >= 8 && !list(accounts).iter().any(|a| a["email"] == ep.email) {
                return Err("最多支持绑定 8 个邮箱账号");
            }
            let secret = string(&arg["secret"]).trim();
            if secret.is_empty() || secret.len() > 512 || secret.chars().any(char::is_control) {
                return Err("请输入有效的邮箱客户端授权码");
            }
            let guid = windows::core::GUID::new().map_err(|_| "无法生成邮箱绑定标识")?;
            (ep, secret.to_owned(), format!("mb_{:032x}", guid.to_u128()))
        } else {
            let key = string(arg);
            let account = list(accounts)
                .iter()
                .find(|a| a["id"] == key)
                .ok_or("未找到该邮箱配置")?;
            let ep = Endpoint::parse(account)?;
            let secret = vault::read(&self.dir, key, &ep)?;
            (ep, secret, key.to_owned())
        };
        let sealed = if bind {
            Some(vault::protect(&key, &ep, &secret)?)
        } else {
            None
        };
        let token = self.token();
        let stop = Stop::default();
        self.jobs.insert(
            token,
            Job {
                serial,
                id,
                key,
                ep: ep.clone(),
                sealed,
                stop: stop.clone(),
            },
        );
        let bus = bus.clone();
        std::thread::spawn(move || {
            let result = imap::connect(&ep, &secret, &stop).map(|_| ());
            unsafe { vault::wipe(secret.as_bytes_mut()) }
            bus.send(Event::Service(
                "mail:verified".into(),
                json!([token, result.err()]),
            ));
        });
        Ok(())
    }
}
impl App {
    pub(crate) fn mailbox_status(&self) -> Value {
        let mut status = self.services.peripherals.clone();
        status["coach"] = json!(self.coach);
        status["mailboxes"] = self
            .services
            .mail
            .statuses(&self.state["island"]["mailboxes"]);
        status
    }
    pub(crate) fn mail_command(&mut self, serial: u64, id: u64, cmd: &str, arg: &Value) {
        let current = &self.state["island"]["mailboxes"];
        if matches!(cmd, "mail-bind" | "mail-test") {
            if let Err(e) = self
                .services
                .mail
                .verify(serial, id, cmd, arg, current, &self.bus)
            {
                self.reply("cc", serial, id, json!({"ok":false,"error":e}))
            }
            return;
        }
        let key = if cmd == "mail-toggle" {
            string(&arg["id"])
        } else {
            string(arg)
        };
        let mut accounts = list(current).to_vec();
        let Some(idx) = accounts.iter().position(|a| a["id"] == key) else {
            self.reply(
                "cc",
                serial,
                id,
                json!({"ok":false,"error":"未找到该邮箱配置"}),
            );
            return;
        };
        for job in self
            .services
            .mail
            .jobs
            .values()
            .filter(|j| accounts[idx]["email"] == j.ep.email)
        {
            job.stop.cancel()
        }
        if cmd == "mail-remove" {
            accounts.remove(idx);
        } else {
            accounts[idx]["enabled"] = json!(arg["enabled"] == true);
        }
        let old = self.state.clone();
        self.state["island"]["mailboxes"] = json!(accounts);
        self.update(old, "");
        let persisted = self.state["island"]["mailboxes"] == json!(accounts);
        if persisted {
            vault::prune(&self.profile, &self.state["island"]["mailboxes"])
        }
        self.reply("cc", serial, id, json!({"ok":persisted}));
    }
    pub(crate) fn mail_event(&mut self, ch: &str, v: &Value) {
        if ch == "mail:verified" {
            let Some(job) = v[0]
                .as_u64()
                .and_then(|t| self.services.mail.jobs.remove(&t))
            else {
                return;
            };
            if !self.panes.get("cc").is_some_and(|p| p.serial == job.serial) {
                return;
            }
            let result = (|| -> MailResult<Value> {
                if job.stop.stopped() {
                    return Err("邮箱操作已取消");
                }
                if !v[1].is_null() {
                    return Ok(json!({"ok":false,"error":v[1]}));
                }
                let Some(sealed) = job.sealed.as_deref() else {
                    return Ok(json!({"ok":true}));
                };
                let mut accounts = list(&self.state["island"]["mailboxes"]).to_vec();
                let existing = accounts.iter().position(|a| a["email"] == job.ep.email);
                let record = job.ep.record(&job.key, true);
                match existing {
                    Some(i) => accounts[i] = record,
                    None if accounts.len() < 8 => accounts.push(record),
                    _ => return Err("最多支持绑定 8 个邮箱账号"),
                }
                vault::save(&self.profile, &job.key, sealed)?;
                let old = self.state.clone();
                self.state["island"]["mailboxes"] = json!(accounts);
                self.update(old, "");
                let saved = &self.state["island"]["mailboxes"];
                vault::prune(&self.profile, saved);
                if saved != &json!(accounts) {
                    return Err("邮箱配置保存失败");
                }
                Ok(
                    json!({"ok":true,"email":job.ep.email,"host":job.ep.host,"port":job.ep.port,"updated":existing.is_some()}),
                )
            })();
            self.reply(
                "cc",
                job.serial,
                job.id,
                result.unwrap_or_else(|e| json!({"ok":false,"error":e})),
            );
            return;
        }
        let key = string(&v[0]);
        if !self
            .services
            .mail
            .workers
            .get(key)
            .is_some_and(|w| v[1] == w.token)
        {
            return;
        }
        if !self.mail_enabled(key) {
            return;
        }
        if ch == "mail:status" {
            self.services
                .mail
                .status
                .insert(key.into(), json!([v[2], v[3]]));
            self.send("cc", "island:status", self.mailbox_status());
        } else if ch == "mail:otp" {
            let code = string(&v[2]);
            let recent = &mut self.services.mail.recent;
            recent.retain(|(_, i)| i.elapsed() < Duration::from_secs(120));
            if !recent.iter().any(|(s, _)| s == code) {
                if recent.len() >= 64 {
                    recent.remove(0);
                }
                recent.push((code.into(), Instant::now()));
                self.push_notice(
                    json!({"kind":"otp","code":code,"source":v[3],"mailboxId":key}),
                    10000,
                );
            }
        }
    }
    fn mail_enabled(&self, key: &str) -> bool {
        self.panes.contains_key("island")
            && self.state["on"]["island"] == true
            && self.state["island"]["otpAlerts"] == true
            && list(&self.state["island"]["mailboxes"])
                .iter()
                .any(|a| a["id"] == key && a["enabled"] == true)
    }
    pub(crate) fn copy_mail_code(&mut self, id: &Value) -> bool {
        let card = &self.services.notice;
        if card["kind"] != "otp"
            || &card["id"] != id
            || card["copied"] == true
            || !self.mail_enabled(string(&card["mailboxId"]))
        {
            return false;
        }
        if !self
            .services
            .clips
            .copy_otp(self.controller.0, string(&card["code"]))
        {
            return false;
        }
        self.services
            .finish_otp_copy(id.as_u64().unwrap_or_default());
        self.send("island", "island:live", self.live());
        true
    }
}
