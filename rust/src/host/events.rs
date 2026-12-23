//! IPC, service events, page readiness and drag responses.
use super::{widget_on, App, Event};
use crate::{
    assets, config::{self, list, string}, edit,
    native::{self, IslandAccess},
};
use serde_json::{json, Value};
use std::time::Instant;
use wry::DragDropEvent;

impl App {
    pub fn send(&mut self, role: &str, ch: &str, v: Value) {
        if let Some(p) = self.panes.get_mut(role) {
            p.emit(ch, v)
        }
    }
    pub fn subscribed(&self, role: &str, ch: &str) -> bool {
        let s=&self.state;
        let media=matches!(ch,"media"|"lyrics");
        match role {
            "cc" => media && matches!(self.cc_page.as_str(),"music"|"home"),
            "island" => !media || s["island"]["music"]==true,
            "bar" => list(&s["tbw"]).iter().any(|w| if media {
                w["type"]=="lyric" && s["on"]["tlyric"]==true
            } else { ch=="sys" && w["type"]=="sys" }),
            "desk"|"deskTop" => list(&s["widgets"]).iter().any(|w| {
                widget_on(s,w,role=="deskTop") && if media {
                    w["type"]=="lyrics" || w["type"]=="music"
                } else {w["type"]==ch}
            }),
            _ => false,
        }
    }
    pub(crate) fn send_readings(&mut self,v:&Value,island:bool){
        self.broadcast_active("sys",v,island);
    }
    pub fn broadcast(&mut self, ch: &str, v: &Value) {
        self.broadcast_active(ch,v,true);
    }
    fn broadcast_active(&mut self,ch:&str,v:&Value,island:bool) {
        if matches!(ch,"media"|"lyrics"|"sys"|"fps") {
            for role in ["desk","deskTop","cc","bar","island"] {
                if (!island && role=="island") || !self.subscribed(role, ch) { continue; }
                let Some(pane) = self.panes.get_mut(role) else { continue };
                if ch=="sys" && !pane.is_shown(){continue}
                // The bar displays only CPU and memory. Do not wake its page
                // for changes to the desktop's disk and network counters.
                if role == "bar" && ch == "sys" {
                    if let (Some(cpu), Some(mem)) = (v["cpu"].as_u64(), v["mem"].as_u64()) {
                        if pane.bar_reading == Some((cpu, mem)) { continue; }
                        pane.bar_reading = Some((cpu, mem));
                    }
                }
                pane.emit(ch, v.clone());
            }
        } else {
            for (role,p) in &mut self.panes {
                if role!="weather-worker"{p.emit(ch,v.clone())}
            }
        }
    }
    pub fn reply(&self, role: &str, serial: u64, id: u64, data: Value) {
        if id != 0 {
            if let Some(p) = self.panes.get(role).filter(|p| p.serial == serial) {
                p.post("reply", vec![json!(id), data]);
            }
        }
    }

