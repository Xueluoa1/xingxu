//! Periodic native bar, island, WebView and background service updates.
use super::{widget_on, App, Event};
use crate::{config::{self, list}, drag, native::{self, IslandAccess}};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::*};

fn sample_due(last: u64, now: u64, idle: Duration) -> bool {
    last == 0 || now < last || now - last >= 5 || idle < Duration::from_secs(30)
}

#[test]
fn idle_readings_keep_a_five_second_deadline_and_wake_on_input() {
    let mut last = 0;
    let mut sampled = vec![];
    for now in 11..=22 {
        if sample_due(last, now, Duration::from_secs(30)) {
            sampled.push(now);
            last = now;
        }
    }
    assert_eq!(sampled, [11, 16, 21]);
    assert!(sample_due(last, 22, Duration::from_millis(29_999)));
    assert!(sample_due(last, 22, Duration::ZERO));
    assert!(sample_due(last, 10, Duration::from_secs(60)));
}

impl App {
    pub(super) fn refresh_foreground_visibility(&mut self) {
        self.refresh_visibility();
        let Some(p) = self.panes.get("bar").filter(|p| p.visible) else { return };
        if self.smoke || unsafe { IsZoomed(self.services.active_window) } == 0 { return; }
        let display = self.disp("bar");
        if !self.services.is_full(display.bounds) {
            if let Some((tray, _)) = display.bar() {
                p.window.restore_bar_order(tray);
            }
        }
    }

