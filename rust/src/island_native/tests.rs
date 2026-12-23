use super::{clock::Wake, Action, Island, Result};
use crate::native::{self, Window};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[test]
fn quota_windows_share_a_capsule_and_restore_the_system_card()->Result<()>{
    native::initialize();
    let settings=json!({"form":"capsule","edge":"top","gap":8,"scale":100,
        "compact":"system","contents":["system"]});
    let r=native::rect(0,0,488,276);
    let input=Window::new("island","星叙 · 额度测试",r)?;
    let mut i=Island::new(input.0,r,1.,165,&settings)?;
    i.event("island:live",json!({"quotas":[{"agents":[
        {"name":"Codex","icon":"codex","five":80,"week":0},
        {"name":"Claude Code","icon":"claude","week":100},
        {"name":"Antigravity · Test","icon":"antigravity","five":22.5}
    ]}]}));
    i.cycle();
    assert_eq!(i.lines.len(),12);
    assert_eq!(&i.lines[..4],["Codex","codex","80","0"]);
    assert!(!i.second(true));
    assert_eq!(&i.lines[4..8],["Claude Code","claude","","100"]);
    assert_eq!(&i.lines[8..],["Antigravity · Test","antigravity","22.5",""]);
    i.visible=true;
    i.hover(true,244,18);
    assert!(i.pending_hover());
    i.changed=Instant::now()-Duration::from_secs(1);
    i.hover(true,244,18);
    assert!(i.opened&&i.tab==7&&i.lines.len()==12);
    let mut more=i.live.clone();
    let rows=more["quotas"][0]["agents"].as_array_mut().unwrap();
    rows.extend([rows[2].clone(),rows[2].clone()]);
    i.event("island:live",more);
    i.wheel(-120);
    assert_eq!(i.scroll.get(),1.);
    i.wheel(-120);
    assert_eq!(i.scroll.get(),2.);
    i.click(276,68);
    assert_eq!(i.tab,3);
    i.click(402,68);
    assert_eq!(i.tab,7);
    assert_eq!(i.lines.len(),20);
    i.hover(false,0,0);
    i.changed=Instant::now()-Duration::from_secs(1);
    i.hover(false,0,0);
    assert!(!i.opened);
    i.cycle();assert_eq!(i.compact,1);
    i.cycle();
    i.hover(true,244,18);
    i.changed=Instant::now()-Duration::from_secs(1);
    i.hover(true,244,18);
    assert!(i.opened&&i.has_quota());
    i.event("island:live",json!({"quotas":[]}));
    assert!(!i.opened&&!i.has_quota());
    assert_eq!(i.compact,1);
    assert!(i.second(true));
    Ok(())
}

#[test]
fn video_title_never_opens_an_empty_notice_bubble()->Result<()>{
    native::initialize();
    let settings=json!({"form":"capsule","edge":"top","gap":8,"scale":100,
        "compact":"system","contents":["system","music"],"autoMusic":true});
    let r=native::rect(0,0,488,276);
    let input=Window::new("island","星叙 · 媒体提醒测试",r)?;
    let mut i=Island::new(input.0,r,1.,165,&settings)?;
    let video=json!({"kind":"track","id":1,"playing":true,"title":"视频测试","artist":"  "});
    i.event("media",video.clone());
    assert_eq!(i.lines,["视频测试"]);
    for artist in [Value::Null,json!(""),json!("  "),json!("视频测试"),json!("作者")]{
        let mut card=video.clone();
        card["artist"]=artist.clone();
        i.event("island:live",json!({"notice":card}));
        assert_eq!(i.lines[0],if artist=="作者"{"视频测试   ·   作者"}else{"视频测试"});
        assert!(i.lines[1].is_empty());
        for ms in [0,35,170,600,3200]{
            let n=i.notify.sample(i.start.elapsed()+Duration::from_millis(ms));
            let scene=i.scene(0.,n.x as f32);
            assert_eq!(scene.params[0],1.);
            assert!(scene.distance(244.,26.)<0. && scene.distance(244.,81.)>0.);
        }
        i.paint()?;
    }
    i.event("island:live",json!({"notice":{"kind":"notify","source":" ","detail":"有正文"}}));
    assert_eq!(i.lines[1],"有正文");
    assert_eq!(i.notify.sample(i.start.elapsed()+Duration::from_secs(1)).x,1.);
    i.event("island:live",json!({"notice":video}));
    assert_eq!(i.notify.sample(i.start.elapsed()+Duration::from_secs(1)).x,0.);
    assert!(matches!(i.click(244,26),Some(Action::Notice("notice-open",_,false))));
    i.event("island:live",json!({"notice":null}));
    assert!(i.opened && i.tab==0);
    Ok(())
}

