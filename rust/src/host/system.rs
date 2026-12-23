//! Thread messages for the tray, display changes, session state and timers.
use super::{App, Event};
use crate::native::{self, IslandAccess};
use serde_json::json;
use std::{sync::mpsc::Receiver, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{MSG, WM_HOTKEY, WM_TIMER}};

pub(super) fn update_pause(reasons: &mut usize, cause: usize, active: bool) -> Option<bool> {
    let was_paused = *reasons != 0;
    if active {
        *reasons |= cause
    } else {
        *reasons &= !cause
    }
    let paused = *reasons != 0;
    (paused != was_paused).then_some(paused)
}

fn dispatch_batch(app:&mut App,rx:&Receiver<Event>){
    // Rearm before draining. A concurrent send either already reached the
    // receiver or sees false and posts a fresh wake. Never discard commands.
    if !app.bus.queued.swap(false,std::sync::atomic::Ordering::AcqRel){return}
    let start=Instant::now();
    for _ in 0..48 {
        let Ok(event)=rx.try_recv() else{return};
        app.event(event);
        if app.quit{return}
        if start.elapsed()>=Duration::from_millis(1){break}
    }
    app.bus.wake();
}

pub(super) fn thread_message(
    app: &mut App,
    msg: &MSG,
    rx: &Receiver<Event>,
    tray: Option<&native::Tray>,
    foreground: &mut native::ForegroundWatch,
) -> Result<(), String> {
    match msg.message {
        WM_HOTKEY if crate::widgets::translate::trigger(msg.wParam as i32)=>{},
        native::WAKE => dispatch_batch(app,rx),
        native::SHOW_CC => app.create("cc", "")?,
        native::QUIT => app.quit = true,
        native::CLOSE_VIEW => app.close_view(msg.wParam as HWND),
        native::CLIPBOARD_CHANGE => {
            app.last_motion=Instant::now();
            app.services.clips.changed(app.last_motion);
        }
        native::FOREGROUND => return Ok(()),
        native::EXPLORER_READY if msg.wParam==app.controller.0 as usize => {
            if let Some(tray)=tray {tray.restore();}
            if !app.isolated && app.state["on"]["tb"] == true {
                app.services.taskbar.schedule_reapply(Instant::now());
            }
        }
        native::DISPLAY => {
            (app.services.active_window, app.services.foreground) = foreground.refresh();
            let ds = native::displays();
            if !ds.is_empty() {
                if !app.isolated && app.state["on"]["tb"] == true &&
                    (msg.wParam != 0 || native::topology_changed(&app.ds, &ds)) {
                    app.services.taskbar.schedule_reapply(Instant::now());
                }
                app.ds = ds;
                app.wall_checked = None;
                app.system_light = crate::taskbar::system_light();
                app.sync("")?;
            }
        }
        native::TOGGLE => {
            let old = app.state.clone();
            match msg.wParam {
                native::REFRESH_TB => {
                    if !app.isolated {app.services.taskbar.force_reapply(&app.state);}
                    return Ok(());
                }
                native::RESTORE_ISLAND => app.set_island_access(IslandAccess::Normal),
                2 if app.island_access == IslandAccess::Hidden => app.set_island_access(IslandAccess::Normal),
                2 | 3 | 6 | 7 => {
                    let k = match msg.wParam {
                        2 => "island",
                        3 => "widgets",
                        7 => "tbw",
                        _ => "tb",
                    };
                    app.state["on"][k] = json!(app.state["on"][k] != true);
                }
                8 => app.state["settings"]["auto"] = json!(app.state["settings"]["auto"] != true),
                5 => {
                    if let Some(w) = app.state["widgets"]
                        .as_array_mut()
                        .and_then(|ws| ws.iter_mut().find(|w| w["type"] == "lyrics"))
                    {
                        w["lock"] = json!(w["lock"] != true)
                    }
                }
                _ => {}
            }
            app.update(old, "");
        }
        native::SLEEP => {
            if msg.wParam == native::SUSPENDED && !app.isolated && app.state["on"]["tb"]==true {
                app.services.taskbar.schedule_reapply(Instant::now());
            }
            if msg.wParam == native::SUSPENDED && msg.lParam != 0 && app.pause_reasons & native::SUSPENDED == 0 {
                app.services.computer_suspended();
            }
            let Some(paused) =
                update_pause(&mut app.pause_reasons, msg.wParam, msg.lParam != 0)
            else {
                return Ok(());
            };
            if paused {
                app.services.suspend(&app.bus);
                app.end_drag(false, None, None);
                for (role, p) in &mut app.panes {
                    if role != "cc" {
                        p.visibility(false);
                    }
                }
            } else {
                (app.services.active_window, app.services.foreground) = foreground.refresh();
                if !app.isolated && app.state["on"]["tb"] == true {
                    app.services.taskbar.schedule_reapply(Instant::now());
                }
                app.sync("")?;
            }
            app.broadcast("pause", &json!(paused));
        }
        WM_TIMER => {
            if app.bus.queued.load(std::sync::atomic::Ordering::Acquire){dispatch_batch(app,rx);}
            if app.pause_reasons == 0 {
                if app.last_tick.elapsed() >= Duration::from_millis(800)
                    && foreground.needs_fallback(app.services.active_window, app.services.foreground)
                {
                    (app.services.active_window, app.services.foreground) = foreground.refresh();
                    app.refresh_foreground_visibility();
                }
                app.tick()
            }
        }
        _ => {}
    }
    Ok(())
}