    pub(super) fn tick(&mut self) {
        self.capture_clipboard_event();
        if let Some(g) = &self.gesture {
            if g.done && g.at.elapsed() > Duration::from_millis(900) {
                self.end_drag(false, None, None);
            } else if !g.started {
                let (x, y) = native::cursor();
                if !native::down(native::primary_button()) || native::down(27) {
                    self.end_drag(false, None, None);
                } else if x.saturating_sub(g.origin.0).saturating_abs() >= unsafe { GetSystemMetrics(SM_CXDRAG) }
                    || y.saturating_sub(g.origin.1).saturating_abs() >= unsafe { GetSystemMetrics(SM_CYDRAG) }
                {
                    let Some(g) = self.gesture.as_mut() else { return };
                    let Some(pane) = self.panes.get("island").filter(|p| p.serial == g.owner) else {
                        self.end_drag(false, None, Some("灵动岛窗口已关闭".into()));
                        return;
                    };
                    g.started = true;
                    let token = g.token;
                    let chosen = g.chosen.clone();
                    let b = self.bus.clone();
                    let owner = pane.window.0 as isize;
                    let targets = self
                        .panes
                        .iter()
                        .filter(|(r, _)| {
                            r.starts_with("desk")
                                || r.as_str() == "island"
                                || r.as_str() == "cc"
                                || r.as_str() == "bar"
                        })
                        .map(|(r, p)| (r.clone(), p.window.0 as isize))
                        .collect::<Vec<_>>();
                    for role in ["desk", "deskTop"] {
                        self.send(
                            role,
                            "relay:shelfStart",
                            json!({"token":token,"count":chosen.len()}),
                        );
                    }
                    std::thread::spawn(move || {
                        b.send(Event::Dragged(token, drag::run(owner, &chosen, &targets)))
                    });
                }
            }
        }
        let (x, y) = native::cursor();
        let moved = self.last_pointer != (x,y);
        if moved {
            self.last_pointer=(x,y);
            self.last_motion=Instant::now();
        }
        let foreground = self.services.active_window;
        let due = self.last_tick.elapsed() >= Duration::from_millis(800);
        // Coalesce repeated closes on the existing service pass. Do not trim during animation.
        if due && self.cc_closed.is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
            && !self.panes.contains_key("cc")
            && !self.panes.values().any(|p| p.island.as_ref().is_some_and(|i| i.opened || i.active() || i.pending_hover()))
        {
            self.cc_closed = None;
            // Reassert the shared browser hint only after the last control view is gone.
            for pane in self.panes.values_mut().filter(|p| p.web.is_some() && p.memory_low) {
                pane.set_memory_target(true);
            }
            crate::island_native::gpu::release_unused();
            unsafe {
                use windows_sys::Win32::System::Memory::{HeapSetInformation,HeapOptimizeResources};
                let info=[1u32,0]; // HEAP_OPTIMIZE_RESOURCES_INFORMATION v1, flags=0
                HeapSetInformation(std::ptr::null_mut(),HeapOptimizeResources,info.as_ptr().cast(),std::mem::size_of_val(&info));
            }
        }
        for (r, p) in &mut self.panes {
            // Re-evaluate hit regions on actual input or geometry changes.
            // Keep the slower service pass for focus and idle memory transitions.
            if r != "cc" && !self.smoke && (moved || due || p.input_dirty || p.island.as_ref().is_some_and(|i|i.pending_hover())) {
                if p.bar.is_some(){continue}
                p.input_dirty = false;
                if let Some(i)=&mut p.island{
                    let normal=self.island_access==IslandAccess::Normal;
                    p.window.input(normal);
                    let inside = x >= p.rect.left && x < p.rect.right
                        && y >= p.rect.top && y < p.rect.bottom;
                    i.hover(normal && p.visible && inside && unsafe{WindowFromPoint(POINT{x,y})==p.window.0},x,y);
                    self.services.hold_native_notice(i.reading());
                    continue;
                }
                let inside = (r != "island" || self.island_access == IslandAccess::Normal) && p.inside(x, y);
                p.window.input(inside);
                if r.starts_with("desk") || r == "island" || r=="bar" {
                    // A desktop widget can be covered by a normal app at the
                    // same screen point. Only actual input should hold it hot.
                    let hover=inside && (moved || due) && unsafe{
                        let hit=WindowFromPoint(POINT{x,y});
                        hit==p.window.0||IsChild(p.window.0,hit)!=0
                    };
                    if hover { self.last_widget_use = Instant::now(); }
                    let interactive = p.visible
                        && ((hover && moved) || p.hit["capture"]==true
                            || foreground == p.window.0
                            || r == "island" && (!self.tab.is_empty() || self.gesture.is_some()));
                    p.update_memory_target(interactive);
                }
            }
        }
        if self.panes.get("island").and_then(|p|p.island.as_ref()).is_some_and(|i|!i.opened) {
            self.notice_action("panel-closed",&Value::Null);
        }
        // Align readings across the desktop, island and bar with clock updates.
        // Leave alerts, focus, media and input on their existing schedules.
        let second = config::now() / 1000;
        if !self.smoke && self.last_reading != second {
            self.last_reading = second;
            // Keep the native island's second tick independent of telemetry.
            // Other programs can generate continuous input. Use the actual
            // foreground, hit and capture state of our own windows instead.
            if self.coach != 0 || self.gesture.is_some() || self.panes.contains_key("cc")
                || self.panes.values().any(|p| p.is_shown() && (
                    p.window.0 == foreground || p.hit["capture"] == true
                    || p.island.as_ref().is_some_and(|i| i.opened || i.reading() || i.pending_hover())
                    || p.bar.as_ref().is_some_and(|b| b.hovered())
                )) {
                self.last_widget_use = Instant::now();
            }
            let sample = sample_due(self.last_sample, second, self.last_widget_use.elapsed());
            self.update_readings(sample);
            if sample { self.last_sample = second; }
        }
        if let Some(p)=self.panes.get_mut("bar"){
            if let Some(b)=&mut p.bar{
                let check_hover = moved || due || p.input_dirty;
                p.input_dirty = false;
                if let Err(e)=b.tick_at(p.visible, (x, y), check_hover){
                    self.bar_failure(&e.to_string());
                    if let Err(err)=self.sync(""){native::warn(&err);}
                }
            }
        }
        if !due {
            return;
        }
        self.last_tick = Instant::now();
        if !self.panes.contains_key("bar") && self.state["on"]["tbw"]==true && self.use_native_bar()
            && list(&self.state["tbw"]).iter().any(|w|w["type"]!="lyric"||self.state["on"]["tlyric"]==true){
            if let Err(e)=self.create("bar",""){native::warn(&e);}
        }
        if self.panes.contains_key("bar") {
            // The shell can finish reordering after the foreground event.
            // Reuse the existing geometry lookup, including after Explorer restarts.
            let display = self.disp("bar");
            let full = self.services.is_full(display.bounds);
            let (tray, r) = display.bar().unwrap_or_else(|| (std::ptr::null_mut(), native::rect(0,0,0,0)));
            let Some(p) = self.panes.get_mut("bar") else { return };
            if (p.rect.left, p.rect.top, p.rect.right, p.rect.bottom) != (r.left, r.top, r.right, r.bottom) {
                if p.bar.is_some() && (r.right-r.left,r.bottom-r.top)!=(p.rect.right-p.rect.left,p.rect.bottom-p.rect.top){
                    if let Err(err)=self.sync(""){native::warn(&err);}
                    return;
                }
                p.rect = r;
                p.input_dirty = true;
                if r.right > r.left { p.window.fit(r, "bar"); } else { p.visibility(false); }
            } else if p.visible && !self.smoke && !full {
                p.window.restore_bar_order(tray);
            }
        }
        self.undo.retain(|_, u| u.alive());
        if !self.recovering_config && self.undo.is_empty() && self.backup.is_none() {
            self.assets.tick(&self.profile,&self.state,&self.services.fps.state);
        }
        if !self.smoke {
            if self.refresh_wallpapers() {
                for role in ["desk", "deskTop", "island", "cc"] {
                    self.send(role, "env", self.env(role));
                }
                self.send("island", "island:live", self.live());
            }
            if let Some(p) = self.panes.get("deskTop") {
                let pinned = list(&self.state["widgets"]).iter().any(|w| widget_on(&self.state, w, true));
                if !pinned
                    && p.ready
                    && p.hit["capture"] != true
                    && list(&p.hit["rects"]).is_empty()
                    && p.last_empty.elapsed() > Duration::from_secs(2)
                {
                    self.panes.remove("deskTop");
                    self.send("desk", "relay:folderSource", Value::Null);
                }
            }
            self.tick_services();
            if self.ctx.is_some() && !self.panes.values().any(|p|p.web.is_some()){
                self.environment=None;
                self.ctx=None;
            }
        }
    }
}