#[test]
fn rotation_renders_three_device_icons_without_repainting_unchanged_readings()->Result<()>{
    use super::cards::{DeviceIcon,LevelTone};
    native::initialize();
    let settings=json!({"form":"capsule","contents":["system","battery"],"autoCycle":true,
        "cycleSeconds":5,"scale":110,"trigger":"hover","sticker":"cat","stickerGlobal":true});
    let r=native::rect(0,0,560,300);
    let w=Window::new("island","星叙 · 外设轮播测试",r)?;
    let mut i=Island::new(w.0,r,1.,165,&settings)?;
    i.visible=true;
    let mut live=json!({"peripherals":{"devices":[
        {"type":"mouse","name":"无线鼠标","pct":70},
        {"type":"headset","name":"耳机","pct":70},
        {"type":"gamepad","name":"手柄","pct":50}
    ]}});
    i.event("island:live",live.clone());
    assert_eq!(i.compact,1);
    i.rotated=Instant::now()-Duration::from_secs(6);
    i.second(false);
    assert_eq!(i.compact,4);
    assert_eq!(i.batteries.map(|d|d.unwrap().icon),[DeviceIcon::Mouse,DeviceIcon::Headset,DeviceIcon::Gamepad]);
    assert_eq!(i.batteries.map(|d|d.unwrap().pct),[70,70,50]);
    i.paint()?;
    live["peripherals"]["devices"][0]["at"]=json!(123);
    i.event("island:live",live.clone());
    i.second(false);
    assert!(!i.dirty);
    live["peripherals"]["devices"][0]["stale"]=json!(true);
    i.event("island:live",live.clone());
    assert!(i.dirty && i.batteries[0].unwrap().tone==LevelTone::Cached);
    i.paint()?;
    live["peripherals"]["devices"][0]["pct"]=json!(68);
    live["peripherals"]["devices"][0]["stale"]=json!(false);
    i.event("island:live",live);
    assert!(i.dirty && i.batteries[0].unwrap().pct==68);
    i.hover(true,280,24);
    i.changed=Instant::now()-Duration::from_secs(1);
    i.hover(true,280,24);
    assert!(i.opened && i.tab==5);
    assert_eq!(&i.lines[2..],["无线鼠标","68%","耳机","70%","手柄","50%"]);
    i.open(false);
    assert_eq!(i.compact,4);
    i.cycle();
    assert_eq!(i.compact,1);
    Ok(())
}

#[test]
fn paired_mouse_and_headset_survive_cached_scan_and_recover_in_place()->Result<()>{
    native::initialize();
    let s=json!({"form":"capsule","compact":"system","contents":["system","battery"],"scale":100,"trigger":"click"});
    let input=Window::new("island","星叙 · 外设读数测试",native::rect(0,0,520,260))?;
    let mut island=Island::new(input.0,native::rect(0,0,520,260),1.,165,&s)?;
    let mouse="ROG Harpe Ace Aim Lab Edition (龙鳞)";
    let headset="EDIFIER Atom ANC";
    let mut live=json!({"peripherals":{"devices":[
        {"name":mouse,"type":"mouse","pct":50,"stale":true,"presence":""},
        {"name":headset,"type":"headset","pct":100,"stale":false}
    ]}});
    island.event("island:live",live.clone());
    island.click(260,24);
    assert_eq!(island.lines[1],format!("100%   {headset}"));
    let (cx,top)=island.origin();
    island.click(cx as i32,(top+170.) as i32);
    assert_eq!(island.tab,5);
    assert_eq!(&island.lines[2..],[mouse,"上次 50%",headset,"100%"]);
    island.paint()?;
    live["peripherals"]["devices"][0]["stale"]=json!(false);
    island.event("island:live",live.clone());
    assert_eq!(&island.lines[2..],[mouse,"50%",headset,"100%"]);
    island.paint()?;
    live["peripherals"]["devices"][0]["pct"]=json!(49);
    island.event("island:live",live);
    assert_eq!(island.lines[3],"49%");
    island.click(cx as i32,(top+170.) as i32);
    assert!(island.lines[1].starts_with("49%"));
    Ok(())
}

