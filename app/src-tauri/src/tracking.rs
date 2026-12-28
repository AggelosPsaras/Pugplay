//! Runs the shared tracking loop on its own thread.

use pugplay::db::Db;
use pugplay::runner::{self, Cmd, Note};
use pugplay::schedule::Scanner;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::sizes::Sizes;

#[derive(Clone, Serialize)]
struct Running {
    id: String,
    /// Unix time the session timer counts from.
    since: i64,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// False while another copy, such as the command line, is tracking.
    tracking: bool,
    /// Running games, the one in front first.
    playing: Vec<Running>,
    /// Games whose client is open, which isn't the same as playing.
    client: Vec<String>,
    error: Option<String>,
    scanning: bool,
    /// A scan is due, but a game is running.
    scan_waiting: bool,
    /// When installed games were last looked for, in Unix seconds.
    last_scan: Option<i64>,
}

pub struct Tracking {
    cmds: Mutex<Sender<Cmd>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<Status>>,
}

impl Tracking {
    pub fn start(app: AppHandle, db: PathBuf) -> Self {
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        let thread = std::thread::spawn(move || {
            let update = |f: &dyn Fn(&mut Status)| {
                let now = {
                    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                    f(&mut s);
                    s.clone()
                };
                let _ = app.emit("status", now);
            };
            let mut db = match Db::open(&db) {
                Ok(db) => db,
                Err(e) => return update(&|s| s.error = Some(e.to_string())),
            };
            let mut last = db.last_scan();
            let mut handle = |n: Note| match n {
                Note::Running(games) => update(&|s| {
                    s.playing = games.iter().map(|(id, since)| Running { id: id.clone(), since: *since }).collect();
                }),
                // Totals and "last played" are final now.
                Note::Stopped { .. } => update(&|_| {}),
                Note::Started { .. } => {}
                Note::Open { id, open } => update(&|s| {
                    s.client.retain(|p| p != id);
                    if open {
                        s.client.push(id.to_string());
                    }
                }),
                Note::Scan(p) => {
                    update(&|s| (s.scanning, s.scan_waiting, s.last_scan) = (p.scanning, p.waiting, p.last));
                    // New or updated games need their size counted.
                    if std::mem::replace(&mut last, p.last) != p.last {
                        app.state::<Sizes>().wake();
                    }
                }
                Note::SaveFailed(e) => eprintln!("could not save: {e}"),
            };
            let mut scanner = Scanner::default();
            if runner::wait_for_turn(&mut db, &mut scanner, &rx, &mut handle) {
                update(&|s| s.tracking = true);
                runner::run(&mut db, &mut scanner, &rx, handle);
            }
        });
        Tracking { cmds: Mutex::new(tx), thread: Mutex::new(Some(thread)), status }
    }

    pub fn playing(&self) -> bool {
        !self.status.lock().unwrap_or_else(|e| e.into_inner()).playing.is_empty()
    }

    fn send(&self, c: Cmd) {
        let _ = self.cmds.lock().unwrap_or_else(|e| e.into_inner()).send(c);
    }

    pub fn refresh(&self) {
        self.send(Cmd::Refresh);
    }

    /// The window was opened, so look for new games if it's been a while.
    pub fn opened(&self) {
        self.send(Cmd::Opened);
    }

    /// Saves and closes open sessions.
    pub fn stop(&self) {
        self.send(Cmd::Stop);
        if let Some(t) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }
}

/// Asks for a scan. It runs in the background; `status` tells how it goes.
#[tauri::command]
pub fn rescan(t: State<Tracking>) {
    t.send(Cmd::Scan);
}

#[tauri::command]
pub fn status(t: State<Tracking>) -> Status {
    t.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
