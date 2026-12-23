//! DirectWrite layouts are retained between changes. All dimensions are DIPs.
use super::*;
use crate::island_native::ui::{self,Box2,Hit};
use crate::island_native::cards::{BatteryStrip,DeviceIcon,LevelTone};
use windows_numerics::Vector2;

#[derive(Default)]
pub struct View<'a>{
    pub batteries:BatteryStrip,
    pub side_x:Option<f32>,
    pub scroll:Option<&'a std::cell::Cell<f32>>,
    pub music_accent:u32,pub bars:u64,pub lyrics:bool,
    pub dots:u8,pub page:Option<usize>,pub hot:Hit,pub notice:bool,pub weather:&'a str,pub mode:u32,
    pub meteo_credit:bool,pub show_quota:bool,
}
const WHITE:u32=0xf7f8fc;
const DIM:u32=0xadb3c4;
const MINT:u32=0x68e2bd;
const BLUE:u32=0x81bcff;
const GOLD:u32=0xffc36e;
const ACCENTS:[u32;6]=[0xff92b7,MINT,0xc2acff,BLUE,GOLD,MINT];
struct Paint<'a>{r:&'a mut Renderer,x:f32,y:f32,next:usize}
impl Paint<'_>{
    fn color(&self,c:u32,a:f32){
        unsafe{self.r.brush.SetColor(&D2D1_COLOR_F{r:(c>>16) as f32/255.,g:((c>>8)&255)as f32/255.,b:(c&255)as f32/255.,a})}
    }
    fn pill(&self,b:Box2,rad:f32,c:u32,a:f32){
        let Box2(x,y,w,h)=b;
        let (left,top)=(self.x+x,self.y+y);
        self.color(c,a);
        unsafe{self.r.surface.FillRoundedRectangle(&D2D1_ROUNDED_RECT{
            rect:D2D_RECT_F{left,top,right:left+w,bottom:top+h},radiusX:rad,radiusY:rad},&self.r.brush)}
    }
    fn stroke(&self,x:f32,y:f32,u:f32,v:f32,c:u32){
        self.color(c,1.);
        unsafe{self.r.surface.DrawLine(Vector2{X:self.x+x,Y:self.y+y},Vector2{X:self.x+u,Y:self.y+v},&self.r.brush,1.65,None)}
    }
    fn label(&mut self,text:&str,b:Box2,size:u16,color:u32,bold:bool)->Result<()>{
        if text.is_empty(){return Ok(())}
        let Box2(x,y,w,h)=b;
        let key=[w as u16,h as u16,size,bold as u16];
        let i=self.next;
        self.next+=1;
        unsafe{
            if !self.r.labels.get(i).is_some_and(|(old,k,_)|old==text&&*k==key){
                let mut buf=[0u16;384];
                let mut n=0;
                for c in text.chars().take(192){n+=c.encode_utf16(&mut buf[n..]).len();}
                let layout=self.r.factory.CreateTextLayout(&buf[..n],&self.r.format,w,h)?;
                let range=DWRITE_TEXT_RANGE{startPosition:0,length:n as u32};
                layout.SetFontSize(size as f32,range)?;
                if bold{layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD,range)?;}
                if n>8{
                    let trim=DWRITE_TRIMMING{granularity:DWRITE_TRIMMING_GRANULARITY_CHARACTER,..Default::default()};
                    let dots=self.r.factory.CreateEllipsisTrimmingSign(&self.r.format)?;
                    layout.SetTrimming(&trim,&dots)?;
                }
                let entry=(text.to_owned(),key,layout);
                if i==self.r.labels.len(){self.r.labels.push(entry)}else{self.r.labels[i]=entry}
            }
            self.color(color,1.);
            self.r.surface.DrawTextLayout(Vector2{X:self.x+x,Y:self.y+y},&self.r.labels[i].2,&self.r.brush,D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
        Ok(())
    }
    fn arrow(&self,x:f32,y:f32,down:bool,c:u32){
        let s=if down{1.}else{-1.};
        self.stroke(x,y-5.*s,x,y+5.*s,c);
        for dx in [-4.,4.]{self.stroke(x+dx,y+s,x,y+5.*s,c);}
    }
    fn sticker(&self,x:f32,y:f32)->bool{
        self.bitmap(&self.r.sticker,x,y)
    }
    fn bitmap(&self,cache:&stickers::Cache,x:f32,y:f32)->bool{
        let Some(bitmap)=&cache.bitmap else{return false};
        let size=unsafe{bitmap.GetPixelSize()};
        let k=cache.dip*0.5/size.width.max(size.height).max(1) as f32;
        let (w,h)=(size.width as f32*k,size.height as f32*k);
        let (cx,cy)=(self.x+x,self.y+y);
        let mode=if cache.pixel{D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR}else{D2D1_BITMAP_INTERPOLATION_MODE_LINEAR};
        unsafe{self.r.surface.DrawBitmap(bitmap,Some(&D2D_RECT_F{left:cx-w,top:cy-h,right:cx+w,bottom:cy+h}),1.,mode,None);}
        true
    }
    fn spectrum(&self,x:f32,y:f32,v:&View){
        for (i,b) in v.bars.to_le_bytes().into_iter().take(5).enumerate(){
            let h=3.+15.*b as f32/64.;
            self.pill(Box2(x-9.+i as f32*4.,y-h/2.,2.5,h),1.2,v.music_accent,1.);
        }
    }
    fn quota_ring(&self,x:f32,y:f32,r:f32,amount:Option<f32>,color:u32){
        let Some(pct)=amount else{return};
        let center=Vector2{X:self.x+x,Y:self.y+y};
        let circle=D2D1_ELLIPSE{point:center,radiusX:r,radiusY:r};
        let draw=|alpha|{
            self.color(color,alpha);
            unsafe{self.r.surface.DrawEllipse(&circle,&self.r.brush,1.85,None)}
        };
        if pct>=100. { draw(1.);return }
        draw(0.23);
        if pct<=0. {return}
        let sweep=std::f32::consts::TAU*pct/100.;
        let steps=(sweep*r/2.).ceil().max(1.) as usize;
        let point=|t:f32|Vector2{X:center.X+t.sin()*r,Y:center.Y-t.cos()*r};
        self.color(color,1.);
        for i in 0..steps{
            let step=sweep/steps as f32;
            let from=point((step*i as f32-0.025).max(0.));
            let to=point((step*(i+1) as f32+0.025).min(sweep));
            unsafe{self.r.surface.DrawLine(from,to,&self.r.brush,1.85,None)}
        }
    }
    fn agent(&mut self,row:&[String],x:f32,y:f32)->Result<()>{
        let slot=match row[1].as_str(){"codex"=>0,"claude"=>1,_=>2};
        self.pill(Box2(x-8.,y-8.,16.,16.),8.,WHITE,1.);
        if !self.bitmap(&self.r.agents[slot],x,y){self.label("AI",Box2(x-8.,y-8.,16.,16.),9,0x161820,true)?;}
        if row[2].is_empty()&&row[3].is_empty(){self.quota_ring(x,y,13.5,Some(0.),DIM);}
        self.quota_ring(x,y,13.5,row[2].parse().ok(),MINT);
        self.quota_ring(x,y,10.4,row[3].parse().ok(),0xb29aff);
        Ok(())
    }
    fn quota(&mut self,lines:&[String],side:bool)->Result<()>{
        let rows=["codex","claude","antigravity"].into_iter().filter_map(|icon|lines.chunks_exact(4).find(|r|r[1]==icon));
        let count=rows.clone().count();
        if count==0{
            let title=if lines.len()==4&&lines[1]!="api"{format!("{}  {}",lines[0],lines[2])}else{format!("AI 额度 · {} 项",lines.len()/4)};
            return self.label(&title,if side{Box2(-39.,18.,78.,76.)}else{Box2(-112.,3.,202.,30.)},12,WHITE,true)
        }
        if count==1{
            let row=&lines[..4];
            let (x,y)=if side{(0.,22.)}else{(-100.,18.)};
            self.agent(row,x,y)?;
            let short=match row[1].as_str(){"claude"=>"Claude","antigravity"=>"Antigravity",_=>"Codex"};
            if !side{self.label(short,Box2(-83.,3.,67.,30.),if short.len()>8{11}else{12},WHITE,true)?;}
            for (i,(name,c)) in [("5h",MINT),("周",0xb29aff)].into_iter().enumerate(){
                let pct=match row[i+2].parse::<f32>().ok(){
                    None=>"—".to_owned(),
                    Some(v) if v>0.&&v<1.=>"<1%".to_owned(),
                    Some(v) if v>99.&&v<100.=>">99%".to_owned(),
                    Some(v)=>format!("{v:.0}%"),
                };
                if side{
                    let top=40.+33.*i as f32;
                    self.label(name,Box2(-19.,top,38.,14.),10,c,true)?;
                    self.label(&pct,Box2(-20.,top+12.,40.,18.),11,WHITE,true)?;
                }else{
                    let dx=-15.+54.*i as f32;
                    self.label(name,Box2(dx,3.,17.,30.),10,c,true)?;
                    self.label(&pct,Box2(dx+16.,3.,37.,30.),11,WHITE,true)?;
                }
            }
        }else{
            for (i,row) in rows.enumerate(){
                let offset=i as f32-(count as f32-1.)/2.;
                let (x,y)=if side{(0.,55.+34.*offset)}else{(-15.+64.*offset,18.)};
                self.agent(row,x,y)?;
            }
        }
        Ok(())
    }
    fn agent_details(&mut self,lines:&[String],v:&View)->Result<()>{
        let total=lines.len()/4;
        let start=v.scroll.map_or(0,|s|s.get() as usize).min(total.saturating_sub(3));
        let title=if total>3{format!("剩余额度  {}–{}/{}",start+1,start+3,total)}else{"AI 剩余额度".into()};
        self.label(&title,Box2(-181.,6.,175.,30.),15,WHITE,true)?;
        if lines.chunks_exact(4).skip(start).take(3).any(|r|matches!(r[1].as_str(),"codex"|"claude"|"antigravity")){
            self.label("5 小时",Box2(2.,6.,72.,30.),12,MINT,true)?;
            self.label("每周",Box2(78.,6.,72.,30.),12,0xb29aff,true)?;
        }else{self.label("剩余 / 余额",Box2(15.,6.,140.,30.),12,MINT,true)?;}
        self.label("×",Box2(150.,6.,36.,30.),19,DIM,false)?;
        self.tabs(7,v,MINT)?;
        if total==0{return self.label("请在 AI 额度设置中开启平台监控与灵动岛联动",Box2(-182.,99.,364.,48.),13,DIM,false)}
        let h=if total>2{37.}else{49.};
        for (i,row) in lines.chunks_exact(4).skip(start).take(3).enumerate(){
            let y=80.+h*(i as f32+0.5);
            self.pill(Box2(-188.,y-h/2.,376.,h-3.),12.,WHITE,0.055);
            if matches!(row[1].as_str(),"summary"|"api"|"workbuddy"){
                self.label(&row[0],Box2(-181.,y-16.,202.,30.),12,WHITE,true)?;
                self.label(&row[2],Box2(22.,y-16.,152.,30.),13,MINT,true)?;
                continue
            }
            self.agent(row,-165.,y-1.)?;
            let size=if row[1]=="antigravity"{12}else{13};
            self.label(&row[0],Box2(-144.,y-16.,144.,30.),size,WHITE,true)?;
            for (j,c) in [MINT,0xb29aff].into_iter().enumerate(){
                let pct=if row[j+2].is_empty(){"—".into()}else{format!("{}%",row[j+2])};
                self.label(&pct,Box2(2.+76.*j as f32,y-16.,72.,30.),14,c,true)?;
            }
        }
        if total>3{self.pill(Box2(180.,82.+72.*start as f32/(total-3) as f32,3.,34.),1.5,DIM,0.65);}
        Ok(())
    }
    fn device_icon(&self,icon:DeviceIcon,x:f32,y:f32,c:u32){
        // Vector outlines use the existing brush and the same DIP scale as the digits.
        let outline=|w:f32,h:f32,r:f32|{
            let (cx,cy)=(self.x+x,self.y+y);
            self.color(c,1.);
            unsafe{self.r.surface.DrawRoundedRectangle(&D2D1_ROUNDED_RECT{
                rect:D2D_RECT_F{left:cx-w,top:cy-h,right:cx+w,bottom:cy+h},
                radiusX:r,radiusY:r},&self.r.brush,1.5,None)}
        };
        let dot=|dx:f32,dy:f32|self.pill(Box2(x+dx-1.,y+dy-1.,2.,2.),1.,c,1.);
        match icon{
            DeviceIcon::Mouse=>{
                outline(5.3,7.6,5.);
                self.pill(Box2(x-0.9,y-4.9,1.8,4.6),0.9,c,1.);
            }
            DeviceIcon::Headset=>{
                for sign in [-1.,1.]{
                    let p=[(0.,-6.8),(2.5,-6.4),(4.7,-5.),(6.2,-2.9),(6.8,-0.4),(6.8,3.8)];
                    for pair in p.windows(2){
                        let [(u,v),(a,b)]=[pair[0],pair[1]];
                        self.stroke(x+sign*u,y+v,x+sign*a,y+b,c);
                    }
                    self.pill(Box2(x+sign*5.6-2.,y,4.,6.6),1.7,c,1.);
                }
            }
            DeviceIcon::Gamepad=>{
                outline(8.4,5.6,4.);
                self.stroke(x-5.7,y,x-1.1,y,c);
                self.stroke(x-3.4,y-2.3,x-3.4,y+2.3,c);
                dot(2.6,1.1);dot(5.,-1.2);
            }
            DeviceIcon::Keyboard=>{
                outline(8.,5.7,1.9);
                for dx in [-5.,-1.7,1.7,5.]{dot(dx,-2.);dot(dx,0.8);}
                self.pill(Box2(x-4.,y+2.8,8.,1.4),0.7,c,1.);
            }
            DeviceIcon::Battery=>{
                outline(7.,4.5,1.7);
                self.pill(Box2(x+8.3,y-2.,1.5,4.),0.75,c,1.);
                self.pill(Box2(x-5.,y-2.5,5.8,5.),0.6,c,1.);
            }
        }
    }
    fn device_strip(&mut self,v:&View,side:bool)->Result<()>{
        let count=v.batteries.iter().flatten().count();
        if count==0 {
            return if side {self.label("暂无电量",Box2(-36.,42.,72.,28.),12,DIM,false)}
                else {self.label("暂无外设电量",Box2(-112.,3.,194.,30.),13,DIM,false)}
        }
        for (i,item) in v.batteries.iter().flatten().enumerate(){
            let offset=i as f32-(count as f32-1.)*0.5;
            let (cx,y)=if side{(if v.dots!=0{-4.}else{0.},56.+32.*offset)}
                else{(-15.+offset*if count==2{90.}else{70.},18.)};
            let (color,ink)=match item.tone {
                LevelTone::Cached=>(DIM,DIM),
                LevelTone::Low=>(GOLD,GOLD),
                LevelTone::Charging=>(MINT,MINT),
                LevelTone::Normal=>(MINT,WHITE),
            };
            let cached=item.tone==LevelTone::Cached;
            let size=if side || cached{12}else{14};
            let w=match item.pct{100=>40.,0..=9=>24.,_=>32.};
            self.device_icon(item.icon,cx-(w+5.)*0.5,y,color);
            let x=cx+11.5;
            if cached{self.label("上次",Box2(x-19.,y-13.5,38.,12.),9,DIM,false)?;}
            let mid=if cached{y+5.}else{y};
            self.label(&format!("{}%",item.pct),Box2(x-21.,mid-9.,42.,18.),size,ink,true)?;
        }
        Ok(())
    }
    fn vertical(&mut self,lines:&[String],v:&View)->Result<()>{
        for (i,c) in [MINT,GOLD].into_iter().enumerate(){
            if v.dots&(1<<i)!=0{self.pill(Box2(22.,16.+i as f32*9.,6.,6.),3.,c,1.);}
        }
        let quota=v.mode==9 && lines.len()>=4;
        if v.mode!=4 && !quota && !self.sticker(0.,25.){
            if let Some((art,_))=&self.r.art{
                unsafe{self.r.surface.DrawBitmap(art,Some(&D2D_RECT_F{left:self.x-12.,top:self.y+13.,right:self.x+12.,bottom:self.y+37.}),1.,D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,None);}
            }else{
                let name=match v.mode{2=>"音乐",3=>"天气",4=>"电量",5=>"FPS",_=>"系统"};
                self.label(name,Box2(-32.,13.,64.,24.),12,MINT,true)?;
            }
        }
        if v.mode==4 {self.device_strip(v,true)?;}
        else if quota {self.quota(lines,true)?;}
        else if lines.len()==3{
            self.label(&lines[0],Box2(-40.,41.,80.,20.),11,WHITE,true)?;
            for (i,name) in ["CPU","RAM"].into_iter().enumerate(){
                self.label(&format!("{name} {}",lines[i+1]),Box2(-38.,62.+i as f32*20.,76.,20.),11,if i==0{BLUE}else{DIM},true)?;
            }
        }else if let Some(title)=lines.first(){
            let words=title.split("   ").collect::<Vec<_>>();
            self.label(words[0],Box2(-38.,46.,76.,25.),13,WHITE,true)?;
            if v.mode==2{self.spectrum(0.,86.,v);}
            else{
                let sub=words.get(1).copied().unwrap_or("");
                self.label(sub,Box2(-38.,74.,76.,24.),11,DIM,false)?;
            }
        }
        self.pill(Box2(-17.,109.,34.,24.),12.,WHITE,if v.hot==Hit::Cycle{0.19}else{0.08});
        self.stroke(-4.,119.,0.,123.,DIM);
        self.stroke(0.,123.,4.,119.,DIM);
        Ok(())
    }
    fn compact(&mut self,lines:&[String],v:&View)->Result<()>{
        if v.side_x.is_some(){return self.vertical(lines,v)}
        for (i,c) in [0x49e58a,0xff9f37,0x48aaff].into_iter().enumerate(){
            if v.dots&(1<<i)!=0{self.pill(Box2(-120.+i as f32*8.,26.,6.,6.),3.,c,1.);}
        }
        if v.hot==Hit::Body{self.pill(Box2(-124.,4.,216.,28.),14.,WHITE,0.075);}
        let quota=v.mode==9 && lines.len()>=4;
        if v.mode!=4 && !quota && !self.sticker(-109.,18.){
            if let Some((art,_))=&self.r.art{
                unsafe{self.r.surface.DrawBitmap(art,Some(&D2D_RECT_F{left:self.x-119.,top:self.y+8.,right:self.x-99.,bottom:self.y+28.}),1.,D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,None);}
            }else{
                for (i,h) in [6.,12.,16.,9.].iter().enumerate(){
                    self.pill(Box2(-116.+i as f32*4.,18.-h/2.,2.5,*h),1.25,MINT,1.);
                }
            }
        }
        if v.mode==4 {self.device_strip(v,false)?;}
        else if quota {self.quota(lines,false)?;}
        else if lines.len()==3{
            self.arrow(-89.,18.,true,MINT);
            self.label(&lines[0],Box2(-84.,3.,63.,30.),11,WHITE,true)?;
            for (i,(name,c)) in [("CPU",BLUE),("RAM",0xc2acff)].into_iter().enumerate(){
                let x=-21.+i as f32*58.;
                self.label(name,Box2(x,4.,23.,28.),9,c,true)?;
                self.label(&lines[1+i],Box2(x+23.,3.,34.,30.),12,WHITE,true)?;
            }
        }else if let Some(title)=lines.first(){
            let media=matches!(v.mode,2|8);
            self.label(title,Box2(-96.,3.,if media{161.}else{187.},30.),13,WHITE,true)?;
            if media{
                self.spectrum(78.,18.,v);
            }
        }
        self.pill(Box2(96.,6.,24.,24.),12.,WHITE,if v.hot==Hit::Cycle{0.18}else{0.075});
        self.stroke(106.,14.,110.,18.,DIM);
        self.stroke(110.,18.,106.,22.,DIM);
        Ok(())
    }
    fn transport(&self,x:f32,y:f32,direction:i8,paused:bool,c:u32){
        if direction==0&&!paused{
            for dx in [-5.,2.]{self.pill(Box2(x+dx,y-7.,3.5,14.),1.5,c,1.);}
            return
        }
        let d=if direction<0{-1.}else{1.};
        if direction!=0{self.pill(Box2(x+7.*d-1.,y-6.,2.,12.),1.,c,1.);}
        for j in 0..12{
            let h=7.-j as f32*0.54;
            self.pill(Box2(x+(j as f32-5.5)*d-0.55,y-h,1.1,h*2.),0.,c,1.);
        }
    }
    fn paragraph(&mut self,text:&str,scroll:&std::cell::Cell<f32>)->Result<()>{
        let i=self.next;
        self.next+=1;
        let key=[362,0,15,0];
        unsafe{
            if !self.r.labels.get(i).is_some_and(|(s,k,_)|s==text&&*k==key){
                let units:Vec<_>=text.encode_utf16().collect();
                let layout=self.r.factory.CreateTextLayout(&units,&self.r.format,362.,1_000_000.)?;
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
                layout.SetFontSize(15.,DWRITE_TEXT_RANGE{startPosition:0,length:units.len() as u32})?;
                let entry=(text.to_owned(),key,layout);
                if self.r.labels.len()==i{self.r.labels.push(entry)}else{self.r.labels[i]=entry}
            }
            let layout=&self.r.labels[i].2;
            let mut metrics=DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let h=134.;
            let max=(metrics.height-h).max(0.);
            let y=scroll.get().min(max);
            scroll.set(y);
            let (left,top)=(self.x-181.,self.y+48.);
            self.color(WHITE,1.);
            self.r.surface.PushAxisAlignedClip(&D2D_RECT_F{left,top,right:left+362.,bottom:top+h},D2D1_ANTIALIAS_MODE_ALIASED);
            self.r.surface.DrawTextLayout(Vector2{X:left,Y:top-y},layout,&self.r.brush,D2D1_DRAW_TEXT_OPTIONS_CLIP);
            self.r.surface.PopAxisAlignedClip();
            if max>0.{
                let thumb=(h*h/metrics.height).max(10.);
                self.pill(Box2(187.,48.+(h-thumb)*y/max,2.,thumb),1.,DIM,0.75);
            }
        }
        Ok(())
    }
    fn notice_icon(&self,left:f32,top:f32,size:f32)->bool{
        let Some((art,_))=&self.r.art else{return false};
        let (left,top)=(self.x+left,self.y+top);
        unsafe{self.r.surface.DrawBitmap(art,Some(&D2D_RECT_F{left,top,right:left+size,bottom:top+size}),1.,D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,None);}
        true
    }
    fn tabs(&mut self,page:usize,v:&View,accent:u32)->Result<()>{
        self.pill(Box2(-191.,44.,382.,32.),16.,WHITE,0.065);
        for (i,name) in ui::TABS.iter().enumerate(){
            let enabled=v.show_quota||page==7;
            if !enabled&&ui::TAB_PAGES[i]==7{continue}
            let b=ui::tab(i,enabled);
            let id=ui::TAB_PAGES[i];
            let active=page==id||(page==5&&i==1);
            if active{self.pill(b,15.,if page==3{WHITE}else{accent},0.19)}
            else if v.hot==Hit::Tab(id){self.pill(b,15.,WHITE,0.11)}
            self.label(name,b,13,if active{if page==3{WHITE}else{accent}}else{0xd2d6e0},active)?;
        }
        Ok(())
    }
    fn compose(&mut self,lines:&[String],v:&View)->Result<()>{
        let get=|i:usize|lines.get(i).map_or("",String::as_str);
        if v.page==Some(7)&&!v.notice{return self.agent_details(lines,v)}
        if let Some(scroll)=v.scroll {
            let inset=if v.notice && self.notice_icon(-182.,10.,24.){31.}else{0.};
            let width=if get(2).is_empty(){325.}else{243.};
            self.label(get(0),Box2(-183.+inset,7.,width-inset,30.),15,WHITE,true)?;
            if !get(2).is_empty(){
                self.pill(Box2(68.,8.,75.,29.),14.,MINT,0.13);
                self.label(get(2),Box2(68.,8.,75.,29.),13,MINT,true)?;
            }
            self.label("×",Box2(150.,6.,36.,32.),20,DIM,false)?;
            if get(1).is_empty(){return Ok(())}
            return self.paragraph(get(1),scroll)
        }
        if v.notice{
            // A one-line side notification is centred in its widened capsule.
            if v.side_x.is_some() && get(1).is_empty(){self.y+=28.;}
            let icon=self.notice_icon(-124.,7.,22.);
            if matches!(get(2),"已读"|"复制"){
                self.label(get(0),Box2(-96.,2.,159.,32.),14,WHITE,true)?;
                self.label(get(2),Box2(70.,2.,56.,32.),13,MINT,true)?;
            }else{
                if !icon{self.pill(Box2(-119.,13.,10.,10.),5.,MINT,1.);}
                self.label(get(0),Box2(-96.,2.,216.,32.),14,WHITE,true)?;
            }
            if get(1).is_empty(){return Ok(())}
            return self.label(get(1),Box2(-130.,55.,260.,36.),13,WHITE,false)
        }
        let Some(page)=v.page else{return self.compact(lines,v)};
        let accent=if page==0&&v.music_accent!=0{v.music_accent}else{ACCENTS[page]};
        if !self.sticker(-172.,22.){ self.pill(Box2(-179.,17.,10.,10.),5.,accent,1.); }
        self.label(get(0),Box2(-149.,4.,298.,36.),16,WHITE,true)?;
        if v.hot==Hit::Close{self.pill(Box2(155.,8.,28.,28.),14.,WHITE,0.14);}
        self.stroke(164.,24.,169.,19.,DIM);
        self.stroke(169.,19.,174.,24.,DIM);
        self.tabs(page,v,accent)?;
        if page==3&&lines.len()>=5{return self.weather(lines,v)}
        match page{
            0 if v.lyrics=>{
                self.pill(Box2(-186.,123.,372.,23.),11.,accent,0.11);
                for i in 0..5{
                    let active=i==2;
                    self.label(get(i+2),Box2(-182.,79.+22.*i as f32,364.,22.),if active{15}else{12},if active{accent}else{DIM},active)?;
                }
                return Ok(())
            }
            0=>{
                self.pill(Box2(-190.,82.,70.,70.),17.,accent,0.12);
                if let Some((art,_))=&self.r.art{
                    unsafe{self.r.surface.DrawBitmap(art,Some(&D2D_RECT_F{left:self.x-185.,top:self.y+87.,right:self.x-125.,bottom:self.y+147.}),1.,D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,None);}
                }else{
                    self.pill(Box2(-185.,87.,60.,60.),14.,accent,0.14);
                    self.label("♫",Box2(-185.,87.,60.,60.),29,accent,true)?;
                }
                self.label(get(2),Box2(-117.,79.,239.,27.),13,WHITE,false)?;
                self.label("歌词",Box2(122.,79.,32.,27.),12,accent,true)?;
                self.spectrum(167.,92.,v);
                let bar=ui::SEEK;
                self.pill(Box2(bar.0,110.,bar.2,3.),1.5,WHITE,0.17);
                if let Some(t)=self.r.progress{
                    self.pill(Box2(bar.0,110.,bar.2*t,3.),1.5,accent,1.);
                    let rad=if v.hot==Hit::Seek{5.}else{3.};
                    self.pill(Box2(bar.0+bar.2*t-rad,111.5-rad,rad*2.,rad*2.),rad,WHITE,1.);
                }
                for (i,txt) in [(-1,"上一首"),(0,get(3)),(1,"下一首")]{
                    let b=ui::control(i,true);
                    let over=v.hot==Hit::Control(i);
                    if i==0||over{self.pill(b,17.,if i==0{accent}else{WHITE},if over{0.34}else{0.18});}
                    self.transport(b.0+b.2/2.,b.1+b.3/2.,i,txt=="播放",if i==0{accent}else{WHITE});
                }
            }
            1|2=>{
                let system=page==1;
                let w=if system{106.}else{186.};
                for i in 0..2{
                    let x=-190.+i as f32*(w+8.);
                    let c=if i==0{accent}else{BLUE};
                    self.pill(Box2(x,83.,w,68.),14.,c,0.075);
                    let name=if system{["CPU","内存"]}else{["游戏帧率  FPS","屏幕刷新率  Hz"]};
                    self.label(name[i],Box2(x,85.,w,19.),11,c,true)?;
                    self.label(get(i+2),Box2(x,102.,w,if system{31.}else{43.}),23,WHITE,true)?;
                    if system{
                        let t=get(i+2).trim_end_matches('%').parse::<f32>().unwrap_or(0.)/100.;
                        self.pill(Box2(x+13.,139.,w-26.,3.),1.5,c,0.17);
                        if t>0.{self.pill(Box2(x+13.,139.,(w-26.)*t,3.),1.5,c,1.);}
                    }
                }
                if system{
                    self.pill(Box2(38.,83.,152.,68.),14.,WHITE,0.06);
                    for i in 0..2{
                        let y=103.+i as f32*28.;
                        self.arrow(58.,y,i==0,if i==0{MINT}else{BLUE});
                        self.label(get(4+i),Box2(68.,y-13.,112.,26.),14,WHITE,true)?;
                    }
                }
            }
            5=>{
                let count=lines.len().saturating_sub(2)/2;
                if count==0{self.label("暂无外设电量",Box2(-180.,85.,360.,64.),15,DIM,false)?;}
                for i in 0..count{
                    let w=388./count as f32;
                    let x=-190.+i as f32*w;
                    let pct=get(3+i*2);
                    let cached=pct.starts_with(crate::island_native::cards::LAST_LEVEL);
                    let c=if cached{DIM}else if pct.trim_end_matches('%').parse::<f32>().unwrap_or(100.)<=20.{GOLD}else{MINT};
                    self.pill(Box2(x,83.,w-8.,68.),14.,c,0.08);
                    self.label(get(2+i*2),Box2(x+4.,86.,w-16.,24.),12,DIM,false)?;
                    self.label(pct,Box2(x,109.,w-8.,35.),if cached{18}else{22},c,true)?;
                }
            }
            _=>{
                self.label(get(2),Box2(-190.,84.,142.,62.),29,GOLD,true)?;
                for (i,txt) in [(-1,"25 分钟"),(0,get(3)),(1,"结束")]{
                    let b=ui::control(i,false);
                    self.pill(Box2(b.0+2.,b.1,b.2-4.,b.3),16.,if i==0{GOLD}else{WHITE},if v.hot==Hit::Control(i){0.24}else if i==0{0.15}else{0.065});
                    self.label(txt,b,13,if i==0{GOLD}else{WHITE},true)?;
                }
            }
        }
        for (b,key,txt) in [(ui::CLIPS,Hit::Clips,"剪贴板"),(ui::DEVICE,Hit::Devices,get(1)),(ui::MORE,Hit::More,"更多  ›")]{
            let over=v.hot==key;
            if over{self.pill(b,16.,WHITE,0.12);}
            self.label(txt,Box2(b.0+7.,b.1,b.2-14.,b.3),12,if over{WHITE}else if key==Hit::Devices&&txt.contains('%'){MINT}else{DIM},false)?;
        }
        Ok(())
    }
    fn weather(&mut self,lines:&[String],v:&View)->Result<()>{
        if v.meteo_credit{
            self.label(&lines[2],Box2(-186.,76.,114.,15.),12,WHITE,true)?;
            if v.hot==Hit::WeatherSource{self.pill(ui::WEATHER_SOURCE,7.,WHITE,0.16);}
            self.label("Open-Meteo ↗",ui::WEATHER_SOURCE,11,WHITE,false)?;
        }else{
            self.label(&lines[2],Box2(-186.,79.,114.,26.),13,WHITE,true)?;
        }
        for (i,(name,key)) in [("一周","week"),("逐时","hourly"),("详情","details")].into_iter().enumerate(){
            let b=ui::weather(i);
            let active=v.weather==key;
            if active||v.hot==Hit::Weather(i){self.pill(b,13.5,WHITE,if active{0.22}else{0.11});}
            self.label(name,b,12,WHITE,active)?;
        }
        self.pill(ui::TABLE,14.,0x050915,if v.hot==Hit::Forecast{0.23}else{0.35});
        let count=lines.len().saturating_sub(5);
        if count==0{
            for i in 0..2{self.label(&lines[3+i],Box2(-186.,116.+i as f32*33.,372.,32.),13,WHITE,false)?;}
        }else{
            let w=384./count as f32;
            for (i,col) in lines[5..].iter().enumerate(){
                let x=-192.+i as f32*w;
                if i==0{self.pill(Box2(x,114.,w,75.),11.,WHITE,0.11);}
                for (j,t) in col.lines().take(4).enumerate(){
                    let (y,h,size,c)=[(114.,17.,11,WHITE),(131.,21.,16,GOLD),(152.,18.,12,WHITE),(170.,17.,11,0xaedfff)][j];
                    self.label(t,Box2(x,y,w,h),size,c,j==2)?;
                }
            }
        }
        Ok(())
    }
}
impl Renderer{
    pub fn text(&mut self,lines:&[String],scale:f32,top:f32,view:View)->Result<()>{
        // A quick open/close can reuse the previous layout at the other size.
        // Never retain a second set for notices or scrolling detail views.
        let expanded=view.page.is_some();
        if view.notice || view.scroll.is_some() || self.transient {
            self.discard_alternate();
        } else if self.expanded!=expanded {
            std::mem::swap(&mut self.labels,&mut self.alternate);
        }
        self.transient=view.notice || view.scroll.is_some();
        self.expanded=expanded;
        unsafe{
            self.context.PSSetShaderResources(0,Some(&[None]));
            self.surface.BeginDraw();
            self.surface.Clear(Some(&D2D1_COLOR_F::default()));
        }
        let mut paint=Paint{next:0,x:view.side_x.unwrap_or(self.width as f32/(scale*2.)),y:top,r:self};
        let status=paint.compose(lines,&view);
        let count=paint.next;
        self.labels.truncate(count);
        unsafe{self.surface.EndDraw(None,None)?;}
        status
    }
}
