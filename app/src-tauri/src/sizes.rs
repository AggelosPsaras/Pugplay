//! Counts how much space games use, one at a time on a background-priority
//! thread, and never while a game is running.

use crate::commands::{game, text, Res};
use crate::Store;
use pugplay::db::Db;
use pugplay::model::{Detect, Game};
use pugplay::size::{self, Count, Place, Places, Shown};
use pugplay::{minecraft, runner, scan, win};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// How often to look for something to count.
const LOOK: Duration = Duration::from_secs(10 * 60);
/// How often to check whether the game that is in the way has closed.
const WAIT: Duration = Duration::from_secs(60);
/// How soon to notice that a game has started.
const NOTICE: Duration = Duration::from_secs(2);

pub struct Sizes(Mutex<Sender<()>>);

impl Sizes {
    pub fn start(app: AppHandle, file: PathBuf) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            win::background_thread();
            let Ok(db) = Db::open(&file) else { return };
            let mut waiting = false;
            loop {
                match rx.recv_timeout(if waiting { WAIT } else { LOOK }) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    // One look is enough for several requests.
                    _ => while rx.try_recv().is_ok() {},
                }
                waiting = !count_all(&app, &db);
            }
        });
        Sizes(Mutex::new(tx))
    }

    pub fn wake(&self) {
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

pub fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64)
}

pub fn places(db: &Db) -> Places {
    Places {
        shared: win::shared_folders(),
        minecraft: minecraft::data_folders(),
        chosen: db.folders().unwrap_or_default(),
        games: db.installed().unwrap_or_default(),
    }
}

pub fn game_running(games: &[Game]) -> bool {
    win::processes().iter().any(|p| runner::open_game(p, games).is_some())
}

/// False if there is more to count but a game is running.
fn count_all(app: &AppHandle, db: &Db) -> bool {
    let (Ok(games), Ok(counts)) = (db.games(), db.counts()) else { return true };
    let places = places(db);
    let mut todo = vec![];
    for mut g in games {
        // Games added by hand aren't scanned, so look for an update here.
        if let (Detect::Exe(exe), Some(dir)) = (&g.detect, g.detect.path().parent()) {
            let version = scan::newest_exe(dir);
            if exe.is_file() && version != g.version {
                g.version = version;
                let _ = db.add(&g);
            }
        }
        let place = places.of(&g);
        if size::due(&g, counts.get(&g.id), &place, now()) {
            if let Place::Folders(f) = place {
                todo.push((g, f));
            }
        }
    }
    if todo.is_empty() {
        return true;
    }
    if game_running(&places.games) {
        return false;
    }
    let mut looked = Instant::now();
    for (g, folders) in todo {
        let mut stop = || {
            if looked.elapsed() < NOTICE {
                return false;
            }
            looked = Instant::now();
            game_running(&places.games)
        };
        // Stopped: start that game's count over once nothing is running.
        let Ok(bytes) = size::measure(&folders, &mut stop) else { return false };
        let _ = db.set_count(&g.id, Some(&Count { bytes, version: g.version, at: now() }));
        let _ = app.emit("sizes", ());
    }
    true
}

#[tauri::command(async)]
pub fn refresh_size(s: State<Store>, z: State<Sizes>, id: String) -> Res<()> {
    s.db().set_count(&game(&s, &id)?.id, None).map_err(text)?;
    z.wake();
    Ok(())
}

/// Sets the install folder of a game added by hand.
#[tauri::command(async)]
pub fn choose_folder(s: State<Store>, z: State<Sizes>, id: String, folder: String) -> Res<()> {
    let g = game(&s, &id)?;
    let dir = Path::new(&folder);
    if g.store != "Manual" || !dir.is_absolute() || !dir.is_dir() {
        return Err("Choose the folder the game is installed in".into());
    }
    let db = s.db();
    if places(&db).is_shared(dir, &id) {
        return Err(format!("{folder} holds more than {}. Choose the game's own folder.", g.name));
    }
    db.set_folder(&id, dir).map_err(text)?;
    db.set_count(&id, None).map_err(text)?;
    drop(db);
    z.wake();
    Ok(())
}

#[derive(Serialize)]
pub struct Drive {
    name: String,
    label: String,
    total: i64,
    free: i64,
    /// By games.
    used: i64,
}

fn folders(places: &Places, g: &Game) -> Vec<String> {
    match places.of(g) {
        Place::Folders(f) => f.iter().map(|p| size::tidy(p)).collect(),
        Place::Ask => vec![],
    }
}

/// Bytes used by all games together, every fixed drive, and each game's folders.
#[tauri::command(async)]
pub fn storage(s: State<Store>) -> Res<(i64, Vec<Drive>, HashMap<String, Vec<String>>)> {
    let db = s.db();
    let (places, counts) = (places(&db), db.counts().map_err(text)?);
    let games = db.games().map_err(text)?;
    drop(db);
    let at: HashMap<String, Vec<String>> = games.iter().map(|g| (g.id.clone(), folders(&places, g))).collect();
    let sizes: Vec<(Vec<PathBuf>, i64)> = games
        .iter()
        .filter_map(|g| match size::shown(g, counts.get(&g.id), &places.of(g)) {
            Shown::Known(b) => Some((at[&g.id].iter().map(PathBuf::from).collect(), b)),
            _ => None,
        })
        .collect();
    let drives = win::drives().into_iter().map(|d| {
        // Only a game's whole size is known, so with folders on two drives it counts on the first.
        let here = sizes.iter().filter(|(f, _)| f.first().is_some_and(|f| f.starts_with(format!("{}\\", d.name))));
        let used = size::total(here.cloned().collect());
        Drive { name: d.name, label: d.label, total: d.total, free: d.free, used }
    });
    Ok((size::total(sizes.clone()), drives.collect(), at))
}

/// Opens one of a game's folders, and nothing else.
#[tauri::command(async)]
pub fn open_place(s: State<Store>, id: String, folder: String) -> Res<()> {
    let g = game(&s, &id)?;
    let places = places(&s.db());
    if !folders(&places, &g).contains(&folder) || !Path::new(&folder).is_dir() {
        return Err("That folder no longer exists".into());
    }
    if win::open(&folder, "") { Ok(()) } else { Err("Windows couldn't open the folder".into()) }
}
