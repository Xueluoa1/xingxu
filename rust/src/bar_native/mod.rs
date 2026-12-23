//! Native taskbar widgets. The host owns the window and drives ticks;
//! no extra timer/thread is installed for a static taskbar.
mod layout;
mod paint;
mod timeline;
use crate::config::{self,string,list,ValueExt};
use serde_json::Value;
use windows_sys::Win32::{Foundation::{HWND,RECT,SYSTEMTIME,POINT},System::SystemInformation::GetLocalTime,UI::WindowsAndMessaging::*};

type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
#[derive(Debug,PartialEq)]
pub enum Action { Settings(String),Weather(String),Focus,ToggleLyrics,Media }
#[derive(Default,PartialEq)]
struct Item{
    id:String,kind:String,icon:String,text:String,sub:String,font:String,city:String,
    tc:u32,icc:u32,nc:u32,hc:u32,bo:f32,
    x:f32,y:f32,w:f32,h:f32,left:bool,
    playing:bool,scroll:bool,fade:bool,hl:bool,progress:f32,seconds:f32,
}
impl Item{
    fn action(&self,msg:u32)->Option<Action>{
        match (msg,self.kind.as_str()){
            (WM_MBUTTONUP,"lyric")=>Some(Action::Media),
            (WM_LBUTTONUP,"lyric")=>Some(Action::ToggleLyrics),
            (WM_LBUTTONUP,"notify")=>Some(Action::Focus),
            (WM_LBUTTONUP,"weather") if !self.city.is_empty()=>Some(Action::Weather(self.city.clone())),
            (WM_LBUTTONUP|WM_RBUTTONUP,_)=>Some(Action::Settings(self.id.clone())),
            _=>None
        }
    }
}
fn rgb(v:&Value,default:u32)->u32{
    let s=string(v).trim_start_matches('#');
    if s.len()==6{u32::from_str_radix(s,16).unwrap_or(default)}else{default}
}
fn clock()->SYSTEMTIME{
    let mut t=unsafe{std::mem::zeroed()};
    unsafe{GetLocalTime(&mut t);}
    t
}
fn weather(code:Option<u64>)->(&'static str,&'static str){
    match code{
        None=>("—","暂无现象"),Some(100)=>("🌪","沙尘"),Some(101)=>("🌫","霾"),Some(68)=>("🌨","雨夹雪"),
        Some(n)=>WX.iter().rev().find(|row|row.0<=n).map(|r|(r.1,r.2)).unwrap_or(("—",""))
    }
}
const WX:&[(u64,&str,&str)]=&[(0,"☀","晴"),
(1,"🌤","晴间多云"),
(2,"⛅","多云"),
(3,"☁","阴"),
(45,"🌫","雾"),
(48,"🌫","雾凇"),
(51,"🌦","小毛毛雨"),
(53,"🌦","毛毛雨"),
(55,"🌧","大毛毛雨"),
(61,"🌧","小雨"),
(63,"🌧","中雨"),
(65,"🌧","大雨"),
(66,"🌧","冻雨"),
(67,"🌧","冻雨"),
(71,"🌨","小雪"),
(73,"🌨","中雪"),
(75,"❄","大雪"),
(77,"🌨","雪粒"),
(80,"🌦","阵雨"),
(81,"🌧","强阵雨"),
(82,"⛈","暴雨"),
(85,"🌨","阵雪"),
(86,"❄","强阵雪"),
(95,"⛈","雷阵雨"),
(96,"⛈","雷阵雨伴冰雹"),
(99,"⛈","强雷阵雨"),
];

