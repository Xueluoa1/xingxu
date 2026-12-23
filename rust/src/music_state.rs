use crate::config::string;
use serde_json::{json, Value};
use url::Url;

// Ignore only the clock anchor for a stopped timeline. Media commands, lyrics,
// changes of session/cover and a paused seek must still reach the web views.
pub(super) fn same_idle_media(old: &Value, next: &Value) -> bool {
    match (old, next) {
        (Value::Null, Value::Null) => true,
        (Value::Object(a), Value::Object(b)) => {
            old["playing"] == false
                && next["playing"] == false
                && a.len() == b.len()
                && a.iter().all(|(k, v)| k == "at" || b.get(k) == Some(v))
                && a.contains_key("at") == b.contains_key("at")
        }
        _ => false,
    }
}

#[derive(Default)]
pub struct Clock {
    track: String,
    anchor: Option<(f64, u64, bool)>,
    timeline: Option<(f64, i64)>,
    advancing: Option<u64>,
    play_hint: Option<(bool, u64)>,
    seek_until: Option<u64>,
}
impl Clock {
    fn predicted(&self, now: u64) -> Option<f64> {
        self.anchor.map(|(pos, at, playing)| {
            pos + if playing {
                now.saturating_sub(at) as f64 / 1000.
            } else {
                0.
            }
        })
    }
    pub fn command(&mut self, cmd: &str, m: &mut Value, now: u64) -> bool {
        if m.is_null() {
            return false;
        }
        let playing = m["playing"] == true;
        let pos = if cmd == "play" {
            self.play_hint = Some((!playing, now + 15000));
            m["playing"] = json!(!playing);
            self.predicted(now)
                .unwrap_or(m["pos"].as_f64().unwrap_or(0.))
        } else if let Some(sec) = cmd
            .strip_prefix("seek:")
            .and_then(|s| s.parse::<f64>().ok())
        {
            self.seek_until = Some(now + 8000);
            self.timeline = None;
            self.advancing = None;
            sec
        } else {
            return false;
        };
        self.anchor = Some((pos, now, m["playing"] == true));
        m["pos"] = json!(pos);
        m["at"] = json!(now);
        true
    }
    pub fn apply(&mut self, m: &mut Value, now: u64) {
        if m.is_null() {
            *self = Self::default();
            return;
        }
        let key = format!(
            "{}|{}|{}",
            string(&m["title"]),
            string(&m["artist"]),
            string(&m["app"])
        );
        if self.track != key {
            *self = Self {
                track: key,
                ..Self::default()
            };
        }
        let raw = m["pos"].as_f64().unwrap_or(0.);
        let upd = m["upd"].as_i64().unwrap_or(0);
        let same_sample = self.timeline == Some((raw, upd));
        let mut playing = m["playing"] == true;
        if upd > 0 {
            if let Some((prev, last)) = self.timeline {
                if last != upd && raw - prev > 0.2 && raw - prev < (upd - last) as f64 / 1000. + 3.
                {
                    self.advancing = Some(now);
                }
            }
            self.timeline = Some((raw, upd));
            if let Some(t) = self.advancing {
                playing = now.saturating_sub(t) < 3000;
            }
        }
        if let Some((hint, until)) = self.play_hint {
            if now > until || hint == playing {
                self.play_hint = None
            } else {
                playing = hint;
            }
        }
        let mut pos = raw;
        let fresh = upd > 0 && now.saturating_sub(upd as u64) < 3000;
        if let Some(pred) = self.predicted(now) {
            if let Some(until) = self.seek_until {
                if now <= until && (raw - pred).abs() > 1.6 {
                    pos = pred
                } else {
                    self.seek_until = None;
                }
            } else if self.play_hint.is_some()
                || playing && (same_sample || !fresh || (raw - pred).abs() < 1.5)
            {
                pos = pred;
            }
        } else if playing && !fresh && upd > 0 {
            pos += now.saturating_sub(upd as u64) as f64 / 1000.;
        }
        if let Some(d) = m["dur"].as_f64().filter(|n| *n > 0.) {
            pos = pos.clamp(0., d);
        }
        self.anchor = Some((pos, now, playing));
        m["playing"] = json!(playing);
        m["at"] = json!(now);
        m["pos"] = json!(pos);
    }
}

