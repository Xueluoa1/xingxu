//! The GPU objects and premultiplied content surface live on the UI thread.
use super::layout::Scene;
#[path="paint.rs"]
mod paint;
#[path="stickers.rs"]
mod stickers;
pub use paint::View;
use windows::{core::{w,Interface,Result,Error},Win32::{
    Foundation::{HWND,E_FAIL},
    Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{*,Common::*},
        Direct2D::{*,Common::*},DirectWrite::*,DirectComposition::*},
}};
use std::mem::size_of;
#[cfg(any(test,not(baked_shader)))]
use std::slice;
#[cfg(not(baked_shader))]
use windows::{core::{s,PCSTR},Win32::Graphics::Direct3D::Fxc::*};

type Labels=Vec<(String,[u16;4],IDWriteTextLayout)>;
pub struct Renderer {
    _device:std::rc::Rc<super::gpu::Device>,
    _target:IDCompositionTarget,
    _tree:IDCompositionDevice,
    chain:IDXGISwapChain1,
    context:ID3D11DeviceContext,
    constants:ID3D11Buffer,
    target:ID3D11RenderTargetView,
    content:ID3D11ShaderResourceView,
    surface:ID2D1RenderTarget,
    brush:ID2D1SolidColorBrush,
    factory:IDWriteFactory,
    format:IDWriteTextFormat,
    labels:Labels,
    alternate:Labels,
    expanded:bool,
    transient:bool,
    width:u32,
    sticker:stickers::Cache,agents:[stickers::Cache;3],
    pub progress:Option<f32>,
    art_key:String,
    art:Option<(ID2D1Bitmap,[f32;3])>,
    pub frames:u64,
}
fn need<T>(v:Option<T>)->Result<T>{v.ok_or_else(||Error::from_hresult(E_FAIL))}
#[cfg(not(baked_shader))]
unsafe fn shader(entry:PCSTR,model:PCSTR)->Result<ID3DBlob>{
    let src=include_bytes!("sdf_shader.hlsl");
    let (mut blob,mut errors)=(None,None);
    if let Err(e)=D3DCompile(src.as_ptr().cast(),src.len(),PCSTR::null(),None,None,entry,model,
        D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&mut blob,Some(&mut errors)){
        if let Some(msg)=errors{
            let bytes=slice::from_raw_parts(msg.GetBufferPointer().cast::<u8>(),msg.GetBufferSize());
            return Err(Error::new(e.code(),String::from_utf8_lossy(bytes)));
        }
        return Err(e)
    }
    need(blob)
}
#[cfg(not(baked_shader))]
unsafe fn bytes(blob:&ID3DBlob)->&[u8]{
    slice::from_raw_parts(blob.GetBufferPointer().cast(),blob.GetBufferSize())
}