#[derive(Default)]
struct Data{
    widgets:Value,offset:[f32;2],ly:Value,city:String,total:usize,
    light:bool,system_light:bool,theme:Option<bool>,preset:String,
    sys:Value,media:Value,lines:Vec<timeline::Line>,wx:Value,
    refresh:Option<(String,u64,bool)>,has_time:bool,has_date:bool,has_lyric:bool,has_sys:bool,
}
impl Data{
    fn event(&mut self,ch:&str,v:Value)->bool{
        match ch{
            "state"=>{
                self.widgets=Value::Array(list(&v["tbw"]).iter().filter(|w|v["on"]["tbw"]==true&&(w["type"]!="lyric"||v["on"]["tlyric"]==true)).cloned().collect());
                let has=|kind:&str|list(&self.widgets).iter().any(|w|w["type"]==kind);
                self.has_time=has("time");self.has_date=has("date");self.has_lyric=has("lyric");self.has_sys=has("sys");
                self.offset=[v["tbOff"]["l"].num(0.) as f32,v["tbOff"]["r"].num(0.) as f32];
                self.city=string(&v["settings"]["city"]).trim().to_owned();
                self.total=v["todoCount"].as_u64().map(|n|n as usize)
                    .unwrap_or_else(||list(&v["todos"]).iter().filter(|t|t["d"]!=true).count());
                self.ly=v["ly"].clone();
                self.preset=if v["on"]["tb"]==true{string(&v["tb"]["style"]).into()}else{String::new()};
                self.theme=if v["on"]["tb"]==true{crate::taskbar::theme_hint(&v["tb"])["light"].as_bool()}else{None};
            }
            "env"=>{
                self.system_light=v["sysLight"]==true;
                self.theme=v["tb"]["light"].as_bool();
                self.wx=v["weathers"].clone();self.media=v["media"].clone();
                self.lines=timeline::parse(string(&v["lyrics"]["lrc"]));
            }
            "sys"=>{self.sys=v;return self.has_sys}
            "media"=>{self.media=v;return self.has_lyric}
            "lyrics"=>{self.lines=timeline::parse(string(&v["lrc"]));return self.has_lyric}
            "weather:drop"=>{
                if let Some(map)=self.wx.as_object_mut(){
                    for city in list(&v).iter().filter_map(Value::as_str){map.remove(city);}
                }
                return false
            }
            "weather"=>{
                let q=string(&v["q"]).to_owned();
                if q.is_empty(){self.wx=Value::Null;self.refresh=None;}
                else{
                    if self.refresh.as_ref().is_some_and(|r|r.0==q){self.refresh=Some((q.clone(),config::now()+3000,true));}
                    self.wx[q.as_str()]=v;
                }
            }
            _=>return false
        }
        self.light=self.theme.unwrap_or(self.system_light);
        true
    }
    fn items(&self,t:SYSTEMTIME,now:u64)->Vec<Item>{
        let gold=0xf5c26b;
        let accent=match self.preset.as_str(){
            "neu"=>0x5d64c9,"amber"=>0xffb37e,"gold"=>gold,"aurora"=>0x38bdf8,"jade"=>0x8ce0b5,
            "sand"=>0xb8651b,"minimal"=>0x111111,"mono"=>0,_ if self.light=>0x0f8a4c,_=>gold
        };
        let mut out=Vec::new();
        for w in list(&self.widgets){
            let tc=rgb(&w["tc"],if self.light{0x16181b}else{0xffffff});
            let mut i=Item{id:string(&w["id"]).into(),kind:string(&w["type"]).into(),font:string(&w["font"]).into(),
                tc,icc:tc,nc:rgb(&w["nc"],gold),hc:rgb(&self.ly["hc"],accent),left:w["zone"]=="left",
                bo:(w["bo"].num(0.)/100.).clamp(0.,1.) as f32,w:w["width"].num(0.).clamp(0.,4096.) as f32,..Default::default()};
            let icon=match string(&w["type"]){
                "time"=>{i.text=format!("{:02}:{:02}",t.wHour,t.wMinute);""}
                "date"=>{i.text=format!("{}月{}日 星期{}",t.wMonth,t.wDay,["日","一","二","三","四","五","六"][t.wDayOfWeek as usize]);""}
                "sys"=>{
                    i.text=format!("CPU {}%",self.sys["cpu"].num(0.).round());
                    i.sub=format!("内存 {}%",self.sys["mem"].num(0.).round());""
                }
                "notify"=>{
                    i.text="待办".into(); i.sub=format!("{} 项",self.total);
                    i.icc=rgb(&w["icc"],gold);
                    w["ic"].as_str().filter(|s|!s.is_empty()).unwrap_or("")
                }
                "weather"=>{
                    i.city=w["city"].as_str().filter(|s|!s.is_empty()).unwrap_or(&self.city).trim().into();
                    let v=&self.wx[i.city.as_str()];
                    let (ic,label)=weather(v["code"].as_u64());
                    let ok=v["temp"].is_number();
                    i.text=if ok{format!("{}° {}",v["temp"].num(0.).round(),v["text"].as_str().filter(|s|!s.is_empty()).unwrap_or(label))}else{"—".into()};
                    i.sub=if let Some((_,_,done))=self.refresh.as_ref().filter(|r|r.0==i.city){
                        if !done{"正在刷新…".into()}else if !string(&v["err"]).is_empty(){string(&v["err"]).into()}
                        else{format!("湿度 {}%",v["hum"].as_f64().map_or("—".into(),|n|n.to_string()))}
                    }else if ok{v["city"].as_str().unwrap_or(&i.city).into()}else{string(&v["err"]).into()};
                    if ok{ic}else{""}
                }
                "lyric"=>{
                    if i.w==0.{i.w=240.;}
                    timeline::update(&mut i,&self.media,&self.ly,&self.lines,now);
                    ""
                }
                _=>continue
            };
            if w["form"]=="icon-text"{i.icon=icon.into();}
            out.push(i);
        }
        out
    }
}

