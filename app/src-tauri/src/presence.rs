//! Shows the current Roblox game on Discord, if that is turned on. Nothing
//! here runs, reads or connects while it is off.

use crate::commands::{text, Res};
use crate::Store;
use pugplay::db::Db;
use pugplay::discord::{Activity, Discord};
use pugplay::roblox::{self, Info, Logs, Visit};
use pugplay::win;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::State;

const APPLICATION: &str = "1586901826937159732";
const SETTING: &str = "discord_roblox";
const LOOK: Duration = Duration::from_secs(2);
/// Roblox takes a moment to create its log.
const NO_LOG: i64 = 30;
/// After a failed lookup.
const AGAIN: Duration = Duration::from_secs(120);

enum Cmd {
    On(bool),
    Stop(Sender<()>),
}

pub struct Presence(Mutex<Sender<Cmd>>);

impl Presence {
    pub fn start(file: PathBuf, on: bool) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || run(&file, on, &rx));
        Presence(Mutex::new(tx))
    }

    fn send(&self, c: Cmd) {
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).send(c);
    }

    /// Clears the activity. If Discord hangs, closing PugPlay clears it too.
    pub fn stop(&self) {
        let (tx, rx) = channel();
        self.send(Cmd::Stop(tx));
        let _ = rx.recv_timeout(Duration::from_secs(1));
    }
}

/// The lookup for the current game. Runs on the side, so leaving is noticed meanwhile.
struct Lookup {
    of: Visit,
    answer: Option<Receiver<Option<Info>>>,
    info: Option<Info>,
    done: Instant,
}

impl Lookup {
    fn new(of: Visit, file: &PathBuf) -> Self {
        let (tx, rx) = channel();
        let file = file.clone();
        std::thread::spawn(move || {
            let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64);
            let _ = tx.send(Db::open(&file).ok().and_then(|db| roblox::info(&db, &of, now)));
        });
        Lookup { of, answer: Some(rx), info: None, done: Instant::now() }
    }

    /// Whether there is an answer, even if it's that nothing was found.
    fn ready(&mut self) -> bool {
        if let Some(rx) = &self.answer {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                r => self.info = r.ok().flatten(),
            }
            (self.answer, self.done) = (None, Instant::now());
        }
        true
    }
}

fn run(file: &PathBuf, mut on: bool, cmds: &Receiver<Cmd>) {
    let logs = roblox::log_dir();
    let mut discord = Discord::new(APPLICATION);
    let mut log = Logs::default();
    let mut lookup: Option<Lookup> = None;
    loop {
        let cmd = if on { cmds.recv_timeout(LOOK) } else { cmds.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match cmd {
            Ok(Cmd::On(now)) => on = now,
            Ok(Cmd::Stop(done)) => {
                discord.show(None);
                let _ = done.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let started = if on { win::started(roblox::EXE) } else { None };
        let Some(started) = started else {
            (log, lookup) = (Logs::default(), None);
            discord.show(None);
            continue;
        };
        let plain = |since| Activity { title: "Roblox".into(), text: "Roblox via PugPlay".into(), icon: None, since };
        let want = match log.poll(&logs, started) {
            Ok(None) => None,
            Ok(Some(v)) => {
                // Only the game matters here, not when it was joined.
                let same = |l: &Lookup| (l.of.universe, l.of.place) == (v.universe, v.place);
                let again = |l: &Lookup| l.answer.is_none() && l.info.is_none() && l.done.elapsed() > AGAIN;
                if !lookup.as_ref().is_some_and(|l| same(l) && !again(l)) {
                    lookup = Some(Lookup::new(v, file));
                }
                lookup.as_mut().and_then(|l| {
                    l.ready().then(|| match l.info.clone() {
                        Some(i) => Activity { title: i.name, icon: i.icon, ..plain(v.since) },
                        None => plain(v.since),
                    })
                })
            }
            Err(()) => {
                let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64);
                (now - started > NO_LOG).then(|| plain(started))
            }
        };
        discord.show(want.as_ref());
    }
}

/// Off unless it was turned on.
pub fn is_on(db: &Db) -> bool {
    db.setting(SETTING).ok().flatten().as_deref() == Some("1")
}

#[tauri::command(async)]
pub fn discord_roblox(s: State<Store>) -> bool {
    is_on(&s.db())
}

#[tauri::command(async)]
pub fn set_discord_roblox(s: State<Store>, p: State<Presence>, on: bool) -> Res<()> {
    s.db().set_setting(SETTING, if on { "1" } else { "0" }).map_err(text)?;
    p.send(Cmd::On(on));
    Ok(())
}
