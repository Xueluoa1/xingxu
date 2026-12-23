use super::*;
use crate::{asset_cache,config::{list,string,ValueExt}};
use std::{path::Path,io::Read};
use windows::Win32::{Graphics::Imaging::*,System::Com::{CoCreateInstance,CLSCTX_INPROC_SERVER}};

#[derive(Default)]
pub(super) struct Cache {
    id:String,src:String,ready:bool,
    pub(super) bitmap:Option<ID2D1Bitmap>,
    pub(super) dip:f32,
    pub(super) pixel:bool,
}

impl Renderer {
    pub fn load_agents(&mut self,scale:f32){
        let size=(15.*scale).round().clamp(1.,256.) as u32;
        for (slot,path) in self.agents.iter_mut().zip(["/ui/agent-codex.png","/ui/agent-claude.png","/ui/agent-antigravity.png"]){
            if slot.ready{continue}
            slot.bitmap=crate::assets::built_in(path).and_then(|(_,bytes)|decode(&self.surface,bytes,false,size,false));
            slot.dip=15.;
            slot.ready=true;
        }
    }
    pub fn set_sticker(&mut self,s:&serde_json::Value,cache:&Path,scale:f32)->bool {
        let id=if s["stickerGlobal"]==true || s["style"]=="pixel" { string(&s["sticker"]) }else{"none"};
        let src=list(&s["customStickers"]).iter().find(|item|item["id"]==id).map_or("",|item|string(&item["src"]));
        let ready=cache.parent().is_some();
        let dip=24.*(s["stickerScale"].num(100.).clamp(80.,130.) as f32)/100.;
        let pixel=s["stickerPixelated"]==true;
        let prev=&self.sticker;
        // Import creates a fresh immutable GUID per asset, including reimports.
        // The renderer is recreated when display DPI or island scale changes.
        if prev.id==id && prev.src==src && prev.dip==dip && prev.pixel==pixel && prev.ready==ready {return false}
        let size=(dip*scale).round().clamp(1.,256.) as u32;
        let bitmap=if id.is_empty()||id=="none"{None}else{
            load(&self.surface,id,src,cache,size,pixel)
        };
        self.sticker=Cache{id:id.into(),src:src.into(),ready,bitmap,dip,pixel};
        true
    }
}

fn source(cache:&Path,src:&str)->Option<Vec<u8>> {
    if !src.starts_with("file:///"){return None}
    let path=url::Url::parse(src).ok()?.to_file_path().ok()?;
    let dir=cache.parent()?.join("img");
    if !path.parent()?.as_os_str().eq_ignore_ascii_case(dir.as_os_str()) ||
        !asset_cache::plain(&dir,true)||!asset_cache::plain(&path,false){return None}
    if !matches!(path.extension()?.to_str()?.to_ascii_lowercase().as_str(),"gif"|"apng"|"png"|"jpg"|"jpeg"|"webp"|"svg"){return None}
    const MAX:u64=12*1024*1024;
    let f=std::fs::File::open(path).ok()?;
    if f.metadata().ok()?.len()>MAX{return None}
    let mut bytes=Vec::new();
    f.take(MAX+1).read_to_end(&mut bytes).ok()?;
    (bytes.len()<=MAX as usize).then_some(bytes)
}

fn load(surface:&ID2D1RenderTarget,id:&str,src:&str,cache:&Path,size:u32,pixel:bool)->Option<ID2D1Bitmap>{
    let bytes=if src.is_empty(){builtin(id)?}else{source(cache,src)?};
    decode(surface,&bytes,src.is_empty(),size,pixel)
}
fn decode(surface:&ID2D1RenderTarget,bytes:&[u8],raw:bool,size:u32,pixel:bool)->Option<ID2D1Bitmap>{
    unsafe {
        if !raw && crate::sticker::safe_svg(bytes) {
            let viewport=D2D_SIZE_F{width:size as f32,height:size as f32};
            let dim=D2D_SIZE_U{width:size,height:size};
            let target=surface.CreateCompatibleRenderTarget(Some(&viewport),Some(&dim),None,D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE).ok()?;
            let dc:ID2D1DeviceContext5=target.cast().ok()?;
            let stream=windows::Win32::UI::Shell::SHCreateMemStream(Some(&bytes))?;
            let doc=dc.CreateSvgDocument(&stream,viewport).ok()?;
            target.BeginDraw();
            target.Clear(None);
            dc.DrawSvgDocument(&doc);
            target.EndDraw(None,None).ok()?;
            return target.GetBitmap().ok()
        }
        let wic:IWICImagingFactory=CoCreateInstance(&CLSID_WICImagingFactory,None,CLSCTX_INPROC_SERVER).ok()?;
        let image:IWICBitmapSource=if raw{
            wic.CreateBitmapFromMemory(24,24,&GUID_WICPixelFormat32bppPBGRA,96,&bytes).ok()?.cast().ok()?
        }else{
            let stream=wic.CreateStream().ok()?;
            stream.InitializeFromMemory(&bytes).ok()?;
            let decoder=wic.CreateDecoderFromStream(&stream,std::ptr::null(),WICDecodeMetadataCacheOnLoad).ok()?;
            decoder.GetFrame(0).ok()?.cast().ok()?
        };
        let (mut w,mut h)=(0,0);
        image.GetSize(&mut w,&mut h).ok()?;
        if w==0||h==0||w.checked_mul(h)?>32*1024*1024{return None}
        let ratio=size as f64/w.max(h) as f64;
        let fit=|v|((v as f64*ratio).round() as u32).max(1);
        let scaler=wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&image,fit(w),fit(h),if pixel{WICBitmapInterpolationModeNearestNeighbor}else{WICBitmapInterpolationModeFant}).ok()?;
        let conv=wic.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler,&GUID_WICPixelFormat32bppPBGRA,WICBitmapDitherTypeNone,None,0.,WICBitmapPaletteTypeCustom).ok()?;
        surface.CreateBitmapFromWicBitmap(&conv,None).ok()
    }
}

