use std::{sync::{atomic::{AtomicBool,AtomicU64,Ordering::*}, Arc},thread,time::{Duration,Instant}};
use windows::Win32::{Media::Audio::*, System::Com::*};

#[derive(Default)]
struct Slot { #[cfg(test)] ready:AtomicBool, bars:AtomicU64, stop:AtomicBool }
pub struct Spectrum { slot:Arc<Slot>, thread:thread::JoinHandle<()> }
impl Drop for Spectrum {
    fn drop(&mut self){
        self.slot.stop.store(true,Release);
        self.thread.thread().unpark();
    }
}
impl Spectrum {
    pub fn start()->Option<Self>{
        let slot=Arc::new(Slot::default());
        let data=slot.clone();
        let tid=unsafe{windows_sys::Win32::System::Threading::GetCurrentThreadId()};
        let thread=thread::Builder::new().name("island-loopback".into()).spawn(move||{
            unsafe{
                if CoInitializeEx(None,COINIT_MULTITHREADED).is_err(){return}
                let mut delay=Duration::from_millis(500);
                while !data.stop.load(Acquire){
                    let started=Instant::now();
                    let _=capture(&data,tid);
                    if data.stop.load(Acquire){break}
                    data.publish(tid,[0.;5]);
                    if started.elapsed()>=Duration::from_secs(5){delay=Duration::from_millis(500);}
                    thread::park_timeout(delay);
                    delay=(delay*2).min(Duration::from_secs(8));
                }
                CoUninitialize();
            }
        }).ok()?;
        Some(Self{thread,slot})
    }
    pub fn bars(&self)->u64{self.slot.bars.load(Acquire)}
}
impl Slot {
    fn publish(&self,tid:u32,bands:[f32;5]){
        let mut bytes=[0;8];
        for (out,v) in bytes.iter_mut().zip(bands){*out=(v*64.).round() as u8;}
        let bits=u64::from_le_bytes(bytes);
        if self.bars.swap(bits,AcqRel)!=bits && !self.stop.load(Acquire){
            unsafe{windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(tid,crate::native::WAKE,0,0);}
        }
    }
}
// Five octave-spaced bands from differences between adjacent low-pass outputs.
// Retain only filter state and peaks; no PCM leaves the capture callback.
struct Filter { alpha:[f32;4], low:[f32;4], peak:[f32;5], level:[f32;5] }
impl Filter {
    fn new(rate:u32)->Self{
        Self{alpha:[120.,430.,1500.,5200.].map(|f|1.-(-std::f32::consts::TAU*f/rate as f32).exp()),low:[0.;4],peak:[0.;5],level:[0.;5]}
    }
    fn push(&mut self,x:f32){
        let mut prev=0.;
        for i in 0..4{
            self.low[i]+=self.alpha[i]*(x-self.low[i]);
            self.peak[i]=self.peak[i].max((self.low[i]-prev).abs());
            prev=self.low[i];
        }
        self.peak[4]=self.peak[4].max((x-prev).abs());
    }
    fn finish(&mut self)->[f32;5]{
        for i in 0..5{
            let target=(self.peak[i]*(2.+i as f32)).min(1.).sqrt();
            self.level[i]+=(target-self.level[i])*if target>self.level[i]{0.72}else{0.24};
        }
        self.peak=[0.;5];
        self.level
    }
}
unsafe fn capture(data:&Slot,tid:u32)->windows::core::Result<()>{
    let devices:IMMDeviceEnumerator=CoCreateInstance(&MMDeviceEnumerator,None,CLSCTX_ALL)?;
    let client:IAudioClient=devices.GetDefaultAudioEndpoint(eRender,eMultimedia)?.Activate(CLSCTX_ALL,None)?;
    let fmt=client.GetMixFormat()?;
    let f=*fmt;
    let float=f.wFormatTag==3 || (f.wFormatTag==0xfffe && f.cbSize>=22 &&
        {(*fmt.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat}==windows::core::GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71));
    let init=client.Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_LOOPBACK,1_000_000,0,fmt,None);
    CoTaskMemFree(Some(fmt.cast()));
    init?;
    if !float||f.wBitsPerSample!=32||f.nChannels==0||usize::from(f.nBlockAlign)!=4*usize::from(f.nChannels)||f.nSamplesPerSec==0||data.stop.load(Acquire){return Ok(())}
    let packets:IAudioCaptureClient=client.GetService()?;
    let mut filter=Filter::new(f.nSamplesPerSec);
    client.Start()?;
    #[cfg(test)] data.ready.store(true,Release);
    while !data.stop.load(Acquire){
        while !data.stop.load(Acquire)&&packets.GetNextPacketSize()?>0{
            let (mut pcm,mut frames,mut flags)=(std::ptr::null_mut(),0,0);
            packets.GetBuffer(&mut pcm,&mut frames,&mut flags,None,None)?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32==0&&!pcm.is_null(){
                let stride=usize::from(f.nChannels);
                let samples=std::slice::from_raw_parts(pcm.cast::<f32>(),frames as usize*stride);
                for frame in samples.chunks_exact(stride){filter.push((frame[0]+frame[1%stride])*0.5);}
            }
            packets.ReleaseBuffer(frames)?;
        }
        data.publish(tid,filter.finish());
        thread::park_timeout(Duration::from_millis(32));
    }
    client.Stop()
}
#[test]
#[ignore="requires active Windows render endpoint"]
fn live_loopback_stop(){
    let capture=Spectrum::start().unwrap();
    let now=Instant::now();
    while !capture.slot.ready.load(Acquire) && now.elapsed()<Duration::from_secs(3){thread::sleep(Duration::from_millis(5));}
    assert!(capture.slot.ready.load(Acquire),"cannot open WASAPI");
    thread::sleep(Duration::from_millis(150));
    let worker=capture.thread.thread().clone();
    let slot=Arc::clone(&capture.slot);
    let start=Instant::now();
    drop(capture);
    while Arc::strong_count(&slot)>1 && start.elapsed()<Duration::from_secs(1){thread::sleep(Duration::from_millis(1));}
    println!("loopback {:?} stopped in {:?}",worker.id(),start.elapsed());
    assert_eq!(Arc::strong_count(&slot),1);
    assert!(start.elapsed()<Duration::from_millis(200));
}
#[test]
fn bands_follow_pitch_and_decay(){
    for (freq,index) in [(48.,0),(12000.,4)]{
        let mut f=Filter::new(48000);
        for i in 0..2048 {f.push(0.05*(i as f32*freq*std::f32::consts::TAU/48000.).sin());}
        let a=f.finish();
        assert!(a[index]>a[4-index] && a[index]>f.finish()[index]);
    }
}
