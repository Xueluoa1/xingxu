use crate::config::string;
use serde_json::{json, Value};
use std::collections::VecDeque;

fn quiet(k: &str) -> bool {
    matches!(k, "clipboard" | "osd" | "track")
}

#[derive(Default)]
pub struct Queue {
    serial: u64,
    pending: VecDeque<(Value, u64)>,
    remaining: Option<u64>,
    pub panel: bool,
}
impl Queue {
    pub fn push(
        &mut self,
        current: &mut Value,
        mut next: Value,
        ms: u64,
        now: u64,
        full: bool,
    ) -> bool {
        let kind = string(&next["kind"]);
        let old = string(&current["kind"]);
        if full && quiet(kind) {
            return false;
        }
        if !old.is_empty() {
            let can_replace = match kind {
                "osd" | "clipboard" => quiet(old),
                "track" => matches!(old, "track" | "clipboard"),
                "timer" => true,
                "otp" => quiet(old) || old == "otp",
                _ => old == "clipboard",
            };
            if !can_replace {
                if quiet(kind) || self.pending.len() >= 24 {
                    return false;
                }
                self.pending.push_back((next, ms));
                return true;
            }
        }
        let id = if old == kind && matches!(kind, "osd" | "clipboard" | "otp") {
            current["id"].clone()
        } else {
            self.serial += 1;
            json!(self.serial)
        };
        next["id"] = id;
        next["until"] = json!(now + ms);
        self.remaining = None;
        *current = next;
        true
    }
    pub fn hold(&mut self, card: &mut Value, id: &Value, hold: bool, now: u64) {
        if card.is_null() || &card["id"] != id {
            return;
        }
        if hold {
            self.remaining.get_or_insert_with(|| {
                card["until"]
                    .as_u64()
                    .unwrap_or(now)
                    .saturating_sub(now)
                    .max(1)
            });
        } else if let Some(ms) = self.remaining.take() {
            card["until"] = json!(now + ms);
        }
    }
    pub fn finish_copy(&mut self, card: &mut Value, id: u64, now: u64) -> bool {
        if card["kind"] != "otp" || card["id"].as_u64() != Some(id) {
            return false;
        }
        self.remaining = None;
        card["copied"] = json!(true);
        card["until"] = json!(now + 1000);
        true
    }
    pub fn advance(
        &mut self,
        card: &mut Value,
        now: u64,
        full: bool,
        config: &Value,
        open: bool,
    ) -> bool {
        let enabled=|v:&Value| match string(&v["kind"]){
            "track"=>config["music"]==true && config["trackAlerts"]==true,
            "clipboard"=>config["clipboardEnabled"]==true && config["clipboardAlerts"]==true,
            "timer"=>config["timerAlerts"]==true,"osd"=>config["osdAlerts"]==true,
            "otp"=>config["otpAlerts"]==true && v.get("mailboxId").is_none_or(|id|
                crate::config::list(&config["mailboxes"]).iter().any(|m| &m["id"]==id && m["enabled"]!=false)),
            "notify"=>config["notifyAlerts"]==true,
            "privacy"=>config["privacyAlerts"]==true,
            "bilibili"=>config["bilibiliAlerts"]==true,
            "ai_quota"=>config["aiQuotaAlerts"]==true,
            "translate"=>config["translateAlerts"]==true,
            _=>config["alerts"]==true,
        } && !(full && quiet(string(&v["kind"])));
        self.pending.retain(|(v, _)| enabled(v));
        if card.is_null()
            || (!open
                && enabled(card)
                && (self.remaining.is_some() || card["until"].as_u64().unwrap_or(0) > now))
        {
            return false;
        }
        self.panel |= open;
        self.remaining = None;
        *card = Value::Null;
        if let Some((v, ms)) = self.pending.pop_front() {
            self.push(card, v, ms, now, full);
        }
        true
    }
    pub fn discard_kind(&mut self,card:&mut Value,k:&str){
        self.pending.retain(|(v,_)|v["kind"]!=k);
        if card["kind"]==k{self.remaining=None;*card=Value::Null;}
    }
    pub fn clear(&mut self, card: &mut Value) {
        self.panel = false;
        self.remaining = None;
        self.pending.clear();
        *card = Value::Null;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn priority_hover_click_and_fullscreen() {
        let mut queue = Queue::default();
        let mut card = Value::Null;
        let cfg = json!({"music":true,"trackAlerts":true,"alerts":true,"otpAlerts":true});
        assert!(!queue.push(&mut card, json!({"kind":"track"}), 10, 0, true));
        queue.push(&mut card, json!({"kind":"low"}), 10, 0, false);
        let id = card["id"].clone();
        assert!(queue.push(&mut card, json!({"kind":"otp"}), 10, 0, false));
        assert!(!queue.push(&mut card, json!({"kind":"track"}), 10, 0, false));
        queue.hold(&mut card, &id, true, 5);
        assert!(!queue.advance(&mut card, 100, false, &cfg, false));
        queue.hold(&mut card, &id, false, 100);
        assert!(!queue.advance(&mut card, 104, false, &cfg, false));
        assert!(queue.advance(&mut card, 105, false, &cfg, false));
        assert_eq!(card["kind"], "otp");
        let id = card["id"].as_u64().unwrap();
        assert!(queue.finish_copy(&mut card, id, 105));
        assert!(queue.advance(&mut card, 108, false, &cfg, true));
        assert!(queue.panel);
        assert!(card.is_null());
    }
}
