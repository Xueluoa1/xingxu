//! UI-thread state shared by the host's window, input and scheduling code.
mod backup;
mod event_loop;
mod events;
mod island;
mod layout;
mod panes;
mod private_web;
mod scheduler;
mod sync;
mod system;
#[cfg(test)]
mod tests;

pub use event_loop::run;
pub(crate) use layout::widget_on;

use crate::{
    drag,
    edit::Undo,
    native::{self, Display, IslandAccess, Window},
    services::Services,
};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::mpsc::Sender,
    time::Instant,
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::PostThreadMessageW};
use wry::{DragDropEvent, WebContext, WebView};

pub enum Event {
    Backup(Box<backup::Completed>),
    Ipc(String, u64, crate::vault::Secret<String>),
    Drop(String, u64, DragDropEvent),
    Dragged(u64, Result<drag::DropResult, String>),
    Service(String, Value),
    Reply(String, u64, u64, Value),
}

#[derive(Clone)]
pub struct Bus {
    sender: Sender<Event>,
    queued: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: u32,
}
impl Bus {
    pub fn send(&self, e: Event) {
        if self.sender.send(e).is_ok() {self.wake();}
    }
    // One outstanding wake suffices. A timer also checks the flag in case a
    // modal Windows dialog consumed the thread message.
    fn wake(&self) {
        if !self.queued.swap(true,std::sync::atomic::Ordering::AcqRel) {
            unsafe { PostThreadMessageW(self.thread, native::WAKE, 0, 0); }
        }
    }
}

pub struct Pane {
    // Field drop order matters. Wry closes the controller before Window destroys HWND.
    pub web: Option<WebView>,
    pub bar:Option<Box<crate::bar_native::Bar>>,
    pub island: Option<Box<crate::island_native::Island>>,
    pub window: Window,
    pub serial: u64,
    pub hit: Value,
    input_dirty: bool,
    bar_reading: Option<(u64, u64)>,
    pub(crate) ready: bool,
    queue: Vec<(String, Value)>,
    pub rect: RECT,
    scale: f64,
    last_empty: Instant,
    pub grants: HashSet<String>,
    visible: bool,
    last_interaction: Instant,
    memory_low: bool,
    control: bool,
}

pub struct Gesture {
    pub token: u64,
    pub owner: u64,
    pub request: u64,
    pub chosen: Vec<String>,
    pub origin: (i32, i32),
    pub started: bool,
    pub at: Instant,
    pub internal: Option<String>,
    pub done: bool,
    pub target_widget: Option<String>,
}

struct IslandMove {
    origin: f64,
    initial: i64,
    preview: i64,
    excess: i64,
    moved: bool,
}

pub struct App {
    pub state: Value,
    recovering_config: bool,
    revision: u64,
    backup: Option<std::thread::JoinHandle<()>>,
    pub profile: PathBuf,
    pub panes: HashMap<String, Pane>,
    pub ds: Vec<Display>,
    pub bus: Bus,
    pub next: u64,
    pub undo: HashMap<u64, Undo>,
    pub assets: crate::asset_cache::Cache,
    pub gesture: Option<Gesture>,
    pub services: Services,
    pub tab: String,
    bar_failed:bool,
    native_failed:bool,
    pub(crate) island_detail:Option<&'static str>,
    island_move: Option<IslandMove>,
    coach_offset: Option<i64>,
    pub smoke: bool,
    report: HashMap<String, Value>,
    cc_closed: Option<Instant>,
    errors: Vec<String>,
    start: Instant,
    pub quit: bool,
    ctx: Option<WebContext>,
    environment: Option<ICoreWebView2Environment>,
    private_web: Option<private_web::Lease>,
    web_fallback: bool,
    wall: Rc<RefCell<Option<PathBuf>>>,
    live_wallpapers: HashSet<String>,
    wall_checked: Option<Instant>,
    roots: Vec<PathBuf>,
    last_tick: Instant,
    last_reading: u64,
    last_sample: u64,
    last_widget_use: Instant,
    last_pointer: (i32,i32),
    last_motion: Instant,
    pub cc_page: String,
    pub controller: Window,
    pub coach: u64,
    pub island_access: IslandAccess,
    pub isolated: bool,
    pub(crate) pause_reasons: usize,
    system_light: bool,
}

pub enum ExitAction { Quit, Restart { hidden: bool } }
