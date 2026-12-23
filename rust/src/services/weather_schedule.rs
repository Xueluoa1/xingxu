//! Collect the same city keys that desktop, pinned and taskbar cards use.
use super::{App, Value, config, string};
use crate::host::widget_on;

fn cities(s: &Value, desk: bool, pinned: bool, bar: bool) -> Vec<&str> {
    let mut keys = Vec::new();
    let default = string(&s["settings"]["city"]).trim();
    for city in std::iter::once(default)
        .chain(config::list(&s["widgets"]).iter()
            .filter(|w| w["type"]=="weather" &&
                ((desk && widget_on(s,w,false)) || (pinned && widget_on(s,w,true))))
            .map(|w| string(&w["city"]).trim()))
        .chain(config::list(&s["tbw"]).iter()
            .filter(|w| bar && w["type"]=="weather")
            .map(|w| string(&w["city"]).trim()))
    {
        if !city.is_empty() && city.len() <= 200 && !keys.contains(&city) { keys.push(city); }
    }
    keys
}

fn due(v: &Value, now: u64) -> bool {
    let ttl = if v["err"].is_null() { 1_800_000 } else { 300_000 };
    v["at"].as_u64().is_none_or(|at| at>now || now-at >= ttl)
}

fn evict(cache: &mut Value, active: &[&str], now: u64) -> Vec<String> {
    let Some(map) = cache.as_object_mut() else {return vec![]};
    let mut extra: Vec<_> = map.iter().filter(|(k,_)| !active.contains(&k.as_str()))
        .map(|(k,v)|(v["at"].as_u64().unwrap_or(0),k.to_owned())).collect();
    extra.sort_unstable_by(|a,b|b.cmp(a));
    let mut removed = vec![];
    for (idx,(at,key)) in extra.into_iter().enumerate() {
        if idx >= 8 || now.saturating_sub(at) >= 1_800_000 {
            map.remove(&key);
            removed.push(key);
        }
    }
    removed
}

impl App {
    pub(super) fn schedule_weather(&mut self) {
        let shown=|role:&str| self.panes.get(role).is_some_and(|p|p.is_shown());
        let keys=cities(&self.state,shown("desk"),shown("deskTop"),shown("bar"));
        let now=config::now();
        let dropped=evict(&mut self.services.weather,&keys,now);
        let slots=3usize.saturating_sub(self.services.pending.len());
        let todo: Vec<_>=keys.into_iter().filter(|k| !self.services.pending.contains_key(*k)
            && due(&self.services.weather[*k],now)).take(slots).map(str::to_owned).collect();
        if !dropped.is_empty() { self.broadcast("weather:drop",&serde_json::json!(dropped)); }
        if todo.is_empty() {return}
        let src=string(&self.state["settings"]["wxSrc"]).to_owned();
        for key in todo { self.weather_request(&key,&src,None); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn independent_cities_follow_visible_widgets_and_deduplicate() {
        let mut s=json!({"on":{"widgets":true},"settings":{"city":" 上海 "},
            "widgets":[{"type":"weather","city":"北京"},{"type":"weather","city":"深圳","top":true},
                       {"type":"weather","city":"大连","vis":false},{"type":"weather","city":" 上海"}],
            "tbw":[{"type":"weather","city":"广州"},{"type":"weather","city":" 北京"}]});
        assert_eq!(cities(&s,true,true,true),["上海","北京","深圳","广州"]);
        s["settings"]["city"]=json!("");
        assert_eq!(cities(&s,false,true,false),["深圳"]);
        assert_eq!(cities(&s,true,false,true),["北京","上海","广州"]);
    }
    #[test]
    fn weather_retry_and_cache_limits_preserve_displayed_data() {
        let mut cache=json!({"active":{"at":1},"old":{"at":2}});
        for n in 0..10 { cache[n.to_string()]=json!({"at":2_000_000+n}); }
        assert_eq!(evict(&mut cache,&["active"],2_000_100).len(),3);
        assert!(due(&cache["active"],2_000_100));
        assert_eq!(cache["active"]["at"],1);
        assert!(!due(&cache["9"],2_400_000));
        assert!(due(&json!({"at":1,"err":"offline"}),300_001));
        assert!(due(&Value::Null,1));
    }
}
