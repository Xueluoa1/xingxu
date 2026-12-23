use windows::{core::{Interface,Result,Error},Win32::{
    Foundation::{HWND,E_FAIL},
    Graphics::{Direct3D::*,Direct3D11::*,Dxgi::{*,Common::*},
        Direct2D::{*,Common::*},DirectComposition::*},
}};
use std::{cell::RefCell,rc::{Weak,Rc}};

// All panes render on one UI thread. Last pane releases the device even if
// the process remains running. A removed device must never be handed out again.
pub struct Device {
    d3:ID3D11Device,
    d2:ID2D1Device,
}
impl std::ops::Deref for Device{
    type Target=ID3D11Device;
    fn deref(&self)->&Self::Target{&self.d3}
}
thread_local! {
    static DEVICE:RefCell<Weak<Device>>=const {RefCell::new(Weak::new())};
}
// Reclaim only unused driver allocations. Never instantiate a device just to trim it.
pub(crate) fn release_unused() {
    DEVICE.with(|slot| {
        let Some(device) = slot.borrow().upgrade() else { return };
        unsafe {
            device.d2.ClearResources(2000);
            if let Ok(dxgi) = device.d3.cast::<IDXGIDevice3>() {
                dxgi.Trim();
            }
        }
    });
}
pub fn device()->Result<Rc<Device>>{
    DEVICE.with(|slot|unsafe{
        if let Some(existing)=slot.borrow().upgrade(){
            if existing.GetDeviceRemovedReason().is_ok(){return Ok(existing)}
        }
        let mut device=None;
        D3D11CreateDevice(None,D3D_DRIVER_TYPE_HARDWARE,Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,Some(&[D3D_FEATURE_LEVEL_11_0]),D3D11_SDK_VERSION,
            Some(&mut device),None,None)?;
        let d3=device.ok_or_else(||Error::from_hresult(E_FAIL))?;
        let d2=D2D1CreateDevice(&d3.cast::<IDXGIDevice>()?,None)?;
        let device=Rc::new(Device{d3,d2});
        slot.replace(Rc::downgrade(&device));
        Ok(device)
    })
}
pub fn compose(device:&ID3D11Device,hwnd:HWND,width:u32,height:u32,buffers:u32)
    ->Result<(IDXGISwapChain1,IDCompositionDevice,IDCompositionTarget)>{
    unsafe{
        let dx:IDXGIDevice=device.cast()?;
        let factory:IDXGIFactory2=dx.GetAdapter()?.GetParent()?;
        let chain=factory.CreateSwapChainForComposition(device,&DXGI_SWAP_CHAIN_DESC1{
            Width:width,Height:height,Format:DXGI_FORMAT_B8G8R8A8_UNORM,SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},
            BufferUsage:DXGI_USAGE_RENDER_TARGET_OUTPUT,BufferCount:buffers,
            Scaling:DXGI_SCALING_STRETCH,SwapEffect:DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode:DXGI_ALPHA_MODE_PREMULTIPLIED,..Default::default()
        },None)?;
        let tree:IDCompositionDevice=DCompositionCreateDevice(&dx)?;
        let root=tree.CreateVisual()?;
        root.SetContent(&chain)?;
        let comp=tree.CreateTargetForHwnd(hwnd,true)?;
        comp.SetRoot(&root)?;
        tree.Commit()?;
        Ok((chain,tree,comp))
    }
}
pub fn surface(device:&Device,texture:&IDXGISurface,scale:f32)->Result<ID2D1RenderTarget>{
    unsafe{
        let dc=device.d2.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let target=dc.CreateBitmapFromDxgiSurface(texture,Some(&D2D1_BITMAP_PROPERTIES1{
            pixelFormat:D2D1_PIXEL_FORMAT{format:DXGI_FORMAT_B8G8R8A8_UNORM,alphaMode:D2D1_ALPHA_MODE_PREMULTIPLIED},
            dpiX:96.*scale,dpiY:96.*scale,
            bitmapOptions:D2D1_BITMAP_OPTIONS_TARGET|D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        }))?;
        dc.SetTarget(&target);
        dc.SetDpi(96.*scale,96.*scale);
        let surface:ID2D1RenderTarget=dc.cast()?;
        surface.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok(surface)
    }
}