#[derive(Default)]
pub struct Lyrics {
    pub key: String,
    entries: Vec<Value>,
    index: usize,
    pub epoch: u64,
    pub searching: bool,
}
impl Lyrics {
    pub fn start(&mut self, key: String, local: Option<String>) {
        self.key = key;
        self.epoch += 1;
        self.entries.clear();
        self.index = 0;
        self.searching = !self.key.is_empty();
        if let Some(s) = local.filter(|s| !s.is_empty()) {
            self.bind(&s);
        }
    }
    pub fn bind(&mut self, text: &str) {
        self.epoch += 1;
        self.searching = false;
        self.index = 0;
        self.entries.retain(|v| v["src"] != "本地绑定");
        self.entries
            .insert(0, json!({"src":"本地绑定","lrc":text,"tr":""}));
    }
    pub fn update(&mut self, epoch: u64, entries: &[Value], done: bool) -> bool {
        if self.epoch != epoch {
            return false;
        }
        self.entries = entries.to_vec();
        self.searching = !done && self.entries.is_empty();
        true
    }
    pub fn next(&mut self) -> usize {
        let n = self.entries.len();
        if n != 0 {
            self.index = (self.index + 1) % n;
        }
        n
    }
    pub fn payload(&self) -> Value {
        let song = self.entries.get(self.index).unwrap_or(&Value::Null);
        json!({"key":self.key,"src":string(&song["src"]),"lrc":string(&song["lrc"]),"tr":string(&song["tr"]),
            "idx":self.index,"total":self.entries.len(),"searching":self.searching})
    }
}
fn strip_ext(s: &str) -> &str {
    s.rsplit_once('.')
        .filter(|(_, e)| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "mp3" | "flac" | "wav" | "m4a" | "ogg" | "ape" | "aac" | "wma"
            )
        })
        .map_or(s, |(stem, _)| stem)
}
fn norm(s: &str) -> String {
    let mut depth = 0;
    strip_ext(s)
        .to_lowercase()
        .chars()
        .filter(|c| {
            if matches!(c, '（' | '(' | '【' | '[') {
                depth += 1;
                return false;
            }
            if matches!(c, '）' | ')' | '】' | ']') && depth > 0 {
                depth -= 1;
                return false;
            }
            depth == 0 && !c.is_whitespace() && !"-_·.,，。!！?？'\"".contains(*c)
        })
        .collect()
}
fn near(a: &str, b: &str) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && (a == b
            || a.chars().count().min(b.chars().count()) >= 2 && (a.contains(b) || b.contains(a)))
}
fn timed(s: &str) -> bool {
    s.split('[').skip(1).any(|v| {
        let n = v.bytes().take_while(u8::is_ascii_digit).count();
        n > 0
            && matches!(v.as_bytes().get(n), Some(b':' | b','))
            && v.as_bytes().get(n + 1).is_some_and(u8::is_ascii_digit)
    })
}
pub fn search(
    title: &str,
    artist: &str,
    mut fetch: impl FnMut(&str) -> Option<Value>,
    mut first: impl FnMut(&[Value]),
) -> Vec<Value> {
    let song_name = norm(title);
    let singer = norm(artist);
    let mut result = vec![];
    if song_name.is_empty() {
        return result;
    }
    let Ok(mut query) = Url::parse("https://music.163.com/api/search/get/web") else { return result };
    query
        .query_pairs_mut()
        .append_pair("type", "1")
        .append_pair("limit", "10")
        .append_pair("s", format!("{} {}", strip_ext(title), artist).trim());
    if let Some(hits) = fetch(query.as_str()) {
        let mut songs: Vec<_> = crate::config::list(&hits["result"]["songs"])
            .iter()
            .filter(|s| near(&norm(string(&s["name"])), &song_name))
            .collect();
        songs.sort_by_key(|s| {
            !crate::config::list(&s["artists"])
                .iter()
                .any(|a| near(&norm(string(&a["name"])), &singer))
        });
        for s in songs.into_iter().take(10) {
            let Some(id) = s["id"].as_u64() else { continue };
            let Some(raw) = fetch(&format!(
                "https://music.163.com/api/song/lyric?lv=-1&kv=-1&tv=-1&yv=-1&id={id}"
            )) else {
                continue;
            };
            let lrc = [&raw["yrc"]["lyric"], &raw["lrc"]["lyric"]]
                .into_iter()
                .filter_map(Value::as_str)
                .find(|v| timed(v));
            if let Some(l) = lrc {
                let artist = crate::config::list(&s["artists"])
                    .iter()
                    .map(|a| string(&a["name"]))
                    .collect::<Vec<_>>()
                    .join("/");
                result.push(json!({"src":format!("网易云音乐 · {} - {artist}",string(&s["name"])),"lrc":l,"tr":string(&raw["tlyric"]["lyric"])}));
                if result.len() == 1 {
                    first(&result)
                }
                if result.len() == 3 {
                    break;
                }
            }
        }
    }
    if result.is_empty() {
        let Ok(mut url) = Url::parse("https://lrclib.net/api/search") else { return result };
        url.query_pairs_mut()
            .append_pair("track_name", title)
            .append_pair("artist_name", artist);
        if let Some(v) = fetch(url.as_str()) {
            for s in crate::config::list(&v)
                .iter()
                .filter(|s| {
                    near(&norm(string(&s["trackName"])), &song_name)
                        && timed(string(&s["syncedLyrics"]))
                })
                .take(3)
            {
                result.push(json!({"src":format!("LRCLIB · {} - {}",string(&s["trackName"]),string(&s["artistName"])),"lrc":s["syncedLyrics"],"tr":""}));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn candidates_prefer_artist_preserve_yrc_translation_and_ignore_late_answers() {
        let mut seen = vec![];
        let mut first = vec![];
        let candidates = search(
            "星辰 (Live).flac",
            "甲",
            |url| {
                seen.push(url.to_owned());
                if url.contains("/api/search/get") {
                    Some(json!({"result":{"songs":[
                {"id":1,"name":"星辰","artists":[{"name":"乙"}]},
                {"id":2,"name":"无关","artists":[{"name":"甲"}]},
                {"id":3,"name":"星辰","artists":[{"name":"甲"}]}]}}))
                } else if url.ends_with("id=3") {
                    Some(
                        json!({"yrc":{"lyric":"[12,345](12,345,0)A"},"lrc":{"lyric":"[00:01]A"},"tlyric":{"lyric":"[00:01]译文"}}),
                    )
                } else {
                    Some(json!({"lrc":{"lyric":"[00:02]B"}}))
                }
            },
            |rows| first = rows.to_vec(),
        );
        assert_eq!(first.len(), 1);
        assert_eq!(first[0]["lrc"], "[12,345](12,345,0)A");
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0]["tr"], "[00:01]译文");
        assert_eq!(seen.len(), 3);
        let mut state = Lyrics::default();
        state.start("song".into(), None);
        let epoch = state.epoch;
        assert!(state.update(epoch, &candidates, true));
        assert_eq!(state.next(), 2);
        assert_eq!(state.payload()["lrc"], "[00:02]B");
        state.bind("[00:00]本地");
        assert!(!state.update(epoch, &first, true));
        assert_eq!(state.payload()["src"], "本地绑定");
        state.start("other".into(), None);
        assert!(!state.update(epoch, &candidates, true));
        assert_eq!(state.payload()["total"], 0);
    }
    #[test]
    fn lrclib_fallback_filters_names_and_plain_text() {
        let rows = search(
            "Song",
            "Artist",
            |url| {
                url.contains("lrclib.net").then(|| {
                    json!([
            {"trackName":"Another","syncedLyrics":"[00:01]A"},
            {"trackName":"Song","plainLyrics":"un-timed"},
            {"trackName":"Song!","artistName":"Artist","syncedLyrics":"[00:01]timed"}])
                })
            },
            |_| panic!(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["src"], "LRCLIB · Song! - Artist");
    }
    fn track(pos: f64, playing: bool, updated: u64) -> Value {
        json!({"title":"A","artist":"B","app":"P","dur":100,"pos":pos,"playing":playing,"upd":updated})
    }
    #[test]
    fn idle_media_skips_only_empty_or_identical_paused_updates() {
        let stopped = json!({"playing":false,"title":"A","pos":3.0,"thumb":"first","at":987});
        let mut later = stopped.clone();
        later["at"] = json!(1987);
        assert!(same_idle_media(&Value::Null, &Value::Null));
        assert!(same_idle_media(&stopped, &later));
        assert!(!same_idle_media(&stopped, &Value::Null));
        assert!(!same_idle_media(&Value::Null, &stopped));
        for (key, value) in [("playing", json!(true)), ("pos", json!(4.0)), ("title", json!("B")), ("thumb", json!("second"))] {
            let mut next = later.clone();
            next[key] = value;
            assert!(!same_idle_media(&stopped, &next));
            if key == "playing" {
                assert!(!same_idle_media(&next, &next));
                assert!(!same_idle_media(&next, &later));
            }
        }
    }
    #[test]
    fn timeline_reconciles_pause_seek_and_session_change() {
        let mut clock = Clock::default();
        let mut m = track(5., true, 10000);
        clock.apply(&mut m, 10000);
        let mut m = track(5., true, 10000);
        clock.apply(&mut m, 12000);
        assert_eq!(m["pos"], 7.);
        assert!(clock.command("seek:45", &mut m, 12000));
        let mut m = track(7., true, 12000);
        clock.apply(&mut m, 12500);
        assert_eq!(m["pos"], 45.5);
        let mut m = track(46., true, 13000);
        clock.apply(&mut m, 13000);
        assert_eq!(m["pos"], 46.);
        assert!(clock.command("play", &mut m, 13000));
        assert_eq!(m["playing"], false);
        let mut m = track(47., true, 14000);
        clock.apply(&mut m, 14000);
        assert_eq!(m["pos"], 46.);
        assert_eq!(m["playing"], false);
        let mut m = track(1., true, 15000);
        m["title"] = json!("next");
        clock.apply(&mut m, 15000);
        assert_eq!(m["pos"], 1.);
        clock.apply(&mut Value::Null, 15500);
        assert!(clock.anchor.is_none());
    }
}
