//! Runs the shared tracking loop on its own thread.

use pugplay::db::Db;
use pugplay::runner::{self, Cmd, Note};
use pugplay::win;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tauri::{AppHandle, Emitter, State};

#[derive(Clone, Serialize)]
struct Running {
    id: String,
    /// Unix time the session timer counts from.
    since: i64,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    /// False while another copy, such as the command line, is tracking.
    tracking: bool,
    /// Running games, the one in front first.
    playing: Vec<Running>,
    /// Games whose client is open, which isn't the same as playing.
    client: Vec<String>,
    error: Option<String>,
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
            if !wait_for_turn(&rx) {
                return;
            }
            let mut db = match Db::open(&db) {
                Ok(db) => db,
                Err(e) => return update(&|s| s.error = Some(e.to_string())),
            };
            update(&|s| s.tracking = true);
            runner::run(&mut db, &rx, |n| match n {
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
                Note::SaveFailed(e) => eprintln!("could not save: {e}"),
            });
        });
        Tracking { cmds: Mutex::new(tx), thread: Mutex::new(Some(thread)), status }
    }

    pub fn refresh(&self) {
        let _ = self.cmds.lock().unwrap_or_else(|e| e.into_inner()).send(Cmd::Refresh);
    }

    /// Saves and closes open sessions.
    pub fn stop(&self) {
        let _ = self.cmds.lock().unwrap_or_else(|e| e.into_inner()).send(Cmd::Stop);
        if let Some(t) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }
}

/// Only one copy may track. Waits for another to finish; false if told to stop first.
fn wait_for_turn(rx: &Receiver<Cmd>) -> bool {
    while !win::single_instance() {
        match rx.recv_timeout(runner::TICK) {
            Ok(Cmd::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
    true
}

#[tauri::command]
pub fn status(t: State<Tracking>) -> Status {
    t.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