impl Renderer{
    pub fn new(hwnd:HWND,width:u32,height:u32,scale:f32)->Result<Self>{
        if width==0||height==0||width>4096||height>4096{return Err(Error::from_hresult(E_FAIL))}
        unsafe{
            let device=super::gpu::device()?;
            let context=device.GetImmediateContext()?;
            let format=DXGI_FORMAT_B8G8R8A8_UNORM;
            let sample=DXGI_SAMPLE_DESC{Count:1,Quality:0};
            let (chain,tree,comp)=super::gpu::compose(&device,hwnd,width,height,3)?;
            let back:ID3D11Texture2D=chain.GetBuffer(0)?;
            let mut target=None;
            device.CreateRenderTargetView(&back,None,Some(&mut target))?;
            let mut tex=None;
            device.CreateTexture2D(&D3D11_TEXTURE2D_DESC{
                Width:width,Height:height,MipLevels:1,ArraySize:1,Format:format,SampleDesc:sample,
                BindFlags:(D3D11_BIND_RENDER_TARGET.0|D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            },None,Some(&mut tex))?;
            let tex=need(tex)?;
            let mut content=None;
            device.CreateShaderResourceView(&tex,None,Some(&mut content))?;
            let surface=super::gpu::surface(&device,&tex.cast::<IDXGISurface>()?,scale)?;
            let brush=surface.CreateSolidColorBrush(&D2D1_COLOR_F{r:1.,g:1.,b:1.,a:1.},None)?;
            let write:IDWriteFactory=DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font=write.CreateTextFormat(w!("Microsoft YaHei UI"),None,DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,13.,w!("zh-CN"))?;
            font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let (mut vs,mut ps,mut constants)=(None,None,None);
            #[cfg(baked_shader)] {
                device.CreateVertexShader(include_bytes!(concat!(env!("OUT_DIR"),"/vs.cso")),None,Some(&mut vs))?;
                device.CreatePixelShader(include_bytes!(concat!(env!("OUT_DIR"),"/ps.cso")),None,Some(&mut ps))?;
            }
            #[cfg(not(baked_shader))]
            device.CreateVertexShader(bytes(&shader(s!("vs"),s!("vs_5_0"))?),None,Some(&mut vs))?;
            #[cfg(not(baked_shader))]
            device.CreatePixelShader(bytes(&shader(s!("ps"),s!("ps_5_0"))?),None,Some(&mut ps))?;
            device.CreateBuffer(&D3D11_BUFFER_DESC{ByteWidth:size_of::<Scene>() as u32,
                BindFlags:D3D11_BIND_CONSTANT_BUFFER.0 as u32,..Default::default()},None,Some(&mut constants))?;
            context.VSSetShader(&need(vs)?,None);
            context.PSSetShader(&need(ps)?,None);
            context.PSSetConstantBuffers(0,Some(std::slice::from_ref(&constants)));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT{Width:width as f32,Height:height as f32,MaxDepth:1.,..Default::default()}]));
            Ok(Self{_device:device,_target:comp,_tree:tree,chain,context,constants:need(constants)?,target:need(target)?,
                content:need(content)?,surface,brush,factory:write,format:font,labels:Vec::new(),alternate:Vec::new(),expanded:false,transient:false,width,agents:Default::default(),sticker:Default::default(),progress:None,art_key:String::new(),art:None,frames:0})
        }
    }

    // Repaint only on changes to the snapshot. Layouts survive frame submits.
    pub fn set_art(&mut self,dir:&std::path::Path,path:&str,key:&str)->Option<[f32;3]>{
        if self.art_key!=key{
            self.art_key=key.into();
            let file=std::path::Path::new(path);
            self.art=if let Some(encoded)=key.strip_prefix("data:image/jpeg;base64,").filter(|s|s.len()<=512*1024){
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.decode(encoded).ok().and_then(|b|art_bytes(&self.surface,&b))
            }else if !key.is_empty()&&file.parent()==Some(dir)&&matches!(file.file_name()?.to_str()?,"cover0.img"|"cover1.img"){
                artwork(&self.surface,file)
            }else{None};
        }
        self.art.as_ref().map(|v|v.1)
    }
    pub fn discard_alternate(&mut self){
        if self.alternate.capacity()!=0 {self.alternate=Vec::new();}
    }
    pub fn draw(&self,scene:&Scene){
        unsafe{
            self.context.UpdateSubresource(&self.constants,0,None,(scene as *const Scene).cast(),0,0);
            self.context.OMSetRenderTargets(Some(&[Some(self.target.clone())]),None);
            self.context.PSSetShaderResources(0,Some(&[Some(self.content.clone())]));
            self.context.Draw(3,0);
        }
    }
    pub fn present(&mut self)->Result<bool>{
        // DComposition already paces every animation frame. Allow a newer
        // flip to replace an unconsumed one instead of queueing stale poses.
        let status=unsafe{self.chain.Present(0,DXGI_PRESENT_DO_NOT_WAIT)};
        if status==DXGI_ERROR_WAS_STILL_DRAWING{return Ok(false)}
        status.ok()?;
        self.frames+=1;
        Ok(true)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{native,island_native::{layout::Geometry,window}};
    // Optional contact sheet from the real swap chain. Only synthetic data.
    #[test]
    fn card_readback()->std::result::Result<(),Box<dyn std::error::Error>>{
        let Some(path)=std::env::var_os("XINGXU_CARD_PREVIEW") else{return Ok(())};
        native::initialize();
        let win=window::render_window(native::rect(0,0,488,268))?;
        let mut gpu=Renderer::new(HWND(win.0),488,268,1.)?;
        gpu.set_sticker(&serde_json::json!({"sticker":"ghost","stickerGlobal":true}),std::path::Path::new(""),1.);
        let g=Geometry{cx:244.,scale:1.,top:16.,notch:false,fusion:1.,tint:[0.009,0.011,0.021,0.991]};
        let quota=std::env::var_os("XINGXU_QUOTA_PREVIEW").is_some();
        let devices=std::env::var_os("XINGXU_BATTERY_PREVIEW").is_some();
        let mut rgb=vec![0u8;976*720*3];
        unsafe{
            let device=gpu.context.GetDevice()?;
            let mut staging=None;
            device.CreateTexture2D(&D3D11_TEXTURE2D_DESC{Width:488,Height:268,MipLevels:1,ArraySize:1,
                Format:DXGI_FORMAT_B8G8R8A8_UNORM,SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},
                Usage:D3D11_USAGE_STAGING,CPUAccessFlags:D3D11_CPU_ACCESS_READ.0 as u32,..Default::default()},None,Some(&mut staging))?;
            let staging=need(staging)?;
            for (idx,page) in [None,Some(1),Some(0),Some(3),Some(2),Some(4)].into_iter().enumerate(){
                let battery="无线鼠标   86%";
                let lines=match page{
                    None=>vec!["156 KB/s","12%","47%"],
                    Some(0)=>vec!["夏日来信   ·   星叙",battery,"风从海岸吹过来","暂停"],
                    Some(1)=>vec!["系统监测",battery,"12%","47%","156 KB/s","12 KB/s"],
                    Some(2)=>vec!["144 FPS   星空漫游",battery,"144","165"],
                    Some(3)=>vec!["北京  18°  多云  ·  体感 17°",battery,"13°   /   21°","","",
                        "04/21 一\n☁\n13/21°\n20%","04/22 二\n☀\n15/23°\n0%","04/23 三\n☂\n12/18°\n80%",
                        "04/24 四\n☁\n14/20°\n20%","04/25 五\n☀\n15/24°\n0%","04/26 六\n☀\n17/25°\n0%","04/27 日\n☁\n15/23°\n20%"],
                    _=>vec!["专注计时",battery,"24:38","暂停"]
                }.into_iter().map(String::from).collect::<Vec<_>>();
                let (page,lines)=if quota {
                    gpu.load_agents(1.);
                    assert!(gpu.agents.iter().all(|a|a.bitmap.is_some()));
                    let mut sample=["Codex","codex","82","46","反重力 · Gemini","antigravity","83.7","32.8","反重力 · Claude / GPT","antigravity","100","100"].map(String::from).to_vec();
                    if idx<2{sample.truncate(4);}
                    if idx==5{sample=["WorkBuddy","workbuddy","1080 积分","","Kiro · 每月","summary","剩余 42%","","DeepSeek · API","api","¥16.50","","Cursor · 每周","summary","剩余 30%",""].map(String::from).to_vec();}
                    ((idx%2==1).then_some(7),sample)
                }else{(page,lines)};
                let mut view=View{page,mode:if quota{9}else{1},weather:"week",..Default::default()};
                if devices {
                    use serde_json::json;
                    let rows=match idx{
                        0|5=>json!([{"type":"mouse","pct":70},{"type":"headset","pct":70},{"type":"gamepad","pct":50}]),
                        1=>json!([{"type":"mouse","pct":56,"stale":true},{"type":"headset","pct":100}]),
                        2=>json!([{"type":"mouse","pct":0}]),
                        3=>json!([{"type":"keyboard","pct":100},{"type":"device","pct":19},{"type":"headset","pct":2,"charging":true}]),
                        _=>json!([{"type":"mouse","pct":100,"stale":true},{"type":"headset","pct":100},{"type":"gamepad","pct":100}])
                    };
                    view.batteries=crate::island_native::cards::battery_strip(&json!({"devices":rows}));
                    view.mode=4;
                    view.page=None;
                    if idx==5{view.side_x=Some(244.);}
                }
                gpu.progress=Some(0.37);
                let side=view.side_x.is_some();
                let top=if side{48.}else{16.};
                let mut scene=if side{Geometry{top:202.,..g}.side_scene(120.,false,0.,0.)}
                    else{g.scene(if view.page.is_some(){1.}else{0.},0.)};
                // Match the collapsed side panel in frame.rs, including rows below y=40.
                if side && view.page.is_none(){scene.panel[2]=-1.;}
                scene.panel[3]=top;
                let page=view.page;
                if page==Some(3){scene.panel[0]=1.;scene.weather=[0.63,1.,0.,0.];}
                gpu.text(&lines,1.,top,view)?;
                gpu.draw(&scene);
                gpu.context.OMSetRenderTargets(None,None);
                let back:ID3D11Texture2D=gpu.chain.GetBuffer(0)?;
                gpu.context.CopyResource(&staging,&back);
                let mut map=D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context.Map(&staging,0,D3D11_MAP_READ,0,Some(&mut map))?;
                for y in 0usize..240{
                    let sy=if page.is_none()&&!side{y.saturating_sub(84)}else{y};
                    let row=slice::from_raw_parts(map.pData.cast::<u8>().add(sy*map.RowPitch as usize),488*4);
                    for x in 0..488{
                        let start=((idx/2*240+y)*976+idx%2*488+x)*3;
                        for (k,bg) in [208u16,218,236].into_iter().enumerate(){
                            rgb[start+k]=(row[4*x+2-k] as u16+bg*(255-row[4*x+3] as u16)/255).min(255) as u8;
                        }
                    }
                }
                gpu.context.Unmap(&staging,0);
                if devices && side {
                    for center in [72,104,136] {
                        let visible=(center-9..center+9).any(|y|{
                            let start=((idx/2*240+y)*976+idx%2*488+209)*3;
                            rgb[start..start+70*3].chunks_exact(3).any(|pixel|pixel[1]>165 && pixel[0]<110)
                        });
                        assert!(visible,"missing device icon in side row at y={center}");
                    }
                }
            }
        }
        let (width,height)=if quota{
            (976,720)
        }else{(976,720)};
        let mut encoder=png::Encoder::new(std::fs::File::create(path)?,width,height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&rgb)?;
        Ok(())
    }
    #[test]
    fn gpu_contour_matches_input()->std::result::Result<(),Box<dyn std::error::Error>>{
        native::initialize();
        let rect=native::rect(0,0,488,268);
        let win=window::render_window(rect)?;
        let input=native::Window::new("island","星叙测试",rect)?;
        let mut mask=window::Mask::new(input.0,488,268)?;
        let mut gpu=Renderer::new(HWND(win.0),488,268,1.)?;
        let g=Geometry{cx:244.,scale:1.,top:0.,notch:true,fusion:1.,tint:[0.03,0.03,0.05,0.92]};
        gpu.text(&["星叙  ·  GPU".into()],1.,0.,View::default())?;
        unsafe{
            let device=gpu.context.GetDevice()?;
            let mut staging=None;
            device.CreateTexture2D(&D3D11_TEXTURE2D_DESC{Width:488,Height:268,MipLevels:1,ArraySize:1,
                Format:DXGI_FORMAT_B8G8R8A8_UNORM,SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},
                Usage:D3D11_USAGE_STAGING,CPUAccessFlags:D3D11_CPU_ACCESS_READ.0 as u32,..Default::default()},None,Some(&mut staging))?;
            let staging=need(staging)?;
            let mut resting=vec![0u8;488*268*4];
            for (e,n) in [(0.,0.),(0.00001,0.),(0.45,0.),(1.,0.),(1.03,0.),(0.,1.),(0.,0.00001)]{
                let scene=g.scene(e,n);
                mask.apply(input.0,&scene)?;
                gpu.draw(&scene);
                gpu.context.OMSetRenderTargets(None,None);
                let back:ID3D11Texture2D=gpu.chain.GetBuffer(0)?;
                gpu.context.CopyResource(&staging,&back);
                let mut map=D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context.Map(&staging,0,D3D11_MAP_READ,0,Some(&mut map))?;
                let mut bright=0;
                let mut mismatches=0;
                let mut peak=0;
                for y in 0..268{
                    let row=slice::from_raw_parts(map.pData.cast::<u8>().add(y*map.RowPitch as usize),488*4);
                    let baseline=&mut resting[y*488*4..(y+1)*488*4];
                    if e==0. && n==0. {baseline.copy_from_slice(row);}
                    else if e+n<0.0001{
                        for (a,b) in baseline.iter().zip(row){peak=peak.max(a.abs_diff(*b));}
                    }
                    for x in 0..488{
                        let d=scene.distance(x as f32+0.5,y as f32+0.5);
                        let a=row[x*4+3];
                        if (d < -0.6 && a<220)||(d>0.6 && a>120){mismatches+=1;}
                        if row[x*4+2]>195{bright+=1;}
                    }
                }
                gpu.context.Unmap(&staging,0);
                assert!(peak<=2,"GPU rim discontinuity at e={e}, n={n}: {peak}/255");
                assert_eq!(mismatches,0);
                assert!(bright>10,"DirectWrite text missing");
                assert!(gpu.present()?);
            }
        }
        assert_eq!(gpu.frames,7);
        Ok(())
    }
}

