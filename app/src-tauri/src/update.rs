//! Asks about once a day whether there is a newer PugPlay, never while a game
//! is running, and tells it in Settings.

use crate::sizes::{game_running, now};
use crate::Store;
use pugplay::db::Db;
use pugplay::{update, win};
use std::path::PathBuf;
use std::time::Duration;
use tauri::State;

/// How often to see whether it is time to ask.
const LOOK: Duration = Duration::from_secs(10 * 60);
/// Starting PugPlay comes first.
const START: Duration = Duration::from_secs(20);

pub fn start(file: PathBuf) {
    std::thread::spawn(move || {
        win::background_thread();
        let Ok(db) = Db::open(&file) else { return };
        std::thread::sleep(START);
        loop {
            // If the list of games can't be read, a game could be running.
            if update::due(&db, now()) && db.installed().is_ok_and(|g| !game_running(&g)) {
                if let Err(e) = update::check(&db, now(), &update::get) {
                    eprintln!("could not save the update check: {e}");
                }
            }
            std::thread::sleep(LOOK);
        }
    });
}

/// This version, and the newer one if there is one.
#[tauri::command(async)]
pub fn versions(s: State<Store>) -> (&'static str, Option<String>) {
    let current = env!("CARGO_PKG_VERSION");
    (current, update::newer(&s.db(), current))
}

#[tauri::command(async)]
pub fn open_releases() {
    win::open(update::PAGE, "");
}
