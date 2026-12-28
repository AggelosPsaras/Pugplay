//! Turns "what is running right now" snapshots into play sessions.
//! No Windows calls here, so all the timing rules can be tested.

use std::collections::{HashMap, HashSet};

/// No input for this long means you walked away. Long enough for cutscenes.
pub const IDLE_LIMIT: i64 = 10 * 60;
/// A game may vanish briefly while it restarts itself.
pub const GRACE: i64 = 60;
/// How long a match may be gone and still be the same one after a reconnect.
pub const RECONNECT: i64 = 2 * 60;
/// A bigger jump between checks means the PC was asleep.
pub const SLEEP_GAP: i64 = 60;

pub struct Snapshot {
    pub now: i64,
    pub running: HashSet<String>,
    pub foreground: Option<String>,
    pub idle_secs: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Start { game: String, at: i64 },
    /// Add this much time to the open session.
    Progress { game: String, at: i64, open: i64, active: i64 },
    /// This much of the active time was spent in one part of the game, such as
    /// a single Roblox game. Never more than `Progress` counts.
    Part { game: String, part: u64, at: i64, active: i64 },
    End { game: String, at: i64 },
}

struct Session {
    last_seen: i64,
    last_foreground: i64,
    /// Time since the last input. Only becomes active time if input returns
    /// (or the game closes) before IDLE_LIMIT.
    pending: i64,
    /// Which parts of the game `pending` was spent in, and when each was last seen.
    parts: HashMap<u64, (i64, i64)>,
}

#[derive(Default)]
pub struct Tracker {
    sessions: HashMap<String, Session>,
    foreground_only: HashSet<String>,
    matches: HashSet<String>,
    part: Option<(String, u64)>,
    last: Option<i64>,
}

impl Tracker {
    pub fn set_foreground_only(&mut self, ids: HashSet<String>) {
        self.foreground_only = ids;
    }

    /// Games where every match is a session, and time between two is never counted.
    pub fn set_matches(&mut self, ids: HashSet<String>) {
        self.matches = ids;
    }

    /// The part of a game being played right now, if it has any.
    pub fn set_part(&mut self, part: Option<(String, u64)>) {
        self.part = part;
    }

    fn grace(&self, game: &str) -> i64 {
        if self.matches.contains(game) { RECONNECT } else { GRACE }
    }

    pub fn tick(&mut self, s: &Snapshot) -> Vec<Event> {
        let mut ev = vec![];
        let dt = s.now - self.last.unwrap_or(s.now);
        if !(0..=SLEEP_GAP).contains(&dt) {
            self.close_all(&mut ev);
        }
        let dt = if (0..=SLEEP_GAP).contains(&dt) { dt } else { 0 };
        self.last = Some(s.now);

        for game in &s.running {
            let front = s.foreground.as_ref() == Some(game);
            let fg_only = self.foreground_only.contains(game);
            let using = front && s.idle_secs < IDLE_LIMIT;
            let is_match = self.matches.contains(game);
            // Back too late to be the same match.
            if is_match && self.sessions.get(game).is_some_and(|ses| s.now - ses.last_seen > RECONNECT) {
                let ses = self.sessions.remove(game).unwrap();
                finish(game, &ses, &mut ev);
            }
            if !self.sessions.contains_key(game) {
                if fg_only && !using {
                    continue;
                }
                self.sessions.insert(
                    game.clone(),
                    Session { last_seen: s.now, last_foreground: s.now, pending: 0, parts: HashMap::new() },
                );
                ev.push(Event::Start { game: game.clone(), at: s.now });
                continue;
            }
            let ses = self.sessions.get_mut(game).unwrap();
            if s.idle_secs >= IDLE_LIMIT {
                ses.pending = 0;
                ses.parts.clear();
            }
            if fg_only && !using {
                // Leave last_seen alone, so the session ends when use stopped.
                if s.now - ses.last_foreground > GRACE {
                    let ses = self.sessions.remove(game).unwrap();
                    finish(game, &ses, &mut ev);
                }
                continue;
            }
            // Just reconnected: the time away wasn't played.
            let dt = if is_match && s.now - ses.last_seen > dt { 0 } else { dt };
            let (mut active, mut parts) = (0, HashMap::new());
            if front {
                ses.last_foreground = s.now;
            }
            if using {
                ses.pending += dt;
                if let Some((_, part)) = self.part.as_ref().filter(|(g, _)| g == game) {
                    let p = ses.parts.entry(*part).or_default();
                    *p = (p.0 + dt, s.now);
                }
            }
            if s.idle_secs <= dt.max(1) {
                active = std::mem::take(&mut ses.pending);
                parts = std::mem::take(&mut ses.parts);
            }
            let open = if is_match { dt } else { s.now - ses.last_seen };
            ses.last_seen = s.now;
            ev.push(Event::Progress { game: game.clone(), at: s.now, open, active });
            split(game, &parts, &mut ev);
        }

        let gone: Vec<String> = self
            .sessions
            .iter()
            .filter(|(g, ses)| !s.running.contains(*g) && s.now - ses.last_seen > self.grace(g))
            .map(|(g, _)| g.clone())
            .collect();
        for g in gone {
            let ses = self.sessions.remove(&g).unwrap();
            finish(&g, &ses, &mut ev);
        }
        ev
    }

    /// Whether a session is open for this game.
    pub fn is_open(&self, game: &str) -> bool {
        self.sessions.contains_key(game)
    }

    pub fn close_all(&mut self, ev: &mut Vec<Event>) {
        for (g, ses) in self.sessions.drain() {
            finish(&g, &ses, ev);
        }
    }
}

fn split(game: &str, parts: &HashMap<u64, (i64, i64)>, ev: &mut Vec<Event>) {
    for (part, (active, at)) in parts.iter().filter(|(_, p)| p.0 > 0) {
        ev.push(Event::Part { game: game.into(), part: *part, at: *at, active: *active });
    }
}

fn finish(game: &str, ses: &Session, ev: &mut Vec<Event>) {
    if ses.pending > 0 {
        ev.push(Event::Progress { game: game.into(), at: ses.last_seen, open: 0, active: ses.pending });
        split(game, &ses.parts, ev);
    }
    ev.push(Event::End { game: game.into(), at: ses.last_seen });
}
