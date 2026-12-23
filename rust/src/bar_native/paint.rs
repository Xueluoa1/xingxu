//! DirectWrite text runs and the taskbar's transparent composition surface.
use super::Item;
use crate::island_native::gpu;
use windows::{core::{Result,w},Win32::{Foundation::HWND,Graphics::{
    Direct2D::{*,Common::*},DirectWrite::*,Dxgi::*,DirectComposition::*,
}}};
use windows_numerics::Vector2;
use std::{collections::VecDeque,rc::Rc};

fn color(c:u32,a:f32)->D2D1_COLOR_F{
    D2D1_COLOR_F{r:((c>>16)&255) as f32/255.,g:((c>>8)&255)as f32/255.,b:(c&255)as f32/255.,a:a.clamp(0.,1.)}
}
fn point(x:f32,y:f32)->Vector2{Vector2{X:x,Y:y}}
fn rect(x:f32,y:f32,w:f32,h:f32)->D2D_RECT_F{D2D_RECT_F{left:x,top:y,right:x+w,bottom:y+h}}
fn offset(distance:f32,seconds:f32)->f32{
    if distance<=4.{return 0.}
    let duration=(distance/22.+3.).max(4.);
    ((seconds.rem_euclid(duration)/duration-0.15)/0.7).clamp(0.,1.)*(distance+6.)
}
struct Run { text:String,font:String,size:u8,bold:bool,layout:IDWriteTextLayout,width:f32 }
pub struct Canvas {
    _device:Rc<gpu::Device>,_target:IDCompositionTarget,_tree:IDCompositionDevice,
    chain:IDXGISwapChain1, surface:ID2D1RenderTarget,brush:ID2D1SolidColorBrush,
    write:IDWriteFactory,format:IDWriteTextFormat,runs:VecDeque<Run>,
    gradients:Vec<(u32,ID2D1LinearGradientBrush)>,
}
impl Canvas {
    pub fn new(hwnd:windows_sys::Win32::Foundation::HWND,width:u32,height:u32,scale:f32)->Result<Self>{
        let device=gpu::device()?;
        let (chain,tree,target)=gpu::compose(&device,HWND(hwnd),width,height,2)?;
        unsafe{
            let surface=gpu::surface(&device,&chain.GetBuffer::<IDXGISurface>(0)?,scale)?;
            let brush=surface.CreateSolidColorBrush(&color(0xffffff,1.),None)?;
            let write:IDWriteFactory=DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format=write.CreateTextFormat(w!("Microsoft YaHei UI"),None,DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,13.,w!("zh-CN"))?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(Self{_device:device,_target:target,_tree:tree,chain,surface,brush,write,format,runs:VecDeque::new(),gradients:vec![]})
        }
    }
    fn run(&mut self,text:&str,font:&str,size:u8,bold:bool)->Result<(IDWriteTextLayout,f32)>{
        if let Some(r)=self.runs.iter().find(|r|r.text==text&&r.font==font&&r.size==size&&r.bold==bold){
            return Ok((r.layout.clone(),r.width))
        }
        unsafe{
            let mut units=Vec::with_capacity(text.len().min(1024));
            for c in text.chars().take(512){units.extend_from_slice(c.encode_utf16(&mut [0;2]));}
            let layout=self.write.CreateTextLayout(&units,&self.format,16384.,32.)?;
            let range=DWRITE_TEXT_RANGE{startPosition:0,length:units.len() as u32};
            if !font.is_empty(){layout.SetFontFamilyName(windows::core::PCWSTR(crate::native::wide(font).as_ptr()),range)?;}
            if bold{layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD,range)?;}
            layout.SetFontSize(size as f32,range)?;
            let mut m=DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            if self.runs.len()>=48{self.runs.pop_front();}
            self.runs.push_back(Run{text:text.to_owned(),font:font.to_owned(),size,bold,layout:layout.clone(),width:m.width});
            Ok((layout,m.width))
        }
    }
    fn icon_width(item:&Item)->f32{
        if item.icon.is_empty(){0.}else if item.kind=="weather"{27.}else{22.}
    }
    pub fn measure(&mut self,item:&Item)->Result<f32>{
        if item.kind=="lyric"{return Ok(240.)}
        let main=self.run(&item.text,&item.font,12,item.kind=="time")?.1;
        let width=match item.kind.as_str(){
            "notify"=>main+5.+self.run(&item.sub,&item.font,12,true)?.1,
            "weather"|"sys" if !item.sub.is_empty()=>main.max(self.run(&item.sub,&item.font,11,false)?.1),
            _=>main,
        };
        Ok(width.ceil()+20.+Self::icon_width(item))
    }
    unsafe fn label(&mut self,text:&str,font:&str,size:u8,bold:bool,x:f32,y:f32,c:u32,a:f32)->Result<f32>{
        if text.is_empty(){return Ok(0.)}
        let (layout,width)=self.run(text,font,size,bold)?;
        self.brush.SetColor(&color(c,a));
        self.surface.DrawTextLayout(point(x,y-16.),&layout,&self.brush,D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        Ok(width)
    }
    unsafe fn fade(&mut self,c:u32)->Result<ID2D1LinearGradientBrush>{
        if let Some((_,b))=self.gradients.iter().find(|(k,_)|*k==c){return Ok(b.clone())}
        let stops=[(0.,0.),(0.06,1.),(0.94,1.),(1.,0.)].map(|(position,a)|D2D1_GRADIENT_STOP{position,color:color(c,a)});
        let ramp=self.surface.CreateGradientStopCollection(&stops,D2D1_GAMMA_2_2,D2D1_EXTEND_MODE_CLAMP)?;
        let b=self.surface.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES{startPoint:point(0.,0.),endPoint:point(1.,0.)},None,&ramp)?;
        if self.gradients.len()>=8{self.gradients.clear()}
        self.gradients.push((c,b.clone()));
        Ok(b)
    }
    unsafe fn lyric(&mut self,item:&Item,x:f32,y:f32,w:f32)->Result<()>{
        if w<1.{return Ok(())}
        let (layout,width)=self.run(&item.text,&item.font,13,false)?;
        let over=width-w;
        let shift=if item.scroll{offset(over,item.seconds)}else{0.};
        let alpha=if item.fade&&item.playing{(item.seconds/0.45).clamp(0.,1.)}else{1.};
        let front=if item.hl{(width*item.progress-shift).clamp(0.,w)}else{0.};
        for (l,r,c) in [(0.,front,item.hc),(front,w,item.tc)]{
            if r<=l{continue}
            let brush=if item.fade&&over>4.{
                let b=self.fade(c)?;
                b.SetStartPoint(point(x-if shift>1.{0.}else{0.07*w},0.));
                b.SetEndPoint(point(x+w+if shift>=over{0.07*w}else{0.},0.));
                b.SetOpacity(alpha);
                Some(b)
            }else{None};
            self.surface.PushAxisAlignedClip(&rect(x+l,y-14.,r-l,28.),D2D1_ANTIALIAS_MODE_ALIASED);
            let pt=point(x-shift,y-16.+8.*(1.-alpha));
            if let Some(b)=brush{
                self.surface.DrawTextLayout(pt,&layout,&b,D2D1_DRAW_TEXT_OPTIONS_NONE);
            }else{
                self.brush.SetColor(&color(c,alpha));
                self.surface.DrawTextLayout(pt,&layout,&self.brush,D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            self.surface.PopAxisAlignedClip();
        }
        self.brush.SetColor(&color(item.hc,1.));
        for i in 0..5{
            let h=if item.playing{9.+6.*(item.seconds*(8.+i as f32)+i as f32*1.7).sin()}else{2.};
            self.surface.FillRoundedRectangle(&D2D1_ROUNDED_RECT{rect:rect(x+w+7.+i as f32*4.,y-h/2.,2.5,h),radiusX:1.,radiusY:1.},&self.brush);
        }
        Ok(())
    }
    unsafe fn content(&mut self,item:&Item)->Result<()>{
        let y=item.y+item.h*0.5;
        let pad=Self::icon_width(item);
        let x=item.x+10.+pad;
        let weather=item.kind=="weather";
        if pad!=0.{
            self.label(&item.icon,if weather{"Segoe UI Emoji"}else{"Segoe MDL2 Assets"},if weather{18}else{15},false,item.x+10.,y,item.icc,1.)?;
        }
        match item.kind.as_str(){
            "weather"|"sys"=>{
                self.label(&item.text,&item.font,12,false,x,y-7.,item.tc,1.)?;
                self.label(&item.sub,&item.font,11,false,x,y+8.,item.tc,0.7)?;
            }
            "notify"=>{
                let width=self.label(&item.text,&item.font,12,false,x,y,item.tc,1.)?;
                self.label(&item.sub,&item.font,12,true,x+width+5.,y,item.nc,1.)?;
            }
            "lyric"=>self.lyric(item,x,y,item.w-20.-pad-26.)?,
            _=>{self.label(&item.text,&item.font,12,item.kind=="time",x,y,item.tc,1.)?;}
        }
        Ok(())
    }
    pub fn draw(&mut self,items:&[Item],light:bool,hot:Option<usize>)->Result<()>{
        unsafe{
            self.surface.BeginDraw();
            self.surface.Clear(Some(&color(0,0.)));
            let mut result=Ok(());
            for (i,item) in items.iter().enumerate(){
                let bounds=rect(item.x,item.y,item.w,item.h);
                let hover=hot==Some(i);
                self.brush.SetColor(&color(if light&&hover{0}else{0xffffff},item.bo+if light&&hover{0.06}else if hover{0.1}else{0.}));
                self.surface.FillRoundedRectangle(&D2D1_ROUNDED_RECT{rect:bounds,radiusX:8.,radiusY:8.},&self.brush);
                self.surface.PushAxisAlignedClip(&bounds,D2D1_ANTIALIAS_MODE_ALIASED);
                result=self.content(item);
                self.surface.PopAxisAlignedClip();
                if result.is_err(){break}
            }
            self.surface.EndDraw(None,None)?;
            result?;
            self.chain.Present(0,DXGI_PRESENT(0)).ok()
        }
    }
}
#[test]
fn marquee_holds_at_both_ends(){
    assert_eq!(offset(4.,2.),0.);
    assert_eq!(offset(22.,0.2),0.);
    assert_eq!(offset(22.,3.8),28.);
    assert_eq!(offset(22.,4.),0.);
}

#[test]
fn composition_draws_all_six_kinds_and_reuses_layouts()->super::Result<()> {
    use crate::native;
    native::initialize();
    let win=native::Window::new("bar-native","任务栏渲染测试",native::rect(0,0,1240,48))?;
    let mut canvas=Canvas::new(win.0,1240,48,1.)?;
    let mut items=Vec::new();
    for (kind,text,sub,icon) in [
        ("time","12:34","","\u{e823}"),("date","12月20日 星期日","","\u{e787}"),
        ("sys","CPU 10%","内存 11%","\u{e9d9}"),("weather","14° 晴","北京","☀"),
        ("notify","待办","3 项","\u{ea8f}"),("lyric","Scrolling lyrics · 这是一条用于测试淡出和高亮的长歌词","","\u{e8d2}"),
    ]{
        let mut item=Item{kind:kind.into(),text:text.into(),sub:sub.into(),icon:icon.into(),
            font:"Microsoft YaHei UI".into(),tc:0xffffff,icc:0xff0000,hc:0xaaeeff,nc:0xffff44,
            playing:true,fade:true,scroll:true,hl:true,seconds:2.,progress:0.5,..Default::default()};
        item.w=canvas.measure(&item)?;
        assert!(item.w>40.);
        items.push(item);
    }
    super::layout::place(&mut items,1240.,48.,[0.;2],1.);
    canvas.draw(&items,false,None)?;
    let count=canvas.runs.len();
    canvas.draw(&items,true,Some(3))?;
    assert_eq!(count,canvas.runs.len());
    Ok(())
}
