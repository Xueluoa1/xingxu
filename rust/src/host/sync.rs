//! Apply configuration changes and synchronize panes and services.
use super::{widget_on, App};
use crate::{config::{self, list}, native::{self, IslandAccess}};
use serde_json::{json, Value};

impl App {
    pub fn sync(&mut self, except: &str) -> Result<(), String> {
        self.sync_changed(except,None)
    }
    fn sync_changed(&mut self,except:&str,previous:Option<&Value>)->Result<(),String>{
        let first_new=self.next;
        let changed=|keys:&[&str]|previous.is_none_or(|old|keys.iter().any(|&k|old[k]!=self.state[k]));
        let update_env=changed(&["settings","tb","on","island","extensions","widgets"]);
        let update_bar=changed(&["settings","tb","on","tbw","tbOff","ly","todos"]);
        let update_island=changed(&["settings","island","on","ly","preset","todos"]);
        if self.state["on"]["island"] != true && self.coach == 0 {
            self.island_access = IslandAccess::Normal;
            self.island_move = None;
        }
        if self.state["island"]["renderer"]=="webview" || self.state["on"]["island"]!=true {
            self.native_failed=false;
            self.island_detail=None;
        }
        if self.panes.get("island").is_some_and(|p|p.island.is_some()!=self.use_native() ||
            p.island.as_ref().is_some_and(|i|i.needs_resize(self.layout("island"),self.disp("island").scale,&self.state["island"]))) {
            self.panes.remove("island");
            self.tab.clear();
        }
        if self.state["settings"]["barRenderer"]=="webview"||self.state["on"]["tbw"]!=true{self.bar_failed=false;}
        if self.panes.get("bar").is_some_and(|p|{
            let r=self.layout("bar");
            p.bar.is_some()!=self.use_native_bar() || p.bar.is_some() &&
                (p.scale!=self.disp("bar").scale || (r.right-r.left,r.bottom-r.top)!=(p.rect.right-p.rect.left,p.rect.bottom-p.rect.top))
        }){self.panes.remove("bar");}
        native::set_tray_checks(&self.state, self.island_access);
        let update_env=self.refresh_wallpapers() || update_env;
        let s = &self.state;
        let ws = list(&s["widgets"]);
        let widgets = s["on"]["widgets"] == true;
        let want = [
            (
                "desk",
                ws.iter().any(|w| widget_on(s, w, false)),
            ),
            (
                "deskTop",
                ws.iter().any(|w| widget_on(s, w, true)),
            ),
            ("bar", s["on"]["tbw"] == true && list(&s["tbw"]).iter().any(|w| w["type"]!="lyric" || s["on"]["tlyric"]==true)),
            ("island", s["on"]["island"] == true || self.coach > 0),
        ];
        for (role, needed) in want {
            if needed || self.smoke {
                self.create(role, "")?;
            } else if role != "deskTop" || !widgets {
                self.panes.remove(role);
            }
        }
        let mail_active = self.pause_reasons==0 && self.panes.contains_key("island") && self.state["on"]["island"]==true && self.state["island"]["otpAlerts"]==true;
        let listen = self.pause_reasons == 0 && !self.smoke && self.panes.contains_key("island")
            && self.state["island"]["clipboardEnabled"] == true;
        self.services.clips.listen(listen.then_some(self.controller.0));
        self.services.mail.sync(&self.state["island"]["mailboxes"],mail_active,&self.bus);
        self.sync_extensions();
        let keys: Vec<_> = self.panes.keys().cloned().collect();
        for role in keys {
            if role=="weather-worker"{continue}
            let r = self.layout(&role);
            let scale = self.disp(&role).scale;
            let fresh=self.panes[&role].serial>=first_new;
            let env = (fresh||update_env).then(||self.env(&role));
            let Some(p) = self.panes.get_mut(&role) else { continue };
            if role != "cc" {
                if (p.rect.left, p.rect.top, p.rect.right, p.rect.bottom)
                    != (r.left, r.top, r.right, r.bottom)
                {
                    if let Some(i)=&mut p.island{i.place(r);}
                    p.window.fit(r, &role);
                    p.rect = r;
                }
                p.scale = scale;
                p.input_dirty = true;
            }
            if p.bar.is_some() {
                if fresh || update_bar {p.emit("state",config::native_bar_view(&self.state));}
            } else if p.island.is_some() {
                if fresh || update_island {p.emit("state",config::view(&self.state,&role));}
            } else if role!=except {
                p.emit("state",config::view(&self.state,&role));
            }
            if let Some(env)=env {p.emit("env",env);}
        }
        self.send("island", "island:live", self.live());
        Ok(())
    }

    pub fn update(&mut self, old: Value, except: &str) -> bool {
        self.commit(old, except, false)
    }
    pub fn commit(&mut self, old: Value, except: &str, replace: bool) -> bool {
        let recover = replace && self.recovering_config;
        if !recover && old == self.state {
            return true;
        }
        let auto_changed = !self.isolated && old["settings"]["auto"] != self.state["settings"]["auto"];
        if auto_changed {
            if let Err(e) = crate::taskbar::autostart(self.state["settings"]["auto"] == true) {
                self.state = old;
                self.broadcast("relay:feedback", &json!(e.to_string()));
                let _ = self.sync("");
                return false;
            }
        }
        let weather_source_changed = old["settings"]["wxSrc"] != self.state["settings"]["wxSrc"];
        let saved = if recover {
            config::finish_recovery(&self.profile, &self.state)
        } else if self.recovering_config {
            config::save_recovery(&self.profile, &self.state)
        } else {
            config::save(&self.profile, &self.state)
        };
        if let Err(e) = saved {
            if !self.isolated && old["settings"]["auto"] != self.state["settings"]["auto"] {
                let _ = crate::taskbar::autostart(old["settings"]["auto"] == true);
            }
            self.state = old;
            self.broadcast("relay:feedback", &json!(format!("保存配置失败：{e}")));
            let _ = self.sync("");
            return false;
        }
        self.revision=self.revision.wrapping_add(1);
        if recover { self.recovering_config = false; }
        if recover || ["widgets","island","settings"].iter().any(|k|old[*k] != self.state[*k]) {
            self.assets.changed();
        }
        if weather_source_changed {
            self.services.weather = json!({});
            self.expire_weather(true);
            self.broadcast("weather", &Value::Null);
        }
        if let Err(e) = self.sync_changed(except,Some(&old)) {
            native::warn(&e)
        }
        true
    }
}
