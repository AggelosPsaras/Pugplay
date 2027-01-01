//! The plugins in `app/plugins`. To add one, give it a folder there and a line in `SOURCES`.

use crate::commands::{text, Res};
use crate::Store;
use pugplay::plugins::{Host, Info, Source};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

#[path = "../../plugins/pugskins/mod.rs"]
mod pugskins;

fn sources() -> Vec<Source> {
    vec![Source {
        folder: "pugskins",
        manifest: include_str!("../../plugins/pugskins/plugin.json"),
        make: || Box::new(pugskins::PugSkins::new()),
    }]
}

/// The setting that says whether a plugin is on. Missing means off.
fn setting(id: &str) -> String {
    format!("plugin_{id}")
}

pub fn start(app: &AppHandle, dir: &Path) {
    let (store, tell) = (app.state::<Store>(), app.clone());
    let host = Arc::new(Host::new(
        dir.join("plugins"),
        env!("CARGO_PKG_VERSION"),
        sources(),
        |id| store.db().setting(&setting(id)).ok().flatten().as_deref() == Some("1"),
        move || drop(tell.emit("plugins", ())),
    ));
    app.manage(host.clone());
    host.start();
}

pub fn stop(app: &AppHandle) {
    app.state::<Arc<Host>>().stop(Duration::from_secs(3));
}

#[tauri::command]
pub fn plugins(h: State<Arc<Host>>) -> Vec<Info> {
    h.list()
}

#[tauri::command(async)]
pub fn turn_plugin(s: State<Store>, h: State<Arc<Host>>, id: String, on: bool) -> Res<()> {
    if !h.list().iter().any(|p| p.id == id) {
        return Err("There is no such plugin".into());
    }
    // Saved first, so one that is turned off stays off whatever happens now.
    s.db().set_setting(&setting(&id), if on { "1" } else { "0" }).map_err(text)?;
    h.turn(&id, on)
}

/// On a thread of its own, as a plugin can wait for something slow.
#[tauri::command]
pub async fn call_plugin(app: AppHandle, id: String, name: String, args: Value) -> Res<Value> {
    let host = app.state::<Arc<Host>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.call(&id, &name, args)).await.map_err(text)?
}
