use super::layout::Scene;
use crate::native::Window;
use windows_sys::Win32::{Foundation::{RECT,HWND},Graphics::Gdi::*,UI::WindowsAndMessaging::*};
use std::{mem::{size_of,zeroed},ptr::{null,null_mut}};

pub fn render_window(bounds:RECT)->std::io::Result<Window>{
    let win=Window::new("island-render","星叙 · 灵动岛画面",bounds)?;
    unsafe{
        if SetLayeredWindowAttributes(win.0,0,255,LWA_ALPHA)==0{return Err(std::io::Error::last_os_error())}
    }
    Ok(win)
}

// The OS hit-tests a layered window's alpha before routing the mouse.
// Reuse one top-down DIB throughout a transition. Calling SetWindowRgn on
// every frame instead forces synchronous redraw of underlying applications.
pub struct Mask{
    dc:HDC,bitmap:HBITMAP,previous:HGDIOBJ,bits:*mut u32,w:i32,h:i32,
    spans:Box<[i16]>,
}
impl Mask{
    pub fn new(hwnd:HWND,w:i32,h:i32)->std::io::Result<Self>{
        if !(1..=4096).contains(&w)||!(1..=2048).contains(&h){return Err(std::io::ErrorKind::InvalidInput.into())}
        unsafe{
            let dc=CreateCompatibleDC(null_mut());
            if dc.is_null(){return Err(std::io::Error::last_os_error())}
            let mut info:BITMAPINFO=zeroed();
            info.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth=w;
            info.bmiHeader.biHeight=-h;
            info.bmiHeader.biPlanes=1;
            info.bmiHeader.biBitCount=32;
            let mut raw=null_mut();
            let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut raw,null_mut(),0);
            if bitmap.is_null()||raw.is_null(){
                let e=std::io::Error::last_os_error();
                DeleteDC(dc);return Err(e)
            }
            let previous=SelectObject(dc,bitmap);
            if previous.is_null(){
                let e=std::io::Error::last_os_error();
                DeleteObject(bitmap);DeleteDC(dc);return Err(e)
            }
            let ex=GetWindowLongPtrW(hwnd,GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(hwnd,GWL_EXSTYLE,(ex|WS_EX_LAYERED|WS_EX_NOACTIVATE) as isize);
            SetWindowLongPtrW(hwnd,GWLP_USERDATA,2);
            raw.cast::<u32>().write_bytes(0,(w*h) as usize);
            Ok(Self{dc,bitmap,previous,bits:raw.cast(),w,h,
                spans:vec![-1;w.max(h) as usize].into_boxed_slice()})
        }
    }
    pub fn apply(&mut self,hwnd:HWND,scene:&Scene)->std::io::Result<()>{
        let (w,h)=(self.w,self.h);
        let side=scene.attrs[0][2]>0.;
        let (rows,span)=if side{(w,h)}else{(h,w)};
        let first=self.spans[0]<0;
        let (mut begin,mut end,mut outer)=(rows,0,0);
        for y in 0..rows{
            let fy=y as f32+0.5;
            let inside=|i:i32|{
                let x=i as f32+0.5;
                (if side {scene.distance(fy,x)}else{scene.distance(x,fy)})<=0.
            };
            // Consecutive scanlines often share the same flat wall. Confirm
            // both adjacent pixels before reusing it, including at liquid joins.
            let prior=if y>0{self.spans[(y-1) as usize] as i32}else{-1};
            let mut lo=span/2;
            let mut hi=if prior>lo && inside(prior-1) && (prior==span || !inside(prior)){
                lo=prior-1;
                prior
            }else if inside(lo){span}else{0};
            while hi-lo>1{
                let mid=(lo+hi)/2;
                if inside(mid){lo=mid}else{hi=mid}
            }
            let old=self.spans[y as usize] as i32;
            if hi==old{continue}
            self.spans[y as usize]=hi as i16;
            // The contour is symmetric about the centre pixel (or pixel pair).
            // Include both the old and new edges when shrinking the hit area.
            let from=old.max(span/2);
            let to=hi.max(span/2);
            let (a,b)=(from.min(to),from.max(to));
            if a==b{continue}
            begin=begin.min(y);
            end=y+1;
            outer=outer.max(b);
            let alpha=if to>from {0x01000000}else{0};
            if side {
                for row in a..b {
                    unsafe {
                        self.bits.add((row*w+y) as usize).write(alpha);
                        self.bits.add(((h-1-row)*w+y) as usize).write(alpha);
                    }
                }
                continue
            }
            let line=unsafe{std::slice::from_raw_parts_mut(self.bits.add((w*y) as usize),w as usize)};
            line[a as usize..b as usize].fill(alpha);
            line[(w-b) as usize..(w-a) as usize].fill(alpha);
        }
        if !first && begin>=end{return Ok(())}
        let dirty=if side{
            RECT{left:begin,top:span-outer,right:end,bottom:outer}
        }else{
            RECT{left:span-outer,top:begin,right:outer,bottom:end}
        };
        let size=windows_sys::Win32::Foundation::SIZE{cx:w,cy:h};
        let pt=windows_sys::Win32::Foundation::POINT{x:0,y:0};
        let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
        let update=UPDATELAYEREDWINDOWINFO{
            cbSize:size_of::<UPDATELAYEREDWINDOWINFO>() as u32,hdcDst:null_mut(),pptDst:null(),
            psize:&size,hdcSrc:self.dc,pptSrc:&pt,crKey:0,pblend:&blend,dwFlags:ULW_ALPHA,
            prcDirty:if first{null()}else{&dirty},
        };
        if unsafe{UpdateLayeredWindowIndirect(hwnd,&update)}==0{
            let err=std::io::Error::last_os_error();
            self.spans.fill(-1);
            unsafe{self.bits.write_bytes(0,(w*h) as usize);}
            return Err(err)
        }
        Ok(())
    }
}
impl Drop for Mask{
    fn drop(&mut self){unsafe{
        SelectObject(self.dc,self.previous);
        DeleteObject(self.bitmap);
        DeleteDC(self.dc);
    }}
}

