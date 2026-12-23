use crate::config::{list,string};
use serde_json::Value;

// A paired receiver can report its last level while the mouse sleeps. Keep
// the stale flag intact: the alert state machine must only see live readings.
pub(super) const LAST_LEVEL: &str = "上次 ";

fn battery_devices(devices: &Value) -> impl Iterator<Item = &Value> + Clone {
    list(devices).iter().filter(|d| {
        matches!(d["pct"].as_u64(), Some(0..=100)) && d["presence"] != "disconnected"
    })
}

fn battery_prefix(d: &Value) -> &'static str {
    if d["stale"] == true { LAST_LEVEL } else { "" }
}

pub(super) fn battery_summary(devices: &Value) -> String {
    let best = battery_devices(devices).min_by_key(|d| (d["stale"] == true, d["pct"].as_u64()));
    // Put the percentage before long names so the capsule cannot clip it.
    best.map_or_else(|| "暂无外设电量".into(), |d| {
        format!("{}{}%   {}", battery_prefix(d), d["pct"], string(&d["name"]))
    })
}

fn visible_batteries(devices: &Value) -> impl Iterator<Item = &Value> {
    let rows = battery_devices(devices);
    // Preserve the monitor's order, reserving space for live readings on overflow.
    let mut cached_slots = 3 - rows.clone().filter(|d| d["stale"] != true).take(3).count();
    rows.filter(move |d| {
        if d["stale"] != true { return true; }
        if cached_slots == 0 { return false; }
        cached_slots -= 1;
        true
    }).take(3)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DeviceIcon { Mouse, Headset, Gamepad, Keyboard, Battery }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LevelTone { Normal, Low, Charging, Cached }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct DeviceLevel {
    pub icon: DeviceIcon,
    pub pct: u8,
    pub tone: LevelTone,
}

// Only changes visible in the compact capsule should invalidate the D2D layer.
// In particular, the monitor updates its timestamps even at the same charge.
pub(super) type BatteryStrip = [Option<DeviceLevel>; 3];

pub(super) fn battery_strip(peripherals: &Value) -> BatteryStrip {
    let threshold = peripherals["threshold"].as_f64().unwrap_or(20.);
    let mut devices = visible_batteries(&peripherals["devices"]);
    std::array::from_fn(|_| {
        let d = devices.next()?;
        let pct = d["pct"].as_u64()? as u8;
        let icon = match string(&d["type"]) {
            "mouse" => DeviceIcon::Mouse,
            "headset" => DeviceIcon::Headset,
            "gamepad" => DeviceIcon::Gamepad,
            "keyboard" => DeviceIcon::Keyboard,
            _ => DeviceIcon::Battery,
        };
        let tone = if d["stale"] == true { LevelTone::Cached }
            else if d["charging"] == true { LevelTone::Charging }
            else if f64::from(pct) <= threshold { LevelTone::Low }
            else { LevelTone::Normal };
        Some(DeviceLevel { icon, pct, tone })
    })
}

pub(super) fn battery_cards(devices: &Value, lines: &mut Vec<String>) {
    for d in visible_batteries(devices) {
        lines.push(string(&d["name"]).into());
        lines.push(format!("{}{}%", battery_prefix(d), d["pct"]));
    }
}

fn val(v:&Value,unit:&str)->String{
    v.as_f64().map(|x|format!("{x:.0}{unit}")).unwrap_or_else(||"—".into())
}
fn icon(code:&Value)->&'static str{
    match code.as_u64(){
        Some(0)=>"☀",Some(1..=3)=>"☁",Some(45|48)=>"≋",
        Some(71..=77|85|86)=>"❄",Some(95..=99)=>"ϟ",Some(51..=82)=>"☂",_=>"·"
    }
}
pub fn temperature_fraction(w:&Value)->Option<f32>{
    let today=&w["days"][0];
    let (min,max)=(today["min"].as_f64()?,today["max"].as_f64()?);
    let temp=w["temp"].as_f64()?;
    if min>max{return None}
    Some(if min==max{0.5}else{((temp-min)/(max-min)).clamp(0.,1.) as f32})
}
#[test]
fn temperature_marker_handles_incomplete_and_flat_ranges(){
    use serde_json::json;
    assert_eq!(temperature_fraction(&Value::Null),None);
    for (min,max,expected) in [(2,2,0.5),(0,8,0.25),(4,8,0.),(-4,0,1.)]{
        assert_eq!(temperature_fraction(&json!({"days":[{"min":min,"max":max}],"temp":2})),Some(expected));
    }
}
pub fn meteo_credit(w:&Value,view:&str)->bool{
    w["source"]=="openmeteo" || (view=="hourly" && list(&w["hourly"]).iter().take(6).any(|h|h["source"]=="openmeteo"))
}
pub fn weather(w:&Value,view:&str,lines:&mut Vec<String>){
    let today=&w["days"][0];
    if w["temp"].is_number(){
        lines[0]=format!("{}  {}  {}  ·  体感 {}",string(&w["city"]),val(&w["temp"],"°"),string(&w["text"]),val(&w["feelsLike"],"°"));
    }
    lines.push(format!("{}   /   {}",val(&today["min"],"°"),val(&today["max"],"°")));
    if view=="details" {
        let direction=w["windDir"].as_str().map(str::to_owned).unwrap_or_else(||val(&w["windDir"],"°"));
        lines.push(format!("风向 {direction}   {}     湿度 {}     气压 {}",val(&w["wind"]," km/h"),val(&w["hum"],"%"),val(&w["pressure"]," hPa")));
        lines.push(format!("日出 {}      日落 {}      紫外线 {}",string(&w["sunrise"]),string(&w["sunset"]),val(&w["uv"],"")));
        return
    }
    let hourly=view=="hourly";
    let items=if hourly{list(&w["hourly"])}else{list(&w["days"])};
    if items.is_empty(){lines.push("当前来源暂无该预报".into());lines.push(String::new());return}
    lines.push(String::new());
    lines.push(String::new());
    for item in items.iter().take(if hourly{6}else{7}){
        let when=if hourly{string(&item["time"]).get(11..16).unwrap_or("—").to_string()}else{
            format!("{} {}",string(&item["date"]).get(5..).unwrap_or("—").replace('-',"/"),string(&item["weekday"]).trim_start_matches("周"))
        };
        let temp=if hourly{val(&item["temp"],"°")}else{format!("{}/{}",val(&item["min"],""),val(&item["max"],"°"))};
        let rain=if item["precipProb"].is_number(){val(&item["precipProb"],"%")}else{val(&item["precipMm"],"mm")};
        lines.push(format!("{when}\n{}\n{temp}\n{rain}",icon(&item["code"])));
    }
}
pub fn lyrics(raw:&str)->Vec<(f64,String)>{
    let mut out=Vec::new();
    for line in raw.lines().take(4096){
        let Some((ts,text))=line.strip_prefix('[').and_then(|v|v.split_once(']'))else{continue};
        let Some((minutes,secs))=ts.split_once(':')else{continue};
        if let (Ok(m),Ok(s))=(minutes.parse::<u32>(),secs.parse::<f64>()){
            if (0.0..60.).contains(&s){out.push((m as f64*60.+s,text.chars().take(80).collect()));}
        }
    }
    out.sort_by(|a,b|a.0.total_cmp(&b.0));
    out
}
#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    #[test]
    fn compact_levels_filter_and_preserve_the_detail_order() {
        use DeviceIcon::*;
        use LevelTone::*;
        let mut data=json!({"threshold":15,"devices":[
            {"type":"other","pct":null},{"type":"other","pct":-1},{"pct":101},
            {"type":"headset","pct":70,"presence":"disconnected"},
            {"type":"mouse","pct":0,"stale":true,"charging":true},
            {"type":"headset","pct":100},{"type":"gamepad","pct":15}
        ]});
        assert_eq!(battery_strip(&data),[
            Some(DeviceLevel{icon:Mouse,pct:0,tone:Cached}),
            Some(DeviceLevel{icon:Headset,pct:100,tone:Normal}),
            Some(DeviceLevel{icon:Gamepad,pct:15,tone:Low}),
        ]);
        let more=data["devices"].as_array_mut().unwrap();
        more.push(json!({"type":"keyboard","pct":4,"charging":true}));
        more.push(json!({"type":"mouse","pct":80}));
        assert_eq!(battery_strip(&data),[
            Some(DeviceLevel{icon:Headset,pct:100,tone:Normal}),
            Some(DeviceLevel{icon:Gamepad,pct:15,tone:Low}),
            Some(DeviceLevel{icon:Keyboard,pct:4,tone:Charging}),
        ]);
        let data=json!({"devices":[{"pct":0,"type":"other"}]});
        assert_eq!(battery_strip(&data),[Some(DeviceLevel{icon:Battery,pct:0,tone:Low}),None,None]);
        assert_eq!(battery_strip(&Value::Null),[None;3]);
    }

    #[test]
    fn cached_battery_preserves_live_slots_and_skips_unknown_or_disconnected() {
        let mut devices = json!([
            {"name":"离线","pct":12,"stale":true,"presence":"disconnected"},
            {"name":"未知","pct":null},
            {"name":"鼠标","pct":0,"stale":true,"presence":"sleeping"},
            {"name":"耳机","pct":100},
            {"name":"键盘","pct":70},
            {"name":"手柄","pct":60}
        ]);
        let mut lines = vec![];
        battery_cards(&devices, &mut lines);
        assert_eq!(lines, ["耳机", "100%", "键盘", "70%", "手柄", "60%"]);
        assert_eq!(battery_summary(&devices), "60%   手柄");
        devices.as_array_mut().unwrap().truncate(3);
        lines.clear();
        battery_cards(&devices, &mut lines);
        assert_eq!(lines, ["鼠标", "上次 0%"]);
        assert_eq!(battery_summary(&devices), "上次 0%   鼠标");
        devices.as_array_mut().unwrap().pop();
        assert_eq!(battery_summary(&devices), "暂无外设电量");
    }

    #[test]
    fn weather_views_use_one_snapshot(){
        let d=json!({"date":"2026-12-19","weekday":"周六","min":1,"max":9,"code":0,"precipProb":30});
        let w=json!({"temp":5,"days":vec![d;7],"hourly":vec![json!({"time":"2026-12-19T11:00","temp":2});12],"uv":2});
        for (key,count) in [("week",7),("hourly",6),("details",0)]{
            let mut lines=vec![String::new(),String::new()];
            weather(&w,key,&mut lines);
            assert_eq!(lines.len(),5+count);
        }
    }
}
