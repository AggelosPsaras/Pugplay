//! The tracking loop, shared by the command line and the desktop app.

use crate::db::Db;
use crate::tracker::{Event, Snapshot, Tracker};
use crate::model::Game;
use crate::schedule::{Progress, Scanner};
use crate::roblox::{self, Logs};
use crate::{matcher, win};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const TICK: Duration = Duration::from_secs(5);
/// How often to see whether a scan has finished.
const PEEK: Duration = Duration::from_millis(200);
/// How soon to look up a Roblox game's name again after failing.
const AGAIN: Duration = Duration::from_secs(120);

pub enum Cmd {
    /// The list of games changed: read it again now.
    Refresh,
    /// The window was opened.
    Opened,
    /// Look for installed games, once nothing is running.
    Scan,
    /// Close open sessions and return.
    Stop,
}

pub enum Note<'a> {
    Started { id: &'a str, name: &'a str },
    Stopped { id: &'a str, name: &'a str },
    /// The game or its client opened or closed. Says nothing about playtime.
    Open { id: &'a str, open: bool },
    /// Games running right now, the one in front first, each with the Unix
    /// time its session timer counts from. Sent when any of that changes.
    Running(Vec<(String, i64)>),
    /// A scan started, finished or has to wait.
    Scan(Progress),
    SaveFailed(String),
}

enum Next {
    Tick,
    Reload,
    Stop,
}

fn unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The game a program belongs to, if it's really open. Roblox stays in the
/// tray after its window is closed, which doesn't count.
pub fn open_game<'a>(p: &matcher::Proc, games: &'a [Game]) -> Option<&'a Game> {
    matcher::find(p, games).filter(|g| !g.foreground_only || win::has_window(p.pid))
}

/// Waits for the next check, or less if something happens before it.
fn wait(db: &Db, scanner: &mut Scanner, cmds: &Receiver<Cmd>) -> Next {
    let until = Instant::now() + TICK;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match cmds.recv_timeout(if scanner.scanning() { left.min(PEEK) } else { left }) {
            Err(RecvTimeoutError::Timeout) if left > PEEK && !scanner.finished() => {}
            Err(RecvTimeoutError::Timeout) => return Next::Tick,
            Ok(Cmd::Refresh) => return Next::Reload,
            Ok(Cmd::Opened) => {
                scanner.opened(db, unix());
                return Next::Tick;
            }
            Ok(Cmd::Scan) => {
                scanner.ask();
                return Next::Tick;
            }
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return Next::Stop,
        }
    }
}

/// Only one copy may track. Waits for another to finish, still scanning when
/// due. False if told to stop first.
pub fn wait_for_turn(db: &mut Db, scanner: &mut Scanner, cmds: &Receiver<Cmd>, mut note: impl FnMut(Note)) -> bool {
    let mut shown = None;
    while !win::single_instance() {
        scanner.collect(db, unix());
        let games = db.games().unwrap_or_default();
        let running = win::processes().iter().any(|p| open_game(p, &games).is_some());
        scanner.step(db, running, unix());
        tell(db, scanner, &mut shown, &mut note);
        if let Next::Stop = wait(db, scanner, cmds) {
            return false;
        }
    }
    true
}

/// Reports on scanning if anything about it changed.
fn tell(db: &Db, scanner: &Scanner, shown: &mut Option<Progress>, note: &mut impl FnMut(Note)) {
    let now = scanner.progress(db);
    if shown.as_ref() != Some(&now) {
        *shown = Some(now.clone());
        note(Note::Scan(now));
    }
}

/// Keeps running games in order: the one last in front, then the newest.
/// PugPlay's own window being in front changes nothing.
pub fn arrange(order: &mut Vec<String>, running: &HashSet<String>, front: Option<&str>) {
    order.retain(|g| running.contains(g));
    let mut new: Vec<String> = running.iter().filter(|g| !order.contains(g)).cloned().collect();
    new.sort();
    order.splice(0..0, new);
    if let Some(i) = order.iter().position(|g| Some(g.as_str()) == front) {
        let g = order.remove(i);
        order.insert(0, g);
    }
}

/// Finds out which Roblox game is open, and gets its name once.
#[derive(Default)]
struct Roblox {
    logs: Logs,
    looked: Option<(u64, Instant)>,
}

