//! Native island. All GPU and input resources belong to the host UI thread.
mod cards;
mod clock;
mod frame;
pub(crate) mod gpu;
mod interaction;
mod layout;
mod renderer;
mod spectrum;
mod spring;
mod state;
#[cfg(test)]
mod tests;
mod ui;
mod window;

use crate::native::Window;
use clock::{Clock, Compositor};
use layout::Geometry;
use renderer::Renderer;
use serde_json::Value;
use spring::{Motion, Spring};
use std::time::{Duration, Instant};
use ui::Hit;
use windows_sys::Win32::Foundation::{HWND, RECT};

type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;

pub enum Action { Weather(&'static str), WeatherSource, Seek(f64, String), Media(&'static str), Timer(&'static str,u64), More(&'static str), Notice(&'static str,Value,bool) }

#[derive(Default)]
struct Music {
    lyrics:bool, bars:u64, capture:Option<spectrum::Spectrum>,
    rgb:[f32;3], from:[f32;3], target:[f32;3], changed:Duration,
}

pub struct Island{
    music:Music,
    gpu:Option<Renderer>,
    visual:Window,
    input:HWND,mask:window::Mask,
    rect:RECT,
    geom:Geometry,
    motion:Motion,
    start:Instant,
    expand:Spring,notify:Spring,
    clock:Clock,source:Compositor,
    pub opened:bool,hot:Hit,held_closed:bool,hovered:bool,changed:Instant,
    manual:bool,last_click:Option<Instant>,
    moving:bool,dirty:bool,shape_dirty:bool,visible:bool,
    settings:Value,live:Value,media:Value,sys:Value,fps:Value,weather:Value,city:String,
    pub cache:std::path::PathBuf,
    lyrics:Vec<(f64,String)>,previous_view:&'static str,progress:f32,
    hz:u32,tab:usize,rotation:usize,rotated:Instant,lines:Vec<String>,
    batteries:cards::BatteryStrip,
    scroll:std::cell::Cell<f32>,
    pub presented:u64,
    #[cfg(test)] stages:[u128;4],
    #[cfg(test)] detail:[u128;4],
    probe:bool, compact:u32, mode:u32, transitions:usize,
}