#[test]
fn incremental_capsule_mask_matches_every_pixel()->std::io::Result<()>{
    crate::native::initialize();
    for (w,h) in [(488,276),(611,345)] {
        let input=Window::new("island","胶囊命中测试",crate::native::rect(0,0,w,h))?;
        let mut mask=Mask::new(input.0,w,h)?;
        let g=super::layout::Geometry{cx:w as f32/2.,scale:h as f32/276.,top:8.,notch:false,fusion:1.,tint:[0.;4]};
        for (e,n) in [(0.,0.),(0.3,0.),(1.04,0.),(1.,0.),(0.,0.),(0.,1.),(0.,0.),(0.,0.)]{
            let scene=g.scene(e,n);
            mask.apply(input.0,&scene)?;
            for y in 0..h{
                for x in 0..w{
                    let hit=scene.distance(x as f32+0.5,y as f32+0.5)<=0.;
                    let pixel=unsafe{*mask.bits.add((y*w+x) as usize)};
                    assert_eq!(pixel!=0,hit,"{w} {e} {n} ({x},{y})");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn vertical_columns_follow_contour()->std::io::Result<()>{
    crate::native::initialize();
    let (w,h)=(489,341);
    let input=Window::new("island","侧边命中测试",crate::native::rect(0,0,w,h))?;
    let mut mask=Mask::new(input.0,w,h)?;
    let g=super::layout::Geometry{cx:w as f32/2.,scale:1.,top:8.,notch:false,fusion:1.,tint:[0.;4]};
    for right in [false,true]{
        for (e,n) in [(0.,0.),(0.5,0.),(1.,0.),(0.,1.),(0.,0.)]{
            let scene=g.side_scene(h as f32/2.,right,e,n);
            mask.apply(input.0,&scene)?;
            for y in (0..h).step_by(3){
                for x in (0..w).step_by(3){
                    let d=scene.distance(x as f32+0.5,y as f32+0.5);
                    let pixel=unsafe{*mask.bits.add((y*w+x) as usize)};
                    assert_eq!(pixel!=0,d<=0.,"{right} {e} {n} ({x},{y})");
                }
            }
        }
    }
    Ok(())
}