pub struct Bar{
    hwnd:HWND,width:f32,height:f32,scale:f32,canvas:paint::Canvas,data:Data,items:Vec<Item>,
    bounds:Vec<layout::Bounds>,hot:Option<usize>,dirty:bool,light:bool,frames:usize,probe:bool,
    clock_key:u64,next_check:u64,
}
impl Bar{
    pub fn new(hwnd:HWND,r:RECT,scale:f64)->Result<Self>{
        let (w,h)=(r.right-r.left,r.bottom-r.top);
        if w<=0||h<=0||scale<=0.{return Err("任务栏尺寸无效".into())}
        layout::region(hwnd,&[])?;
        let scale=scale as f32;
        Ok(Self{hwnd,width:w as f32/scale,height:h as f32/scale,scale,
            canvas:paint::Canvas::new(hwnd,w as u32,h as u32,scale)?,data:Data::default(),
            items:vec![],bounds:vec![],hot:None,dirty:true,light:false,frames:0,
            probe:std::env::var_os("XINGXU_NATIVE_PROBE").is_some(),clock_key:0,next_check:0})
    }
    pub fn event(&mut self,ch:&str,v:Value){self.dirty|=self.data.event(ch,v);}
    pub fn click(&mut self,x:i32,y:i32,msg:u32)->Option<Action>{
        let action=self.items[layout::hit(&self.bounds,x,y)?].action(msg)?;
        if let Action::Weather(q)=&action{
            self.data.refresh=Some((q.clone(),config::now()+3000,false));
            self.dirty=true;
        }
        Some(action)
    }
    fn hover(&self,(x,y):(i32,i32))->Option<usize>{
        let screen=POINT{x,y};
        let mut p=screen;
        unsafe{
            if windows_sys::Win32::Graphics::Gdi::ScreenToClient(self.hwnd,&mut p)==0{return None}
        }
        let index=layout::hit(&self.bounds,p.x,p.y)?;
        (unsafe{WindowFromPoint(screen)}==self.hwnd).then_some(index)
    }
    pub fn tick(&mut self,visible:bool)->Result<()>{
        self.tick_at(visible,crate::native::cursor(),true)
    }
    pub(crate) fn hovered(&self) -> bool { self.hot.is_some() }
    pub(crate) fn tick_at(&mut self,visible:bool,pointer:(i32,i32),check_hover:bool)->Result<()>{
        if !visible{return Ok(())}
        let now=config::now();
        if self.data.refresh.as_ref().is_some_and(|r|now>=r.1){self.data.refresh=None;self.dirty=true;}
        let animated=self.data.has_lyric&&self.data.media["playing"]==true;
        let timed=self.data.has_time||self.data.has_date;
        let mut changed=false;
        if self.dirty||(timed&&now>=self.next_check){
            let t=clock();
            let day=u64::from(t.wYear)*400+u64::from(t.wMonth)*32+u64::from(t.wDay);
            let minute=u64::from(t.wHour)*60+u64::from(t.wMinute);
            let key=day*1440+if self.data.has_time{minute}else{0};
            self.next_check=now+(60-u64::from(t.wSecond).min(59))*1000-u64::from(t.wMilliseconds);
            if self.dirty||key!=self.clock_key{
                self.clock_key=key;
                self.dirty=false;
                let mut items=self.data.items(t,now);
                for i in &mut items{if i.w<=0.{i.w=self.canvas.measure(i)?;}}
                let b=layout::place(&mut items,self.width,self.height,self.data.offset,self.scale);
                if b!=self.bounds{layout::region(self.hwnd,&b)?;self.bounds=b;}
                changed=items!=self.items||self.light!=self.data.light;
                self.items=items;
                self.light=self.data.light;
            }
        }
        // A lyric always has a fixed width. Animated text does not move the hit regions.
        if animated && !changed {
            for item in self.items.iter_mut().filter(|i|i.kind=="lyric") {
                let old=(item.seconds,item.progress,item.hl);
                timeline::update(item,&self.data.media,&self.data.ly,&self.data.lines,now);
                changed |= old!=(item.seconds,item.progress,item.hl);
            }
        }
        let hot=if changed || check_hover || self.hot.is_some() || self.frames==0 {
            self.hover(pointer)
        } else { None };
        if changed||hot!=self.hot||self.frames==0{
            self.canvas.draw(&self.items,self.light,hot)?;
            self.hot=hot;
            self.frames+=1;
            if self.probe{unsafe{SetPropW(self.hwnd,windows_sys::w!("XingXu.BarFrames"),self.frames as _);}}
        }
        Ok(())
    }
}
#[test]
fn native_widget_regions_actions_and_idle()->Result<()>{
    use crate::native;
    use serde_json::json;
    use windows_sys::Win32::Graphics::Gdi::*;
    native::initialize();
    let r=native::rect(0,0,1000,48);
    let win=native::Window::new("bar-native","任务栏挂件测试",r)?;
    let mut bar=Bar::new(win.0,r,1.)?;
    let mut state=json!({"on":{"tbw":true,"tlyric":true},"settings":{"city":"上海"},"todos":[{"d":false},{"d":true}]});
    state["tbw"]=Value::Array(["time","date","sys","notify","weather","lyric"].into_iter().map(|kind|
        json!({"id":kind,"type":kind,"form":"icon-text","zone":"left","width":130,"font":"Microsoft YaHei UI"})
    ).collect());
    bar.event("state",state.clone());
    bar.event("env",json!({"sysLight":true}));
    bar.tick(true)?;
    assert_eq!(bar.items.len(),6);
    assert_eq!(bar.items[3].sub,"1 项");
    assert_eq!(bar.items[0].tc,0x16181b);
    let region=unsafe{CreateRectRgn(0,0,0,0)};
    assert!(!region.is_null());
    unsafe{assert_ne!(GetWindowRgn(win.0,region),0);}
    for (idx,action) in [Action::Settings("time".into()),Action::Settings("date".into()),Action::Settings("sys".into()),Action::Focus,Action::Weather("上海".into()),Action::ToggleLyrics].into_iter().enumerate(){
        let x=8+134*idx as i32;
        let id=bar.items[idx].id.clone();
        unsafe{
            assert_ne!(PtInRegion(region,x,16),0);
            assert_eq!(PtInRegion(region,x+130,16),0);
        }
        assert_eq!(bar.click(x,16,WM_LBUTTONUP),Some(action));
        assert_eq!(bar.click(x,16,WM_RBUTTONUP),Some(Action::Settings(id)));
        assert_eq!(bar.click(x,16,WM_MBUTTONUP),if idx==5{Some(Action::Media)}else{None});
        assert_eq!(bar.click(x+130,16,WM_LBUTTONUP),None);
    }
    unsafe{DeleteObject(region);}
    bar.event("weather",json!({"q":"上海","hum":56,"temp":21,"code":2}));
    bar.tick(true)?;
    assert_eq!(bar.items[4].sub,"湿度 56%");
    state["on"]["tlyric"]=json!(false);
    state["tbw"]=json!([{"id":"sys","type":"sys","width":130},{"id":"lyric","type":"lyric"}]);
    bar.event("state",state);
    bar.event("sys",json!({"cpu":33.1,"mem":14}));
    bar.tick(true)?;
    assert_eq!(bar.items.len(),1);
    let before=bar.frames;
    bar.event("sys",json!({"cpu":33.2,"mem":14}));
    bar.tick(true)?;
    assert_eq!(bar.frames,before);
    Ok(())
}
