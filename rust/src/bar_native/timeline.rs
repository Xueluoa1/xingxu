use super::{Item,Value,string,ValueExt};
use regex::Regex;
use std::sync::OnceLock;
pub(super) struct Line {start:f64,duration:f64,text:String,words:Vec<(f64,f64,usize)>}
fn pattern(slot:&'static OnceLock<Regex>,s:&str)->&'static Regex{slot.get_or_init(||Regex::new(s).unwrap())}
pub(super) fn parse(raw:&str)->Vec<Line>{
    if raw.is_empty(){return vec![]}
    static STAMP:OnceLock<Regex>=OnceLock::new();
    static WORD:OnceLock<Regex>=OnceLock::new();
    let stamp=pattern(&STAMP,r"\[(\d{1,9})([:,])(\d{1,9}(?:\.\d+)?)\]");
    let word=pattern(&WORD,r"(?:\((\d+),(\d+)(?:,\d+)?\)|<(\d+):(\d+(?:\.\d+)?)>)([^<(]*)");
    let mut out=vec![];
    for row in raw.lines().take(4096){
        let plain=stamp.replace_all(row,"");
        let mut text=String::new();
        let mut words=vec![];
        for w in word.captures_iter(&plain){
            let n=|j|w.get(j).and_then(|v|v.as_str().parse::<f64>().ok()).unwrap_or_default();
            text.push_str(&w[5]);
            let (t,d)=if w.get(1).is_some(){(n(1)/1000.,n(2)/1000.)}else{(n(3)*60.+n(4),0.)};
            words.push((t,d,w[5].chars().count()));
        }
        if text.is_empty(){text=plain.trim().to_owned();}
        if text.is_empty(){continue}
        for cap in stamp.captures_iter(row).take(32){
            let (a,b)=(cap[1].parse::<f64>().unwrap_or_default(),cap[3].parse::<f64>().unwrap_or_default());
            let (start,duration)=if &cap[2]==","{(a/1000.,b/1000.)}else{(a*60.+b,0.)};
            out.push(Line{start,duration,text:text.clone(),words:words.clone()});
        }
    }
    out.sort_by(|a,b|a.start.total_cmp(&b.start));
    out.dedup_by(|a,b|a.start==b.start);
    out
}
pub(super) fn update(i:&mut Item,m:&Value,ly:&Value,lines:&[Line],now:u64){
    let fx=&ly["effects"];
    i.hl=false;i.progress=0.;
    i.playing=m["playing"]==true;i.fade=fx["fade"]==true;i.scroll=fx["scroll"]==true;
    let elapsed=now.saturating_sub(m["at"].as_u64().unwrap_or(now)) as f64/1000.;
    let mut pos=m["pos"].num(0.)+if i.playing{elapsed}else{0.};
    let dur=m["dur"].num(0.);
    if dur>0.{pos=pos.min(dur);}
    pos+=ly["offset"].num(0.);
    let next=lines.partition_point(|r|r.start<=pos);
    if next==0{
        i.text=if m.is_null(){"星叙 · 让旋律被看见".into()}else{string(&m["title"]).to_owned()};
        if !string(&m["artist"]).is_empty(){i.text.push_str(" - ");i.text.push_str(string(&m["artist"]));}
        i.seconds=pos.max(0.) as f32;
        return
    }
    let r=&lines[next-1];
    if i.text!=r.text { i.text.clone_from(&r.text); }
    i.hl=fx["hl"]==true;
    i.seconds=(pos-r.start) as f32;
    let end=if r.duration>0.{r.start+r.duration}else{lines.get(next).map_or(r.start+5.,|v|v.start)};
    let mut progress=(pos-r.start)/(end-r.start).max(0.01);
    if !r.words.is_empty(){
        let mut chars=0;
        let mut done=0.;
        for (j,&(t,d,n)) in r.words.iter().enumerate(){
            let until=if d>0.{t+d}else{r.words.get(j+1).map_or(end,|v|v.0)};
            done+=n as f64*((pos-t)/(until-t).max(0.01)).clamp(0.,1.);
            chars+=n;
        }
        progress=done/(chars.max(1) as f64);
    }
    i.progress=progress.clamp(0.,1.) as f32;
}
#[test]
fn timed_words_and_lrc(){
    let rows=parse("[00:01.00]第一句\n[3000,2000](3000,500,0)早(3500,1500,0)安");
    let mut i=Item::default();
    update(&mut i,&serde_json::json!({"pos":3.5}),&Value::Null,&rows,0);
    assert_eq!(i.text,"早安");
    assert_eq!(i.progress,0.5);
}