// Only decode a local cache slot created by the media worker. Limit compressed
// and decoded sizes before asking WIC to scale into the small GPU resource.
fn artwork(surface:&ID2D1RenderTarget,path:&std::path::Path)->Option<(ID2D1Bitmap,[f32;3])>{
    use std::io::Read;
    use std::os::windows::fs::MetadataExt;
    let meta=path.symlink_metadata().ok()?;
    if !meta.is_file()||meta.file_attributes()&0x400!=0||meta.len()>12*1024*1024{return None}
    let mut bytes=Vec::new();
    std::fs::File::open(path).ok()?.take(12*1024*1024).read_to_end(&mut bytes).ok()?;
    art_bytes(surface,&bytes)
}
fn art_bytes(surface:&ID2D1RenderTarget,bytes:&[u8])->Option<(ID2D1Bitmap,[f32;3])>{
    use windows::Win32::{Graphics::Imaging::*,System::Com::{CoCreateInstance,CLSCTX_INPROC_SERVER}};
    unsafe{
        let factory:IWICImagingFactory=CoCreateInstance(&CLSID_WICImagingFactory,None,CLSCTX_INPROC_SERVER).ok()?;
        let stream=factory.CreateStream().ok()?;
        stream.InitializeFromMemory(&bytes).ok()?;
        let dec=factory.CreateDecoderFromStream(&stream,std::ptr::null(),WICDecodeMetadataCacheOnLoad).ok()?;
        let frame=dec.GetFrame(0).ok()?;
        let (mut w,mut h)=(0,0);
        frame.GetSize(&mut w,&mut h).ok()?;
        if w==0||h==0||w.checked_mul(h)?>32*1024*1024{return None}
        let scaler=factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame,80,80,WICBitmapInterpolationModeFant).ok()?;
        let conv=factory.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler,&GUID_WICPixelFormat32bppPBGRA,WICBitmapDitherTypeNone,None,0.,WICBitmapPaletteTypeCustom).ok()?;
        let mut buf=[0u8;80*80*4];
        conv.CopyPixels(std::ptr::null(),320,&mut buf).ok()?;
        // Quantize the thumbnail once. A dominant cluster preserves the cover hue
        // even for artwork with complementary highlights and dark borders.
        let mut bins=[[0u32;4];64];
        for p in buf.chunks_exact(4){
            if p[3]<128 {continue;}
            let index=(p[2]>>6)*16+(p[1]>>6)*4+(p[0]>>6);
            let bin=&mut bins[index as usize];
            bin[0]+=1;
            for (sum,channel) in bin[1..].iter_mut().zip([p[2],p[1],p[0]]){*sum+=channel as u32;}
        }
        let &[count,r,g,b]=bins.iter().max_by_key(|bin|bin[0])?;
        let bitmap=surface.CreateBitmapFromWicBitmap(&conv,None).ok()?;
        Some((bitmap,[r,g,b].map(|n|n as f32/(count.max(1) as f32*255.))))
    }
}
