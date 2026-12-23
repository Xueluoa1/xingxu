//! Coordinates are logical pixels, relative to the top centre of the island.
//! A single set of bounds drives drawing, hover and click dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Hit {
    #[default] None, Body, Cycle, Close, Tab(usize), Clips, More,
    Weather(usize), WeatherSource, Forecast, Control(i8), Seek, Devices,
}
#[derive(Clone,Copy)]
pub struct Box2(pub f32,pub f32,pub f32,pub f32);
impl Box2 {
    pub fn has(self,x:f32,y:f32)->bool{
        x>=self.0 && x<self.0+self.2 && y>=self.1 && y<self.1+self.3
    }
}
pub const TABS:[&str;6]=["音乐","系统","帧率","天气","专注","AI 额度"];
pub const TAB_PAGES:[usize;6]=[0,1,2,3,4,7];
pub const CLIPS:Box2=Box2(-190.,157.,86.,32.);
pub const MORE:Box2=Box2(104.,157.,86.,32.);
pub const DEVICE:Box2=Box2(-99.,157.,198.,32.);
pub const SEEK:Box2=Box2(-117.,105.,294.,13.);
pub const TABLE:Box2=Box2(-196.,111.,392.,81.);
pub const WEATHER_SOURCE:Box2=Box2(-186.,90.,114.,15.);
pub const CYCLE:Box2=Box2(94.,4.,30.,28.);
pub fn tab(i:usize,quota:bool)->Box2{let w=380./if quota{6.}else{5.};Box2(-190.+i as f32*w,45.,w,30.)}
pub fn weather(i:usize)->Box2{Box2(-66.+i as f32*84.,81.,84.,27.)}
pub fn control(i:i8,music:bool)->Box2{
    if music { Box2(1.+(i as f32)*78.,118.,60.,34.) }
    else { Box2(37.+(i as f32)*77.,92.,74.,45.) }
}
pub fn hit(open:bool,page:usize,x:f32,y:f32,quota:bool)->Hit{
    if !open{return if CYCLE.has(x,y){Hit::Cycle}else{Hit::Body}}
    if y<42.{return Hit::Close}
    for (i,p) in TAB_PAGES.into_iter().enumerate(){if (p!=7||quota)&&tab(i,quota).has(x,y){return Hit::Tab(p)}}
    if page==7{return Hit::Body}
    if page==3{
        for i in 0..3{if weather(i).has(x,y){return Hit::Weather(i)}}
        if TABLE.has(x,y){return Hit::Forecast}
    }else{
        if CLIPS.has(x,y){return Hit::Clips}
        if MORE.has(x,y){return Hit::More}
        if DEVICE.has(x,y){return Hit::Devices}
        if page==0&&SEEK.has(x,y){return Hit::Seek}
        if page==0||page==4{
            for i in -1..=1{if control(i,page==0).has(x,y){return Hit::Control(i)}}
        }
    }
    Hit::None
}
#[test]
fn buttons_match_their_geometry(){
    assert_eq!(hit(true,1,159.,60.,false),Hit::Tab(4));
    let hit=|open,page,x,y|hit(open,page,x,y,true);
    for i in 0..TABS.len(){
        let b=tab(i,true);
        assert_eq!(hit(true,1,b.0+b.2/2.,60.),Hit::Tab(TAB_PAGES[i]));
    }
    assert_eq!(hit(true,0,20.,100.),Hit::None);
    assert_eq!(hit(true,0,20.,110.),Hit::Seek);
    assert_eq!(hit(true,3,20.,140.),Hit::Forecast);
    for i in -1..=1{
        let b=control(i,false);
        assert_eq!(hit(true,4,b.0+b.2/2.,110.),Hit::Control(i));
    }
    assert_eq!(hit(true,4,-122.,110.),Hit::None);
    assert_eq!(hit(false,0,110.,18.),Hit::Cycle);
    assert_eq!(hit(true,0,180.,174.),Hit::More);
}
