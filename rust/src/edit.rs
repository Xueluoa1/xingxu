use crate::config::{key, list, string};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
pub struct Undo {
    owner: u64,
    expires: Instant,
    removed: Removed,
}
enum Removed {
    Entries {
        collection: String,
        widget: Value,
        entries: Vec<(usize, Value)>,
    },
    History(Vec<(String, Vec<u8>)>),
}
fn target<'a>(s: &'a mut Value, kind: &str, id: &Value) -> Option<&'a mut Vec<Value>> {
    match kind {
        "shelf" => s["island"]["shelf"].as_array_mut(),
        "item" => s["widgets"]
            .as_array_mut()?
            .iter_mut()
            .find(|w| w["id"] == *id)?["items"]
            .as_array_mut(),
        "widget" => s["widgets"].as_array_mut(),
        "tbw" => s["tbw"].as_array_mut(),
        "todo" | "completed" => s["todos"].as_array_mut(),
        _ => None,
    }
}
impl Undo {
    pub fn remove(s: &mut Value, role: &str, owner: u64, kind: &str, arg: &Value) -> Option<Self> {
        let allowed = match kind {
            "shelf" => matches!(role, "island" | "cc"),
            "tbw" => role == "cc",
            "item" | "widget" => matches!(role, "desk" | "deskTop" | "cc"),
            "todo" | "completed" => role != "bar",
            _ => false,
        };
        if !allowed {
            return None;
        }
        let rows = target(s, kind, &arg["id"])?;
        let mut entries = vec![];
        for (index, row) in rows.iter().enumerate() {
            let take = match kind {
                "shelf" => {
                    arg.get("paths").is_none()
                        || list(&arg["paths"])
                            .iter()
                            .any(|p| key(string(p)) == key(string(&row["p"])))
                }
                "item" => row["p"] == arg["path"],
                "completed" => row["d"] == true,
                "todo" => {
                    arg["i"] == index
                        && row["t"] == arg["t"]
                        && (arg["id"].is_null() || row["id"] == arg["id"])
                }
                _ => row["id"] == arg["id"],
            };
            if take {
                entries.push((index, row.clone()));
            }
        }
        if entries.is_empty() {
            return None;
        }
        for (i, _) in entries.iter().rev() {
            rows.remove(*i);
        }
        Some(Self::new(
            owner,
            Removed::Entries {
                collection: kind.into(),
                widget: arg["id"].clone(),
                entries,
            },
        ))
    }
    fn new(owner: u64, removed: Removed) -> Self {
        Self {
            owner,
            expires: Instant::now() + Duration::from_secs(5),
            removed,
        }
    }
    pub fn history(owner: u64, rows: Vec<(String, Vec<u8>)>) -> Option<Self> {
        (!rows.is_empty()).then(|| Self::new(owner, Removed::History(rows)))
    }
    pub fn valid(&self, owner: u64) -> bool {
        self.owner == owner && self.alive()
    }
    pub fn alive(&self) -> bool {
        self.expires > Instant::now()
    }
    pub fn restore(&self, s: &mut Value, fps: &crate::fps::Fps) -> std::io::Result<bool> {
        let (collection, widget, entries) = match &self.removed {
            Removed::Entries {
                collection,
                widget,
                entries,
            } => (collection, widget, entries),
            Removed::History(rows) => return fps.restore_history(rows).map(|()| true),
        };
        let Some(rows) = target(s, collection, widget) else {
            return Ok(false);
        };
        for (i, row) in entries {
            let same = |v: &Value| {
                if matches!(collection.as_str(), "item" | "shelf") {
                    key(string(&v["p"])) == key(string(&row["p"]))
                } else {
                    v["id"] == row["id"]
                }
            };
            if !rows.iter().any(same) && (collection != "shelf" || rows.len() < 24) {
                rows.insert((*i).min(rows.len()), row.clone());
            }
        }
        Ok(true)
    }
}
pub fn settled(s: &mut Value, chosen: &[String], accepted: Option<&[String]>, dropped: bool) {
    if !dropped || s["island"]["shelfAutoRemove"] != true {
        return;
    }
    if let Some(rows) = s["island"]["shelf"].as_array_mut() {
        rows.retain(|row| {
            let p = key(string(&row["p"]));
            !(chosen.iter().any(|k| key(k) == p)
                && accepted.is_none_or(|a| a.iter().any(|k| key(k) == p)))
        });
    }
}
pub fn add(s: &mut Value, items: &[Value]) -> Value {
    let Some(shelf) = s.get_mut("island").and_then(|i| i.get_mut("shelf")).and_then(Value::as_array_mut) else {
        return json!({"count":0,"duplicates":0,"invalid":items.len(),"full":false});
    };
    let (mut count, mut duplicates, mut invalid, mut full) = (0, 0, 0, false);
    for v in items.iter().take(256) {
        let Some(p) = crate::config::local(string(v)).filter(|p| p.exists()) else {
            invalid += 1;
            continue;
        };
        let path = p.to_string_lossy();
        if shelf.iter().any(|w| key(string(&w["p"])) == key(&path)) {
            duplicates += 1;
            continue;
        }
        if shelf.len() >= 24 {
            full = true;
            continue;
        }
        shelf.push(json!({"p":path,"n":p.file_name().unwrap_or(p.as_os_str()).to_string_lossy()}));
        count += 1;
    }
    json!({"count":count,"duplicates":duplicates,"invalid":invalid,"full":full})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_settlement() {
        let mut s = json!({"island":{"shelfAutoRemove":true,"shelf":[{"p":"C:/A/m.txt"},{"p":"C:/B/m.txt"}]}});
        let files = vec!["C:/A/m.txt".into(), "C:/B/m.txt".into()];
        settled(&mut s, &files, None, false);
        assert_eq!(list(&s["island"]["shelf"]).len(), 2);
        settled(&mut s, &files, Some(&files[1..]), true);
        assert_eq!(s["island"]["shelf"][0]["p"], files[0]);
        s["island"]["shelfAutoRemove"] = json!(false);
        settled(&mut s, &files, None, true);
        assert_eq!(list(&s["island"]["shelf"]).len(), 1);
    }
    #[test]
    fn undo_order_and_owner() {
        let mut s = json!({"todos":[{"id":"a","t":"1","d":true},{"id":"b","t":"2","d":false},{"id":"c","t":"3","d":true}]});
        let before = s.clone();
        let u = Undo::remove(&mut s, "island", 7, "completed", &json!({})).unwrap();
        assert!(!u.valid(8));
        assert!(u.valid(7));
        u.restore(
            &mut s,
            &crate::fps::Fps::new(std::env::temp_dir().join("fps")),
        )
        .unwrap();
        assert_eq!(s, before);
    }
}