impl Roblox {
    /// None in Roblox's menu, or if its log doesn't say.
    fn game(&mut self, db: &Db) -> Option<u64> {
        let started = win::started(roblox::EXE)?;
        let universe = self.logs.poll(&roblox::log_dir(), started).ok()??.universe?;
        let done = self.looked.is_some_and(|(of, at)| {
            of == universe && (at.elapsed() < AGAIN || db.roblox_game(universe).is_some())
        });
        if let Some(file) = db.file().filter(|_| !done) {
            self.looked = Some((universe, Instant::now()));
            // On the side: a slow connection must not hold up tracking.
            std::thread::spawn(move || {
                if let Ok(db) = Db::open(&file) {
                    roblox::learn(&db, universe, unix(), &file.with_file_name("covers"));
                }
            });
        }
        Some(universe)
    }
}

/// Tracks until told to stop. Call `win::single_instance` first.
pub fn run(db: &mut Db, scanner: &mut Scanner, cmds: &Receiver<Cmd>, mut note: impl FnMut(Note)) {
    let mut idle = win::Idle::default();
    let mut tracker = Tracker::default();
    let mut games = vec![];
    let mut names: HashMap<String, String> = HashMap::new();
    let mut shown = None;
    let mut reload = true;
    let mut order: Vec<String> = vec![];
    let mut league = false;
    let mut in_roblox = Roblox::default();
    loop {
        reload |= scanner.collect(db, unix());
        if reload {
            // If the database is busy, carry on with the list we have.
            if let Ok(g) = db.games() {
                games = g;
                reload = false;
            }
            names.extend(games.iter().map(|g| (g.id.clone(), g.name.clone())));
            tracker.set_matches([matcher::LEAGUE.to_string()].into());
            tracker.set_foreground_only(games.iter().filter(|g| g.foreground_only).map(|g| g.id.clone()).collect());
        }

        let front = win::foreground_pid();
        let (mut running, mut foreground) = (HashSet::new(), None);
        let mut open = false;
        for p in win::processes() {
            open |= matcher::league_open(&p, &games);
            if let Some(g) = open_game(&p, &games) {
                if p.pid == front {
                    foreground = Some(g.id.clone());
                }
                running.insert(g.id.clone());
            }
        }
        if open != league {
            league = open;
            note(Note::Open { id: matcher::LEAGUE, open });
        }
        let now = unix();
        scanner.step(db, !running.is_empty(), now);
        tell(db, scanner, &mut shown, &mut note);
        // Its log is only read while Roblox is open and not ignored.
        let part = if running.contains(roblox::ID) { in_roblox.game(db) } else { None };
        tracker.set_part(part.map(|u| (roblox::ID.to_string(), u)));
        let snap = Snapshot { now, running, foreground, idle_secs: idle.secs() };
        let events = tracker.tick(&snap);
        save(db, &events, &names, &mut note);

        // What is running, not what has a session: a session outlives its game for a moment.
        let on = snap.running.iter().filter(|g| tracker.is_open(g)).cloned().collect();
        let before = order.clone();
        arrange(&mut order, &on, snap.foreground.as_deref());
        if order != before || events.iter().any(|e| matches!(e, Event::Start { .. })) {
            let since = |g: &String| (g.clone(), now - db.session_open(g, now).unwrap_or(0));
            note(Note::Running(order.iter().map(since).collect()));
        }

        match wait(db, scanner, cmds) {
            Next::Tick => {}
            Next::Reload => reload = true,
            Next::Stop => {
                let mut events = vec![];
                tracker.close_all(&mut events);
                save(db, &events, &names, &mut note);
                return;
            }
        }
    }
}

fn save(db: &mut Db, events: &[Event], names: &HashMap<String, String>, note: &mut impl FnMut(Note)) {
    // The database can be briefly locked; missing one update isn't worth stopping for.
    if let Err(e) = db.apply(events) {
        note(Note::SaveFailed(e.to_string()));
    }
    for e in events {
        match e {
            Event::Start { game, .. } => note(Note::Started { id: game, name: &names[game] }),
            Event::End { game, .. } => note(Note::Stopped { id: game, name: &names[game] }),
            _ => {}
        }
    }
}