    pub fn ready(&mut self, role: &str, v: Value) {
        let Some(p) = self.panes.get_mut(role) else { return };
        if self.smoke { self.report.insert(role.into(), v); }
        p.ready = true;
        if role=="weather-worker" {
            for (city,job) in &self.services.pending {
                if job.role==role && job.serial==p.serial {
                    p.post("weather",vec![self.state["settings"]["wxSrc"].clone(),json!(city),json!(job.token)]);
                }
            }
            return;
        }
        for (ch, v) in std::mem::take(&mut p.queue) {
            p.post("emit", vec![json!(ch), v])
        }
        if role == "cc" && self.recovering_config {
            p.emit("relay:feedback", json!("配置文件损坏，当前使用恢复布局。可在设置中导入备份或重置配置，原文件会保留。"));
        }
        if !self.smoke && (role == "cc" || self.pause_reasons == 0)
            && (role != "bar" || p.rect.right > p.rect.left)
            && !(role == "island" && self.island_access == IslandAccess::Hidden) {
            if let Some(i)=&mut p.island{i.show(true);}
            p.window.show(role == "cc");
            p.visible = true;
            if role != "cc" {
                p.window.fit(p.rect, role);
            }
            if role=="island" {
                if let Some(page)=self.island_detail{p.emit("relay:nativeDetail",json!(page));}
            }
        }
        self.sync_extensions();
    }
    pub(super) fn event(&mut self, e: Event) {
        match e {
            Event::Backup(result) => self.backup_finished(*result),
            Event::Ipc(role, serial, raw) => {
                if !self.panes.get(&role).is_some_and(|p| p.serial == serial) {
                    return;
                }
                let Ok(mut req) = serde_json::from_str::<Value>(&raw.0) else { return };
                drop(raw);
                assets::translate(&mut req, false, role == "cc");
                let cmd = string(&req["cmd"]);
                let id = req["id"].as_u64().unwrap_or(0);
                match cmd {
                    "ready" => self.ready(&role, req["args"][0].clone()),
                    "pageError" => {
                        if self.smoke { self.errors.push(format!("{}: {}", role, req["args"][0])); }
                    }
                    _ => self.command(&role, serial, id, cmd, &req["args"]),
                }
                if cmd=="extension" {crate::widgets::wipe_data(&mut req["args"]);}
                if let Some(Value::String(secret)) = req.pointer_mut("/args/1/secret") {
                    drop(crate::vault::Secret(std::mem::take(secret)));
                }
            }
            Event::Drop(role, serial, e) => {
                let Some(p) = self.panes.get_mut(&role).filter(|p| p.serial == serial) else {
                    return;
                };
                let (kind, paths, point) = match e {
                    DragDropEvent::Enter { paths, position } => ("dragenter", paths, position),
                    DragDropEvent::Over { position } => ("dragover", vec![], position),
                    DragDropEvent::Drop { paths, position } => ("drop", paths, position),
                    DragDropEvent::Leave => ("dragleave", vec![], (0, 0)),
                    _ => return,
                };
                let paths: Vec<_> = paths
                    .iter()
                    .filter_map(|p| p.to_str())
                    .filter(|s| config::local(s).is_some())
                    .take(256)
                    .collect();
                if kind == "drop" {
                    p.grants = paths.iter().map(|p| config::key(p)).collect();
                    if let Some(g) = &mut self.gesture {
                        if g.started {
                            g.internal = Some(role.clone());
                        }
                    }
                }
                p.post("drag", vec![json!(kind), json!(paths), json!(point)]);
            }
            Event::Dragged(token, result) => {
                let Some(g) = self.gesture.as_mut().filter(|g| g.token == token) else {
                    return;
                };
                match result {
                    Ok(r) => {
                        if r.target.is_some() {
                            g.internal = r.target;
                        }
                        g.done = true;
                        g.at = Instant::now();
                        for role in ["desk", "deskTop"] {
                            self.send(
                                role,
                                "relay:shelfEnd",
                                json!({"token":token,"dropped":r.dropped}),
                            );
                        }
                        if !r.dropped || self.gesture.as_ref().is_none_or(|g| g.internal.is_none()) {
                            self.end_drag(r.dropped, None, None);
                        }
                    }
                    Err(e) => {
                        self.end_drag(false, None, Some(e));
                    }
                }
            }
            Event::Service(ch, v) => self.service_event(&ch, v),
            Event::Reply(role, serial, id, v) => self.reply(&role, serial, id, v),
        }
    }
    pub fn end_drag(&mut self, dropped: bool, accepted: Option<Vec<String>>, err: Option<String>) {
        let Some(g) = self.gesture.take() else { return };
        let old = self.state.clone();
        edit::settled(&mut self.state, &g.chosen, accepted.as_deref(), dropped);
        self.update(old, "");
        let (x, y) = native::cursor();
        let hover = self.panes.get("island").is_some_and(|p| p.inside(x, y));
        self.reply(
            "island",
            g.owner,
            g.request,
            json!({"ok":err.is_none(),"message":err,"started":g.started,"hover":hover}),
        );
    }

    pub fn hit(&mut self, role: &str, v: &Value) {
        if let Some(p) = self.panes.get_mut(role) {
            p.hit = v.clone();
            p.input_dirty = true;
            if !list(&v["rects"]).is_empty() || v["capture"] == true {
                p.last_empty = Instant::now();
            }
        }
    }
}
