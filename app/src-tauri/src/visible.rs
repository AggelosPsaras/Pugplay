//! Tells the interface whether its window can be seen, so its timer can rest
//! while a game covers it. The webview itself can't tell on Windows.

use pugplay::win;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Visible(AtomicBool);

pub fn start(app: AppHandle) {
    app.manage(Visible(AtomicBool::new(true)));
    let mut minimised = false;
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let Some(w) = app.get_webview_window("main") else { continue };
        // Bringing the window back from the taskbar is opening it too.
        let was = std::mem::replace(&mut minimised, w.is_minimized().unwrap_or(false));
        if was && !minimised {
            app.state::<crate::tracking::Tracking>().opened();
        }
        let Ok(h) = w.hwnd() else { continue };
        let now = win::can_be_seen(h.0 as isize);
        if app.state::<Visible>().0.swap(now, Ordering::Relaxed) != now {
            let _ = app.emit("visible", now);
        }
    });
}

#[tauri::command]
pub fn visible(v: State<Visible>) -> bool {
    v.0.load(Ordering::Relaxed)
}