// 24x24 pixel grid matching assets/ui/sticker-art.js.
fn builtin(id:&str)->Option<Vec<u8>>{
    let mut pixels=vec![0u8;24*24*4];
    let mut fill=|c:u32,rects:&[[usize;4]]|{
        for &[l,t,r,b] in rects {
            for y in t..b { for x in l..r {
                let i=(y*24+x)*4;
                pixels[i..i+4].copy_from_slice(&(c|0xff000000).to_le_bytes());
            }}
        }
    };
    match id {
        "ghost"=>{
            fill(0x98f9f2,&[[3,9,21,19],[5,5,19,9],[8,3,16,5],[3,19,5,21],[6,19,9,21],[12,19,15,21],[18,19,21,21]]);
            fill(0x2d244e,&[[6,9,18,14]]);fill(0xed80fc,&[[8,10,10,13],[14,10,16,13]]);
        }
        "cat"=>{
            fill(0xfaf4e4,&[[5,2,8,7],[16,2,19,7],[5,5,19,7],[3,7,21,18],[6,18,18,21]]);
            fill(0x323743,&[[5,3,8,7],[5,7,11,12],[16,6,19,9]]);
            fill(0xffaaa9,&[[11,14,14,16]]);
            fill(0x303644,&[[7,12,9,14],[16,12,18,14],[3,15,7,16],[18,15,22,16]]);
        }
        "nyan"=>{
            fill(0xff6e87,&[[0,9,14,12]]);fill(0xffd768,&[[0,12,14,15]]);fill(0x65e9cc,&[[0,15,14,18]]);
            fill(0xedbc80,&[[7,6,18,18]]);fill(0xf195b0,&[[9,8,17,16]]);
            fill(0xbfc8df,&[[15,5,17,8],[20,5,22,8],[15,8,22,9],[15,9,24,16]]);
            fill(0,&[[17,11,18,13],[21,11,22,13]]);
        }
        "pudding"=>{
            fill(0xfff0bb,&[[2,18,22,21]]);
            fill(0xffcf69,&[[7,6,17,10],[5,10,19,15],[3,15,21,19]]);
            fill(0xb97141,&[[7,3,9,5],[15,3,17,5],[7,5,17,9],[11,9,13,11]]);
            fill(0x633c31,&[[7,12,9,14],[15,12,17,14],[11,15,13,16]]);
        }
        _=>return None
    }
    Some(pixels)
}

#[test]
fn sticker_grid_and_path_boundaries(){
    for id in ["cat","ghost","nyan","pudding"]{
        let bytes=builtin(id).unwrap();
        assert_eq!(bytes.len(),24*24*4);
        assert!(bytes.chunks_exact(4).any(|p|p[3]==255));
        assert_eq!(bytes[3],0);
    }
    assert!(builtin("none").is_none());
    for uri in ["https://example.org/test.png","file:///C:/other/photo.jpg","file://server/share/x.gif"] {
        assert!(source(Path::new(r"C:\profile\tmp"),uri).is_none());
    }
}

#[test]
fn sticker_wic_scale_and_reuse()->std::result::Result<(),Box<dyn std::error::Error>> {
    use windows::Win32::System::Com::{CoInitializeEx,CoUninitialize,COINIT_APARTMENTTHREADED};
    use serde_json::json;
    use crate::{native,island_native::window};
    unsafe{CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok()?;}
    struct Apartment;
    impl Drop for Apartment {fn drop(&mut self){unsafe{CoUninitialize()}}}
    let _com=Apartment;
    native::initialize();
    let win=window::render_window(native::rect(0,0,488,268))?;
    let mut gpu=Renderer::new(HWND(win.0),488,268,1.)?;
    let root=std::env::temp_dir().join(format!("xx-native-sticker-{:032x}",windows::core::GUID::new()?.to_u128()));
    std::fs::create_dir(&root)?;
    let cache=root.join("tmp");
    for id in ["cat","ghost","nyan","pudding"] {
        let s=json!({"sticker":id,"stickerGlobal":true,"stickerScale":125,"stickerPixelated":true});
        assert!(gpu.set_sticker(&s,&cache,1.));
        assert_eq!(unsafe{gpu.sticker.bitmap.as_ref().unwrap().GetPixelSize()}.width,30);
        assert!(!gpu.set_sticker(&s,&cache,1.));
    }
    let path=root.join("rect.png");
    {
        let mut png=png::Encoder::new(std::fs::File::create(&path)?,4,2);
        png.set_color(png::ColorType::Rgba);
        png.write_header()?.write_image_data(&[255;32])?;
    }
    let item=crate::sticker::import(&root,&path)?;
    let s=json!({"sticker":item["id"],"customStickers":[item],"style":"pixel","stickerScale":80});
    assert!(gpu.set_sticker(&s,&cache,1.));
    let dim=unsafe{gpu.sticker.bitmap.as_ref().unwrap().GetPixelSize()};
    assert_eq!((dim.width,dim.height),(19,10));
    assert!(gpu.art.is_none());
    assert!(gpu.set_sticker(&json!({"sticker":"none"}),&cache,1.));
    assert!(gpu.sticker.bitmap.is_none());
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
