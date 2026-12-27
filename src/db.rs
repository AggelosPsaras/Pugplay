use crate::model::{Detect, Game};
use crate::tracker::Event;
use chrono::{Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension, Result};
use std::collections::HashMap;
use std::path::Path;

/// Reopening a game (or restarting the tracker) this soon continues the session.
const RESUME: i64 = 120;
/// Shorter sessions are accidental launches and are dropped.
const MIN_SESSION: i64 = 60;

pub struct Db(Connection);

pub struct GameStat {
    pub name: String,
    pub store: String,
    pub active: i64,
    pub open: i64,
    pub sessions: i64,
    pub prior_minutes: i64,
}

/// One game as shown in the library.
pub struct Entry {
    pub game: Game,
    /// Played seconds PugPlay has tracked. Time from before that is in `game.prior_minutes`.
    pub active: i64,
    pub last_played: i64,
    /// File name, and whether the player chose it.
    pub cover: Option<(String, bool)>,
    /// A wide picture, if one was found.
    pub banner: Option<String>,
}

/// Pictures found for a game, as file names in the covers folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Art {
    pub cover: Option<String>,
    pub banner: Option<String>,
    /// When SteamGridDB was last asked, or 0.
    pub checked: i64,
}

pub fn local_day(ts: i64) -> String {
    Local.timestamp_opt(ts, 0).single().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        Self::init(Connection::open(path)?)
    }
    pub fn memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    /// Copies the database, including anything not yet merged into the main file.
    pub fn backup(from: &Path, to: &Path) -> Result<()> {
        let c = Connection::open(from)?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        c.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
        Ok(())
    }

    fn init(c: Connection) -> Result<Db> {
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        c.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS games(
               id TEXT PRIMARY KEY, name TEXT NOT NULL, store TEXT NOT NULL,
               detect_kind TEXT NOT NULL, detect_path TEXT NOT NULL,
               launch TEXT, launch_args TEXT NOT NULL DEFAULT '',
               exe_names TEXT NOT NULL DEFAULT '', foreground_only INTEGER NOT NULL DEFAULT 0,
               prior_minutes INTEGER NOT NULL DEFAULT 0,
               installed INTEGER NOT NULL DEFAULT 1, ignored INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS sessions(
               id INTEGER PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id),
               started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS sessions_game ON sessions(game_id, ended_at);
             -- Time per local calendar day, so sessions across midnight split correctly.
             CREATE TABLE IF NOT EXISTS session_days(
               session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               day TEXT NOT NULL, open_secs INTEGER NOT NULL, active_secs INTEGER NOT NULL,
               PRIMARY KEY(session_id, day));
             CREATE TABLE IF NOT EXISTS covers(
               game_id TEXT PRIMARY KEY REFERENCES games(id), file TEXT NOT NULL, custom INTEGER NOT NULL);
             -- Pictures found automatically. A custom cover goes before these.
             CREATE TABLE IF NOT EXISTS art(
               game_id TEXT PRIMARY KEY REFERENCES games(id), cover TEXT, banner TEXT, checked INTEGER NOT NULL);",
        )?;
        if c.prepare("SELECT store_last_played FROM games").is_err() {
            // If another copy adds it at the same moment, that's just as good.
            let _ = c.execute("ALTER TABLE games ADD COLUMN store_last_played INTEGER NOT NULL DEFAULT 0", []);
        }
        Ok(Db(c))
    }

    /// Save a scan. Uninstalled games keep their history.
    pub fn save_scan(&mut self, games: &[Game]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("UPDATE games SET installed = 0 WHERE store <> 'Manual'", [])?;
        for g in games {
            upsert(&tx, g)?;
        }
        tx.commit()
    }

    pub fn add(&self, g: &Game) -> Result<()> {
        upsert(&self.0, g)
    }

    /// Installed games that aren't ignored.
    pub fn games(&self) -> Result<Vec<Game>> {
        let mut q = self.0.prepare(
            "SELECT id,name,store,detect_kind,detect_path,launch,launch_args,exe_names,foreground_only,prior_minutes,
                    store_last_played
             FROM games WHERE installed = 1 AND ignored = 0 ORDER BY store, name COLLATE NOCASE",
        )?;
        let rows = q.query_map([], |r| {
            let exes: String = r.get(7)?;
            Ok(Game {
                id: r.get(0)?,
                name: r.get(1)?,
                store: r.get(2)?,
                detect: Detect::from_parts(&r.get::<_, String>(3)?, r.get(4)?),
                launch: r.get(5)?,
                launch_args: r.get(6)?,
                exe_names: exes.split('|').filter(|s| !s.is_empty()).map(String::from).collect(),
                foreground_only: r.get(8)?,
                prior_minutes: r.get(9)?,
                store_last_played: r.get(10)?,
            })
        })?;
        rows.collect()
    }

    /// Everything on show in the library, with how much and when it was played.
    pub fn library(&self) -> Result<Vec<Entry>> {
        let mut played: HashMap<String, (i64, i64)> = HashMap::new();
        let mut q = self.0.prepare(
            "SELECT s.game_id, MAX(s.ended_at), COALESCE(SUM(d.active_secs), 0)
             FROM sessions s LEFT JOIN session_days d ON d.session_id = s.id GROUP BY s.game_id",
        )?;
        for r in q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))? {
            let (id, v) = r?;
            played.insert(id, v);
        }
        let mut covers: HashMap<String, (String, bool)> = HashMap::new();
        let mut q = self.0.prepare("SELECT game_id, file, custom FROM covers")?;
        for r in q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))? {
            let (id, v) = r?;
            covers.insert(id, v);
        }
        let mut art = self.art()?;
        Ok(self
            .games()?
            .into_iter()
            .map(|game| {
                let (last, active) = played.get(&game.id).copied().unwrap_or_default();
                let art = art.remove(&game.id).unwrap_or_default();
                Entry {
                    last_played: last.max(game.store_last_played),
                    active,
                    cover: covers.remove(&game.id).or(art.cover.map(|f| (f, false))),
                    banner: art.banner,
                    game,
                }
            })
            .collect())
    }

    pub fn art(&self) -> Result<HashMap<String, Art>> {
        let mut q = self.0.prepare("SELECT game_id, cover, banner, checked FROM art")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, Art { cover: r.get(1)?, banner: r.get(2)?, checked: r.get(3)? })))?;
        r.collect()
    }

    pub fn set_art(&self, id: &str, a: &Art) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO art VALUES(?1, ?2, ?3, ?4)", params![id, a.cover, a.banner, a.checked])?;
        Ok(())
    }

    /// Ask SteamGridDB again about everything still missing, such as after a new key.
    pub fn retry_art(&self) -> Result<()> {
        self.0.execute("UPDATE art SET checked = 0 WHERE cover IS NULL OR banner IS NULL", [])?;
        Ok(())
    }

    /// Id, name and store of everything being left out.
    pub fn ignored(&self) -> Result<Vec<(String, String, String)>> {
        let mut q = self.0.prepare("SELECT id, name, store FROM games WHERE ignored = 1 ORDER BY name COLLATE NOCASE")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        r.collect()
    }

    /// Sets or removes a game's cover. Returns the file it replaces.
    pub fn set_cover(&self, id: &str, file: Option<&str>, custom: bool) -> Result<Option<String>> {
        let old = self.0.query_row("SELECT file FROM covers WHERE game_id = ?1", [id], |r| r.get(0)).optional()?;
        match file {
            Some(f) => self.0.execute("INSERT OR REPLACE INTO covers VALUES(?1, ?2, ?3)", params![id, f, custom])?,
            None => self.0.execute("DELETE FROM covers WHERE game_id = ?1", [id])?,
        };
        Ok(old)
    }

    pub fn set_ignored(&self, name: &str, ignored: bool) -> Result<usize> {
        self.0.execute(
            "UPDATE games SET ignored = ?2 WHERE name = ?1 COLLATE NOCASE OR id = ?1",
            params![name, ignored],
        )
    }

    fn latest(&self, game: &str) -> Result<Option<(i64, i64, i64)>> {
        self.0
            .query_row(
                "SELECT id, started_at, ended_at FROM sessions WHERE game_id = ?1 ORDER BY id DESC LIMIT 1",
                [game],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
    }

    /// Everything is written as it happens, so a crash or shutdown loses seconds at most.
    pub fn apply(&mut self, events: &[Event]) -> Result<()> {
        for e in events {
            match e {
                Event::Start { game, at } => {
                    let resume = self.latest(game)?.map_or(false, |(_, _, end)| (0..=RESUME).contains(&(at - end)));
                    if !resume {
                        self.0.execute(
                            "INSERT INTO sessions(game_id, started_at, ended_at) VALUES(?1, ?2, ?2)",
                            params![game, at],
                        )?;
                    }
                }
                Event::Progress { game, at, open, active } => {
                    let Some((id, _, _)) = self.latest(game)? else { continue };
                    self.0.execute("UPDATE sessions SET ended_at = MAX(ended_at, ?2) WHERE id = ?1", params![id, at])?;
                    self.0.execute(
                        "INSERT INTO session_days VALUES(?1, ?2, ?3, ?4)
                         ON CONFLICT DO UPDATE SET open_secs = open_secs + ?3, active_secs = active_secs + ?4",
                        params![id, local_day(*at), open, active],
                    )?;
                }
                Event::End { game, .. } => {
                    if let Some((id, start, end)) = self.latest(game)? {
                        if end - start < MIN_SESSION {
                            self.0.execute("DELETE FROM sessions WHERE id = ?1", [id])?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Per-game totals from `since` (YYYY-MM-DD) onwards.
    pub fn stats(&self, since: &str) -> Result<Vec<GameStat>> {
        let mut q = self.0.prepare(
            "SELECT g.name, g.store, SUM(d.active_secs), SUM(d.open_secs), COUNT(DISTINCT s.id), g.prior_minutes
             FROM session_days d JOIN sessions s ON s.id = d.session_id JOIN games g ON g.id = s.game_id
             WHERE d.day >= ?1 AND g.ignored = 0 GROUP BY g.id ORDER BY 3 DESC",
        )?;
        let r = q.query_map([since], |r| {
            Ok(GameStat {
                name: r.get(0)?, store: r.get(1)?, active: r.get(2)?,
                open: r.get(3)?, sessions: r.get(4)?, prior_minutes: r.get(5)?,
            })
        })?;
        r.collect()
    }

    /// Active seconds per day, oldest first.
    pub fn days(&self, since: &str) -> Result<Vec<(String, i64)>> {
        let mut q = self.0.prepare(
            "SELECT d.day, SUM(d.active_secs) FROM session_days d
             JOIN sessions s ON s.id = d.session_id JOIN games g ON g.id = s.game_id
             WHERE d.day >= ?1 AND g.ignored = 0 GROUP BY d.day ORDER BY d.day",
        )?;
        let r = q.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        r.collect()
    }
}

fn upsert(c: &Connection, g: &Game) -> Result<()> {
    c.execute(
        "INSERT INTO games(id,name,store,detect_kind,detect_path,launch,launch_args,exe_names,foreground_only,prior_minutes,
                           store_last_played)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(id) DO UPDATE SET name=?2, detect_kind=?4, detect_path=?5, launch=?6, launch_args=?7,
           exe_names=?8, foreground_only=?9, installed=1, store_last_played=?11,
           -- Keep the first figure we saw: later Steam totals include time we tracked too.
           prior_minutes = CASE WHEN prior_minutes = 0 AND NOT EXISTS
             (SELECT 1 FROM sessions WHERE game_id = ?1) THEN ?10 ELSE prior_minutes END",
        params![
            g.id, g.name, g.store, g.detect.kind(), g.detect.path().to_string_lossy(),
            g.launch, g.launch_args, g.exe_names.join("|"), g.foreground_only, g.prior_minutes,
            g.store_last_played
        ],
    )?;
    Ok(())
}
