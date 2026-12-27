//! The tracking loop, shared by the command line and the desktop app.

use crate::db::Db;
use crate::tracker::{Event, Snapshot, Tracker};
use crate::{matcher, scan, win};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const TICK: Duration = Duration::from_secs(5);
const RESCAN: Duration = Duration::from_secs(5 * 60);

pub enum Cmd {
    /// The list of games changed: read it again now.
    Refresh,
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
    SaveFailed(String),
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

/// Tracks until told to stop. Call `win::single_instance` first.
pub fn run(db: &mut Db, cmds: &Receiver<Cmd>, mut note: impl FnMut(Note)) {
    let mut idle = win::Idle::default();
    let mut tracker = Tracker::default();
    let mut games = vec![];
    let mut names: HashMap<String, String> = HashMap::new();
    let mut scanned: Option<Instant> = None;
    let mut reload = false;
    let mut order: Vec<String> = vec![];
    let mut league = false;
    loop {
        let rescan = scanned.map_or(true, |t| t.elapsed() >= RESCAN);
        if rescan || reload {
            // If the database is busy, carry on with the list we have.
            let saved = if rescan { db.save_scan(&scan::scan_all()) } else { Ok(()) };
            if let Ok(g) = saved.and_then(|_| db.games()) {
                games = g;
            }
            if rescan {
                scanned = Some(Instant::now());
            }
            reload = false;
            names.extend(games.iter().map(|g| (g.id.clone(), g.name.clone())));
            tracker.set_matches([matcher::LEAGUE.to_string()].into());
            tracker.set_foreground_only(games.iter().filter(|g| g.foreground_only).map(|g| g.id.clone()).collect());
        }

        let front = win::foreground_pid();
        let (mut running, mut foreground) = (HashSet::new(), None);
        let mut open = false;
        for p in win::processes() {
            open |= matcher::league_open(&p, &games);
            if let Some(g) = matcher::find(&p, &games) {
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
        let now = chrono::Utc::now().timestamp();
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

        match cmds.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Cmd::Refresh) => reload = true,
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => {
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
