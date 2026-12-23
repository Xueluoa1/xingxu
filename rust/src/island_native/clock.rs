//! Pacing for the native island UI thread. No periodic timer is installed.
use std::{ptr::null,time::{Duration,Instant}};
use windows_sys::Win32::{
    System::Threading::{CreateWaitableTimerExW,SetWaitableTimer,CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_ALL_ACCESS},
    Foundation::{CloseHandle,FreeLibrary,HANDLE,HMODULE,WAIT_OBJECT_0},
    Graphics::Dwm::DwmFlush,
    System::LibraryLoader::{GetProcAddress,LoadLibraryExW,LOAD_LIBRARY_SEARCH_SYSTEM32},
    UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx,MWMO_INPUTAVAILABLE,QS_ALLINPUT},
};

type WaitClock=unsafe extern "system" fn(u32,*const HANDLE,u32)->u32;

pub struct Compositor {
    library: HMODULE,
    wait: Option<WaitClock>,
}

impl Compositor {
    pub fn new()->Self {
        // Static linkage to the Windows 11 export would break Win10 startup.
        let library=unsafe{LoadLibraryExW(windows_sys::w!("dcomp.dll"),std::ptr::null_mut(),LOAD_LIBRARY_SEARCH_SYSTEM32)};
        let wait=if library.is_null(){None}else{
            // SAFETY: signature matches the Windows SDK. The library remains
            // loaded until Drop, and the pointer never leaves this instance.
            unsafe { GetProcAddress(library,c"DCompositionWaitForCompositorClock".as_ptr().cast())
                .map(|p|std::mem::transmute::<unsafe extern "system" fn()->isize,WaitClock>(p)) }
        };
        Self{library,wait}
    }
    fn vsync(&mut self)->Result<(), &'static str>{
        if let Some(wait)=self.wait{
            if unsafe{wait(0,null(),100)}==WAIT_OBJECT_0 {return Ok(());}
            self.wait=None;
        }
        if unsafe{DwmFlush()}<0 {return Err("DwmFlush failed");}
        Ok(())
    }
}

impl Drop for Compositor {
    fn drop(&mut self){
        if !self.library.is_null(){unsafe{FreeLibrary(self.library);}}
    }
}

#[derive(Debug,PartialEq,Eq)]
pub enum Wake { Messages, Frame, Skip }

pub struct Clock {
    minimum: Duration,
    period:Duration,
    timer:HANDLE,
    last: Option<Duration>,
    epoch: Instant,
}
impl Clock {
    // The host supplies Display.hz for the selected screen on display changes.
    pub fn new(display_hz:u32,cap:Option<u64>)->Self {
        let mut clock=Self{timer:std::ptr::null_mut(),period:Duration::ZERO,minimum:Duration::ZERO,last:None,epoch:Instant::now()};
        clock.configure(display_hz,cap);
        clock
    }
    pub fn configure(&mut self,display_hz:u32,cap:Option<u64>){
        self.period=Duration::from_nanos(1_000_000_000/u64::from(display_hz.max(1)));
        self.minimum=match cap{
            Some(hz @ (30|60|120|165)) if (display_hz<=1 || hz<u64::from(display_hz)) =>
                Duration::from_micros(1_000_000/hz),
            _=>Duration::ZERO,
        };
        if !self.minimum.is_zero() && self.timer.is_null(){
            self.timer=unsafe{CreateWaitableTimerExW(null(),null(),CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_ALL_ACCESS)};
        }
    }

    fn due(&self,now:Duration)->bool{
        self.last.is_none_or(|t|now.saturating_sub(t)>=self.minimum)
    }

    // Only successful Present calls advance the deadline.
    pub fn presented(&mut self,started:Instant){self.last=Some(started.saturating_duration_since(self.epoch));}

