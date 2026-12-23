use super::*;
use std::{cell::Cell,mem::{size_of,zeroed},sync::atomic::AtomicBool};
use windows::{ApplicationModel::DataTransfer::Clipboard,Win32::{System::Com::*,UI::Accessibility::*}};
use windows_sys::Win32::System::{DataExchange::*,Memory::*,LibraryLoader::GetModuleHandleW};

thread_local!{
 static DOWN:Cell<Option<(i32,i32)>>=const{Cell::new(None)};
 static TARGET:Cell<u32>=const{Cell::new(0)};
}
// Keep the hook thread free of remote COM, networking and clipboard I/O.
unsafe extern "system" fn mouse(code:i32,wp:WPARAM,lp:LPARAM)->LRESULT{
 if code>=0&&matches!(wp as u32,WM_LBUTTONDOWN|WM_LBUTTONUP){
 let p=&*(lp as *const MSLLHOOKSTRUCT);
 if p.flags&LLMHF_INJECTED==0{
 let POINT{x,y}=p.pt;
 if wp as u32==WM_LBUTTONDOWN{DOWN.set(Some((x,y)))}
 else if DOWN.take().is_some_and(|(a,b)|a.abs_diff(x)>=6||b.abs_diff(y)>=6){
 PostThreadMessageW(TARGET.get(),SELECT,0,GetForegroundWindow() as isize);
 }
 }
 }
 CallNextHookEx(null_mut(),code,wp,lp)
}
pub(super) fn hook(ctx:&Context){
 let stop=ctx.stop.clone();
 let id=unsafe{GetCurrentThreadId()};
 let _=std::thread::Builder::new().name("translation-selection".into()).spawn(move||unsafe{
 TARGET.set(id);
 let hook=SetWindowsHookExW(WH_MOUSE_LL,Some(mouse),GetModuleHandleW(null_mut()),0);
 if hook.is_null(){return}
 let mut msg:MSG=zeroed();
 while MsgWaitForMultipleObjectsEx(1,&stop.raw(),u32::MAX,QS_ALLINPUT,MWMO_INPUTAVAILABLE)==WAIT_OBJECT_0+1{
 while !stop.stopped()&&PeekMessageW(&mut msg,null_mut(),0,0,PM_REMOVE)!=0{DispatchMessageW(&msg);}
 }
 UnhookWindowsHookEx(hook);
 });
}
#[derive(Default)]
pub(super)struct Bubble{hwnd:usize,text:String}
impl Bubble{
 pub(super) fn owns(&self,h:HWND)->bool{self.hwnd!=0&&h as usize==self.hwnd}
 pub(super) unsafe fn show(&mut self,text:String){
 self.hide();
 let mut p:POINT=zeroed();
 if GetCursorPos(&mut p)==0{return}
 let w=CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TOPMOST,wide("STATIC").as_ptr(),wide(" 译  翻译 ").as_ptr(),
 WS_POPUP|WS_BORDER|0x101|0x200,p.x+10,p.y+12,88,36,null_mut(),null_mut(),GetModuleHandleW(null_mut()),null_mut());
 if !w.is_null(){
 self.hwnd=w as usize;self.text=text;
 ShowWindow(w,SW_SHOWNOACTIVATE);
 SetTimer(w,1,5000,None);
 }
 }
 pub(super) fn hide(&mut self)->String{
 if self.hwnd!=0{unsafe{DestroyWindow(self.hwnd as HWND);}self.hwnd=0;}
 std::mem::take(&mut self.text)
 }
}
impl Drop for Bubble{fn drop(&mut self){self.hide();}}
struct Com;
impl Drop for Com{fn drop(&mut self){unsafe{CoUninitialize()}}}
pub(super)unsafe fn selection(ctx:&Context,hot:bool,fg:HWND)->Option<String>{
 CoInitializeEx(None,COINIT_MULTITHREADED).ok().ok()?;
 let _com=Com;
 let api:IUIAutomation=CoCreateInstance(&CUIAutomation,None,CLSCTX_INPROC_SERVER).ok()?;
 let el=api.GetFocusedElement().ok()?;
 let mut pid=0;
 GetWindowThreadProcessId(fg,&mut pid);
 if el.CurrentIsPassword().ok()?.as_bool()||pid==0||el.CurrentProcessId().ok()? as u32!=pid||ctx.stop.stopped(){return None}
 if let Ok(pattern)=el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId){
 let ranges=pattern.GetSelection().ok()?;
 let s=ranges.GetElement(0).ok()?.GetText(4001).ok()?.to_string();
 return (!s.trim().is_empty()&&s.encode_utf16().count()<=4000&&fg==GetForegroundWindow()).then_some(s)
 }
 // Simulated copy is restricted to an explicit hotkey, never a background drag.
 if !hot||ctx.prefs["clipboardFallback"]!=true||Clipboard::IsHistoryEnabled().ok()?||Clipboard::IsRoamingEnabled().ok()?{return None}
 copy(ctx,fg,pid,&api,&el)
}
static COPYING:AtomicBool=AtomicBool::new(false);
pub fn temporary_copy()->bool{COPYING.load(SeqCst)}
struct Guard(HWND);
impl Drop for Guard{fn drop(&mut self){unsafe{DestroyWindow(self.0);}COPYING.store(false,SeqCst);}}
struct Open;
impl Drop for Open{fn drop(&mut self){unsafe{CloseClipboard();}}}
struct Backup(HGLOBAL);
impl Drop for Backup{fn drop(&mut self){if !self.0.is_null(){unsafe{GlobalFree(self.0);}}}}
unsafe fn clipboard_bytes()->Option<Secret<Vec<u8>>>{
 let ptr=GetClipboardData(13);
 if ptr.is_null(){return None}
 let n=GlobalSize(ptr);
 if n==0||n>1024*1024||n%2!=0{return None}
 let data=GlobalLock(ptr);
 if data.is_null(){return None}
 let out=Secret(std::slice::from_raw_parts(data.cast::<u8>(),n).to_vec());
 GlobalUnlock(ptr);Some(out)
}
unsafe fn snapshot()->Option<Backup>{
 let mut f=EnumClipboardFormats(0);
 while f!=0{
 if !matches!(f,1|7|13|16){return None}
 f=EnumClipboardFormats(f);
 }
 if CountClipboardFormats()==0{return Some(Backup(null_mut()))}
 let bytes=clipboard_bytes()?;
 let block=Backup(GlobalAlloc(GMEM_MOVEABLE,bytes.0.len()));
 if block.0.is_null(){return None}
 let dest=GlobalLock(block.0);
 if dest.is_null(){return None}
 std::ptr::copy_nonoverlapping(bytes.0.as_ptr(),dest.cast(),bytes.0.len());
 GlobalUnlock(block.0);
 Some(block)
}
unsafe fn copy(ctx:&Context,fg:HWND,pid:u32,api:&IUIAutomation,el:&IUIAutomationElement)->Option<String>{
 let w=CreateWindowExW(0,wide("STATIC").as_ptr(),null_mut(),WS_POPUP,0,0,0,0,null_mut(),null_mut(),null_mut(),null_mut());
 if w.is_null(){return None}
 if COPYING.swap(true,SeqCst){DestroyWindow(w);return None}
 let _guard=Guard(w);
 for _ in 0..50{
 if [VK_CONTROL,VK_SHIFT,VK_MENU,VK_LWIN,VK_RWIN].iter().all(|&k|GetAsyncKeyState(k as i32)>=0){break}
 if ctx.stop.stopped(){return None}
 std::thread::sleep(std::time::Duration::from_millis(10));
 }
 if [VK_CONTROL,VK_SHIFT,VK_MENU,VK_LWIN,VK_RWIN].iter().any(|&k|GetAsyncKeyState(k as i32)<0){return None}
 let focused=api.GetFocusedElement().ok()?;
 if !api.CompareElements(el,&focused).ok()?.as_bool()||focused.CurrentIsPassword().ok()?.as_bool(){return None}
 if OpenClipboard(w)==0{return None}
 let lock=Open;
 let mut backup=snapshot()?;
 let seq=GetClipboardSequenceNumber();
 drop(lock);
 if seq==0||ctx.stop.stopped()||GetForegroundWindow()!=fg||GetClipboardSequenceNumber()!=seq{return None}
 let key=|vk,flags|INPUT{r#type:INPUT_KEYBOARD,Anonymous:INPUT_0{ki:KEYBDINPUT{wVk:vk,dwFlags:flags,..zeroed()}}};
 let keys=[key(VK_CONTROL,0),key(VK_C,0),key(VK_C,KEYEVENTF_KEYUP),key(VK_CONTROL,KEYEVENTF_KEYUP)];
 let sent=SendInput(4,keys.as_ptr(),size_of::<INPUT>() as i32);
 if sent==0{return None}
 if sent<4{SendInput(2,keys[2..].as_ptr(),size_of::<INPUT>() as i32);}
 for _ in 0..100{
 std::thread::sleep(std::time::Duration::from_millis(10));
 if GetClipboardSequenceNumber()==seq||OpenClipboard(w)==0{continue}
 let _lock=Open;
 let owner=GetClipboardOwner();
 let mut got=0;
 GetWindowThreadProcessId(owner,&mut got);
 if got!=pid{return None} // Don't overwrite unrelated concurrent edits.
 let content=clipboard_bytes();
 if EmptyClipboard()==0{return None}
 if !backup.0.is_null(){
 if SetClipboardData(13,backup.0).is_null(){return None}
 backup.0=null_mut();
 }
 let bytes=content?;
 let units:Vec<u16>=bytes.0.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).take_while(|&v|v!=0).collect();
 if units.len()>4000||ctx.stop.stopped(){return None}
 return String::from_utf16(&units).ok().filter(|s|!s.trim().is_empty())
 }
 None
}
