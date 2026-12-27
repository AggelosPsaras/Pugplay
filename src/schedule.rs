//! Decides when to look for installed games, and does so on its own thread.

use crate::db::Db;
use crate::model::Game;
use crate::scan;
use std::thread::JoinHandle;

/// Opening the window looks again only if the last scan is older than this.
pub const STALE: i64 = 5 * 60;
/// Launchers need a moment to finish writing after a game closes.
pub const SETTLE: i64 = 5;
/// In case something was installed and none of the other reasons came up.
pub const BACKUP: i64 = 60 * 60;

/// The rules alone. Times are Unix seconds.
pub struct Schedule {
    /// A scan is wanted as soon as nothing is running.
    due: bool,
    running: bool,
    /// When the last running game closed.
    closed: Option<i64>,
    /// When a scan last began, so one that fails isn't repeated at once.
    began: Option<i64>,
}

impl Default for Schedule {
    /// Starting PugPlay is a reason to scan.
    fn default() -> Self {
        Schedule { due: true, running: false, closed: None, began: None }
    }
}

impl Schedule {
    /// `last` is when a scan last finished, by this or another copy of PugPlay.
    fn older(&self, last: Option<i64>, now: i64, than: i64) -> bool {
        // A time in the future means the clock was set back.
        last.max(self.began).map_or(true, |t| now - t > than || t > now)
    }

    /// The window was opened.
    pub fn opened(&mut self, last: Option<i64>, now: i64) {
        self.due |= self.older(last, now, STALE);
    }

    /// "Scan now" was clicked.
    pub fn ask(&mut self) {
        self.due = true;
    }

    /// Whether a scan is only held back by a game.
    pub fn waiting(&self) -> bool {
        self.due && self.running
    }

    /// Notes whether a game is running. One that closes makes a scan due.
    pub fn watch(&mut self, running: bool, now: i64) {
        if self.running && !running {
            self.closed = Some(now);
            self.due = true;
        }
        self.running = running;
    }

    /// True when a scan should start now.
    pub fn start(&mut self, last: Option<i64>, now: i64) -> bool {
        self.due |= self.older(last, now, BACKUP);
        let settling = self.closed.is_some_and(|t| (0..SETTLE).contains(&(now - t)));
        if !self.due || self.running || settling {
            return false;
        }
        *self = Schedule { due: false, running: false, closed: None, began: Some(now) };
        true
    }
}

/// What the interface shows about scanning.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub scanning: bool,
    /// Due, but a game is running.
    pub waiting: bool,
    /// When the last scan finished, in Unix seconds.
    pub last: Option<i64>,
}

pub struct Scanner {
    schedule: Schedule,
    find: fn() -> Vec<Game>,
    working: Option<JoinHandle<Vec<Game>>>,
    /// Found, but not saved yet because the database was busy.
    found: Option<Vec<Game>>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new(scan::scan_all)
    }
}

impl Scanner {
    pub fn new(find: fn() -> Vec<Game>) -> Self {
        Scanner { schedule: Schedule::default(), find, working: None, found: None }
    }

    /// A scan under way already answers these two.
    pub fn opened(&mut self, db: &Db, now: i64) {
        if self.working.is_none() {
            self.schedule.opened(db.last_scan(), now);
        }
    }

    pub fn ask(&mut self) {
        if self.working.is_none() {
            self.schedule.ask();
        }
    }

    pub fn scanning(&self) -> bool {
        self.working.is_some()
    }

    /// Whether `collect` has something to pick up.
    pub fn finished(&self) -> bool {
        self.working.as_ref().is_some_and(|w| w.is_finished())
    }

    pub fn progress(&self, db: &Db) -> Progress {
        Progress { scanning: self.scanning(), waiting: self.schedule.waiting(), last: db.last_scan() }
    }

    /// Saves a finished scan. True if the list of games was updated.
    pub fn collect(&mut self, db: &mut Db, now: i64) -> bool {
        if self.finished() {
            self.found = self.working.take().and_then(|w| w.join().ok());
        }
        let Some(games) = &self.found else { return false };
        let saved = db.save_scan(games).and_then(|_| db.set_last_scan(now)).is_ok();
        if saved {
            self.found = None;
        }
        saved
    }

    /// Starts a scan if one is due, without waiting for it.
    pub fn step(&mut self, db: &Db, running: bool, now: i64) {
        self.schedule.watch(running, now);
        if self.working.is_some() || self.found.is_some() || !self.schedule.start(db.last_scan(), now) {
            return;
        }
        let find = self.find;
        self.working = Some(std::thread::spawn(move || {
            #[cfg(windows)]
            crate::win::background_thread();
            find()
        }));
    }
}