    pub fn wait(&self,active:bool,source:&mut Compositor)->Result<Wake,&'static str>{
        self.wait_with(active,||source.vsync())
    }

    fn wait_with(&self,active:bool,vsync:impl FnOnce()->Result<(),&'static str>)->Result<Wake,&'static str>{
        // Return to the caller for message dispatch before another vsync.
        // Producers signal state changes with PostMessage, including shutdown.
        let result=unsafe{MsgWaitForMultipleObjectsEx(0,null(),if active{0}else{u32::MAX},QS_ALLINPUT,MWMO_INPUTAVAILABLE)};
        match result{
            WAIT_OBJECT_0=>return Ok(Wake::Messages),
            windows_sys::Win32::Foundation::WAIT_TIMEOUT if active=>{},
            _=>return Err("message wait failed"),
        }
        vsync()?;
        let now=self.epoch.elapsed();
        if self.due(now){return Ok(Wake::Frame)}
        // With e.g. 120 Hz on 165 Hz the next whole vblank would be late.
        // Wait out just the fractional part, with no spinning or periodic timer.
        if let Some(last)=self.last{
            let left=(last+self.minimum).saturating_sub(now);
            if left<=self.period && !self.timer.is_null(){
                let due=-(left.as_nanos().div_ceil(100) as i64);
                unsafe{
                    if SetWaitableTimer(self.timer,&due,0,None,null(),0)!=0{
                        match MsgWaitForMultipleObjectsEx(1,&self.timer,100,QS_ALLINPUT,MWMO_INPUTAVAILABLE){
                            WAIT_OBJECT_0 if self.due(self.epoch.elapsed())=>return Ok(Wake::Frame),
                            1=>return Ok(Wake::Messages),
                            _=>{}
                        }
                    }
                }
            }
        }
        Ok(Wake::Skip)
    }
}

impl Drop for Clock {
    fn drop(&mut self){
        if !self.timer.is_null(){unsafe{CloseHandle(self.timer);}}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use windows_sys::Win32::{System::Threading::GetCurrentThreadId,UI::WindowsAndMessaging::*};

    #[test]
    fn exact_caps_and_auto_follow_display(){
        let mut clock=Clock::new(240,None);
        clock.last=Some(Duration::ZERO);
        assert!(clock.due(Duration::from_micros(4166)));
        for hz in [30,60,120,165]{
            clock.configure(240,Some(hz));
            let boundary=1_000_000/hz;
            assert!(!clock.due(Duration::from_micros(boundary-1)));
            assert!(clock.due(Duration::from_micros(boundary)));
            clock.configure(60,Some(165));
            assert_eq!(clock.minimum,Duration::ZERO);
        }
        clock.configure(165,Some(30));
        clock.configure(165,None);
        assert_eq!(clock.minimum,Duration::ZERO);
    }

    #[test]
    fn idle_wait_wakes_only_for_messages(){
        let clock=Clock::new(165,None);
        let mut msg:MSG=unsafe{std::mem::zeroed()};
        unsafe{PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_NOREMOVE);}
        let tid=unsafe{GetCurrentThreadId()};
        let delay=if std::env::var_os("XINGXU_TEST_IDLE_MINUTE").is_some(){Duration::from_secs(60)}else{Duration::from_millis(30)};
        let start=Instant::now();
        let sender=std::thread::spawn(move||{
            std::thread::sleep(delay);
            unsafe{PostThreadMessageW(tid,WM_APP+244,0,0)}
        });
        let wake=clock.wait_with(false,||panic!("idle clock requested vsync"));
        let elapsed=start.elapsed();
        assert_eq!(sender.join().ok(),Some(1));
        assert_eq!(wake,Ok(Wake::Messages));
        assert!(elapsed>=delay);
        assert_ne!(unsafe{PeekMessageW(&mut msg,std::ptr::null_mut(),WM_APP+244,WM_APP+244,PM_REMOVE)},0);
        assert!(clock.last.is_none());
    }

    #[test]
    fn desktop_compositor_and_legacy_fallback(){
        let mut source=Compositor::new();
        assert!(source.vsync().is_ok());
        source.wait=None;
        assert!(source.vsync().is_ok());
    }
}