#[test]
fn weather_and_device_rebind()->Result<()>{
    native::initialize();
    let s=json!({"form":"capsule","compact":"weather","contents":["weather"],"scale":100,"trigger":"click","weatherView":"week"});
    let r=crate::native::rect(0,0,520,260);
    let input=Window::new("island","星叙 · 设备重建测试",r)?;
    let mut island=Island::new(input.0,r,1.,165,&s)?;
    island.event("state",json!({"settings":{"city":"测试"},"island":s}));
    island.event("env",json!({"weathers":{}}));
    island.event("weather",json!({"q":"测试","temp":15,"isDay":true,
        "days":vec![json!({"min":10,"max":20});7],"hourly":vec![json!({"temp":12,"source":"openmeteo"});6]}));
    island.click(260,24);
    assert!(island.opened);
    assert_eq!(island.lines.len(),12);
    island.paint()?;
    island.gpu.take();
    island.paint_or_recover()?;
    assert!(island.gpu.is_some()&&island.opened);
    // Unoccupied space must not start playback, seek or reset a timer.
    island.click(108,68);
    assert_eq!(island.tab,0);
    island.event("media",json!({"title":"Test","artist":"A","dur":90,"playing":false}));
    let (cx,top)=island.origin();
    let Some(Action::Seek(sec,key))=island.click((cx+30.) as i32,(top+110.) as i32) else { panic!("seek not hit") };
    assert_eq!(crate::services::seek_target(&island.media,sec,&key),Some(45.));
    island.event("media",json!({"pos":2.5,"playing":false}));
    island.event("lyrics",json!({"lrc":"[00:00]a\n[00:01]b\n[00:02]c\n[00:03]d\n[00:04]e"}));
    assert!(island.click(300,100).is_none());
    assert_eq!(&island.lines[2..],["a","b","c","d","e"]);
    island.paint()?;
    island.music_wheel(120);
    assert!(!island.music.lyrics);
    island.music_wheel(-120);
    assert!(island.music.lyrics);
    island.click(300,100);
    assert!(!island.music.lyrics);
    assert!(matches!(island.click(291,143),Some(Action::Media("play"))));
    island.click(412,68);
    assert_eq!(island.tab,4);
    assert!(island.click(120,116).is_none());
    assert!(matches!(island.click(334,118),Some(Action::Timer("timer",25))));
    island.click(260,182);
    assert_eq!(island.tab,5);
    island.click(260,182);
    assert_eq!(island.tab,1);
    island.click(336,68);
    assert_eq!(island.tab,3);
    for (x,y,next,len) in [(304,94,"hourly",11),(260,145,"details",5),(260,145,"hourly",11),(205,94,"week",12)]{
        assert!(matches!(island.click(x,y),Some(Action::Weather(view)) if view==next));
        island.settings["weatherView"]=json!(next);
        island.refresh();
        island.paint_or_recover()?;
        assert_eq!(island.lines.len(),len);
        assert_eq!(matches!(island.click(124,101),Some(Action::WeatherSource)),next=="hourly");
    }
    Ok(())
}
#[test]
fn both_edges_stay_native_during_extension_and_music_events()->Result<()> {
    native::initialize();
    for edge in ["left","right"]{
        let s=json!({"edge":edge,"form":"capsule","scale":100,"gap":8,"compact":"music","contents":["music"]});
        let r=crate::native::rect(0,0,480,340);
        let w=Window::new("island","星叙 · 侧边测试",r)?;
        let mut i=Island::new(w.0,r,1.,165,&s)?;
        i.visible=true;
        i.click(if edge=="left"{42}else{438},170);
        assert!(i.opened&&i.tab==0);
        i.wheel(-120);
        assert!(i.music.lyrics);
        i.paint()?;
        i.event("island:live",json!({"translation":{"text":"长文本".repeat(500)}}));
        i.event("native:translation",Value::Null);
        i.wheel(-120);
        i.paint()?;
        assert!(i.gpu.is_some()&&i.scroll.get()>0.);
    }
    Ok(())
}
#[test]
fn native_readers_scroll_and_copy()->Result<()>{
    native::initialize();
    let s=json!({"scale":100,"form":"capsule","gap":8});
    let r=crate::native::rect(0,0,520,260);
    let w=Window::new("island","星叙 · 原生阅读测试",r)?;
    let mut i=Island::new(w.0,r,1.,165,&s)?;
    i.visible=true;
    for kind in ["translate","notify","bilibili"]{
        let long="中文测量 ABC 🌙\n".repeat(100);
        if kind=="translate"{
            i.event("island:live",json!({"translation":{"text":long}}));
            i.event("native:translation",Value::Null);
        }else{
            i.event("island:live",json!({"notice":{"id":kind,"kind":kind,"detail":long}}));
            i.wheel(-120);
        }
        assert!(i.opened&&i.tab==6);
        i.wheel(-120);
        i.paint()?;
        assert!(i.scroll.get()>0.);
        i.wheel(120);
        assert_eq!(i.scroll.get(),0.);
        if kind=="translate"{assert!(matches!(i.click(360,30),Some(Action::Notice("copy-translation",_,_))))}
        i.click(430,30);
        assert!(!i.opened);
    }
    Ok(())
}
#[test]
#[ignore="interactive test on the primary display; run in release mode"]
fn display_cadence()->Result<()>{
    native::initialize();
    let display=native::displays().into_iter().find(|d|d.id=="primary").ok_or("no display")?;
    let s=json!({"scale":100,"gap":8,"form":"capsule","compact":"system","liquidFusion":100,"sticker":"ghost","stickerGlobal":true});
    let r=display.island(&s,0);
    let input=Window::new("island","星叙 · 帧率测试",r)?;
    let mut island=Island::new(input.0,r,display.scale,display.hz,&s)?;
    island.show(true);
    input.show(false);
    let mut msg=unsafe{std::mem::zeroed()};
    let mut data=vec![];
    for cap in [None,Some(30),Some(60),Some(120),Some(165)]{
        island.clock.configure(display.hz,cap);
        let mut elapsed=Vec::with_capacity(1024);
        let mut stages=[const{Vec::new()};4];
        let mut total=Duration::ZERO;
        let mut intervals=0u64;
        let mut busy=0u64;
        let mut costs=Vec::with_capacity(1100);
        let mut first=vec![];
        let mut dispatch=Duration::ZERO;
        let mut frame_times:Vec<Duration>=vec![];
        let mut settle=Duration::ZERO;
        for index in 0..if cap.is_none()||cap==Some(165){12}else{4}{
            let start=Instant::now();
            island.open(index%2==0);
            let mut prev=None;
            while island.active(){
                if start.elapsed()>Duration::from_secs(2){return Err("animation stalled".into())}
                match island.clock.wait(true,&mut island.source)?{
                    Wake::Messages=>unsafe{
                        let began=Instant::now();
                        while PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_REMOVE)!=0{
                            TranslateMessage(&msg);DispatchMessageW(&msg);
                        }
                        dispatch=dispatch.max(began.elapsed());
                    }
                    Wake::Skip=>{}
                    Wake::Frame=>{
                        let t=Instant::now();
                        let prev_count=island.presented;
                        island.paint()?;
                        if island.presented==prev_count{busy+=1;continue;}
                        for (values,cost) in stages.iter_mut().zip(island.stages){values.push(cost);}
                        let at=Instant::now();
                        elapsed.push((at-t).as_micros());
                        costs.push(((at-t).as_micros(),island.stages,island.detail));
                        if prev.is_none(){first.push((at-start).as_micros());}
                        if let Some(last)=prev{total+=at-last;frame_times.push(at-last);intervals+=1;}
                        prev=Some(at);
                    }
                }
            }
            settle=settle.max(start.elapsed());
        }
        elapsed.sort_unstable();
        let p99=elapsed[(elapsed.len()*99).div_ceil(100)-1];
        let parts=stages.map(|mut list|{list.sort_unstable();list[(list.len()*99).div_ceil(100)-1]});
        let slow=costs.iter().filter(|(us,..)|*us>=2000).count();
        let tail=costs.iter().find(|(us,..)|*us==p99).unwrap();
        let outliers:Vec<_>=costs.iter().filter(|(us,..)|*us>=2000).take(32).collect();
        frame_times.sort_unstable();
        let row=json!({"medianFps":1./frame_times[intervals as usize/2].as_secs_f64(),"p99parts":parts,"cap":cap,"displayHz":display.hz,"frames":elapsed.len(),
            "presentBusy":busy,"over2ms":slow,"p99FrameParts":tail.1,
            "p99Content":tail.2,"firstFrameUs":first,"maxDispatchUs":dispatch.as_micros(),"slowFrames":outliers,
            "intervalP99us":frame_times[(frame_times.len()*99).div_ceil(100)-1].as_micros(),
            "fps":intervals as f64/total.as_secs_f64(),"p99us":p99,"maxMs":settle.as_millis()});
        println!("{row}");
        data.push(row);
    }
    let before=island.presented;
    let now=Instant::now();
    let duration=std::env::var("XINGXU_NATIVE_SECONDS").ok().and_then(|s|s.parse::<u64>().ok()).unwrap_or(60);
    while now.elapsed()<Duration::from_secs(duration){
        let left=Duration::from_secs(duration).saturating_sub(now.elapsed());
        unsafe{
            MsgWaitForMultipleObjectsEx(0,std::ptr::null(),left.as_millis().max(1) as u32,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_REMOVE)!=0{
                TranslateMessage(&msg);DispatchMessageW(&msg);
            }
        }
        if island.active(){island.step()?;}
    }
    let idle=island.presented-before;
    println!("idleSeconds={} idleFrames={idle}",now.elapsed().as_secs_f64());
    assert_eq!(idle,0);
    assert!(data.iter().all(|r|r["maxMs"].as_u64().is_some_and(|n|n<1000)));
    for i in [0,4]{
        assert!(data[i]["p99us"].as_u64().is_some_and(|n|n<2000));
        if display.hz==165 {assert!(data[i]["medianFps"].as_f64().is_some_and(|n|n>=160.));}
    }
    Ok(())
}
