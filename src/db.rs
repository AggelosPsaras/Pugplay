use crate::minecraft;
use crate::model::{Detect, Game};
use crate::news::{Check, Item};
use crate::size::Count;
use crate::tracker::Event;
use chrono::{Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension, Result, TransactionBehavior};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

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

/// Time spent in one Roblox game.
#[derive(Debug, Clone, PartialEq)]
pub struct RobloxPlayed {
    pub universe: u64,
    /// None until it could be looked up.
    pub name: Option<String>,
    /// The icon's address.
    pub icon: Option<String>,
    pub active: i64,
    pub last_played: i64,
}

/// A group of games the player made.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub id: i64,
    pub name: String,
    /// Every game in it, also those that are ignored or not installed right now.
    pub games: Vec<String>,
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
    pub hero: Hero,
    pub favorite: bool,
}

/// Large art for the top of the library, as file names in the covers folder.
/// Kept apart from `Art` so older versions of PugPlay can use the same database.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hero {
    pub art: Option<String>,
    pub logo: Option<String>,
    /// When we last looked online.
    pub checked: i64,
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
        let mut db = Self::init(Connection::open(path)?)?;
        db.upgrade(path);
        Ok(db)
    }

    /// Instances used to be separate games. If any are left, back up and then
    /// merge them. Should either fail, nothing changes and the next start tries again.
    fn upgrade(&mut self, path: &Path) {
        if !self.old_minecraft().is_ok_and(|ids| !ids.is_empty()) {
            return;
        }
        let name = |n: u32| path.with_file_name(format!("pugplay-before-minecraft-{n}.db"));
        let Some(copy) = (1..100).map(name).find(|p| !p.exists()) else { return };
        if self.0.execute("VACUUM INTO ?1", [copy.to_string_lossy()]).is_ok() && self.merge_minecraft().is_err() {
            let _ = std::fs::remove_file(copy);
        }
    }

    fn old_minecraft(&self) -> Result<Vec<String>> {
        let mut q =
            self.0.prepare("SELECT id FROM games WHERE store IN ('Modrinth', 'CurseForge') OR id = 'minecraft:other'")?;
        let r = q.query_map([], |r| r.get(0))?;
        r.collect()
    }

    /// Moves everything from the old entries into the one Minecraft game.
    /// Sessions that overlap become one, and their time can't exceed the clock.
    pub fn merge_minecraft(&mut self) -> Result<()> {
        const OLD: &str = "(SELECT id FROM games WHERE store IN ('Modrinth', 'CurseForge') OR id = 'minecraft:other')";
        let tx = self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            &format!(
                "INSERT OR IGNORE INTO games(id, name, store, detect_kind, detect_path, installed, ignored)
                 SELECT ?1, 'Minecraft', 'Minecraft', 'minecraft', '', 0, COALESCE(MIN(ignored), 0) FROM games WHERE id IN {OLD}"
            ),
            [minecraft::ID],
        )?;
        let all: Vec<(i64, i64, i64)> = tx
            .prepare(&format!(
                "SELECT id, started_at, ended_at FROM sessions WHERE game_id = ?1 OR game_id IN {OLD} ORDER BY started_at, id"
            ))?
            .query_map([minecraft::ID], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_>>()?;
        let mut groups: Vec<(i64, i64, Vec<i64>)> = vec![];
        for (id, start, end) in all {
            match groups.last_mut() {
                Some((_, last, ids)) if start < *last => {
                    *last = end.max(*last);
                    ids.push(id);
                }
                _ => groups.push((start, end, vec![id])),
            }
        }
        for (start, end, ids) in groups {
            // The smallest id stays, so newer sessions still have larger ones.
            let keep = *ids.iter().min().unwrap();
            tx.execute("UPDATE sessions SET game_id = ?2, started_at = ?3, ended_at = ?4 WHERE id = ?1", params![keep, minecraft::ID, start, end])?;
            if ids.len() == 1 {
                continue;
            }
            let mut days: BTreeMap<String, (i64, i64)> = BTreeMap::new();
            for id in &ids {
                let mut q = tx.prepare("SELECT day, open_secs, active_secs FROM session_days WHERE session_id = ?1")?;
                for r in q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
                    let (day, open, active): (String, i64, i64) = r?;
                    let d = days.entry(day).or_default();
                    *d = (d.0 + open, d.1 + active);
                }
                tx.execute("DELETE FROM session_days WHERE session_id = ?1", [id])?;
                if *id != keep {
                    tx.execute("DELETE FROM sessions WHERE id = ?1", [id])?;
                }
            }
            let clock = split_days(start, end);
            for (day, (open, active)) in days {
                let open = open.min(clock.get(&day).copied().unwrap_or(0));
                tx.execute("INSERT INTO session_days VALUES(?1, ?2, ?3, ?4)", params![keep, day, open, active.min(open)])?;
            }
        }
        for sql in [
            "INSERT OR IGNORE INTO covers SELECT ?1, file, custom FROM covers WHERE game_id IN OLD ORDER BY rowid DESC LIMIT 1",
            "INSERT OR IGNORE INTO art SELECT ?1, cover, banner, checked FROM art WHERE game_id IN OLD AND cover IS NOT NULL LIMIT 1",
            "DELETE FROM covers WHERE game_id IN OLD AND game_id <> ?1",
            "DELETE FROM art WHERE game_id IN OLD AND game_id <> ?1",
            "DELETE FROM games WHERE id IN OLD AND id <> ?1",
        ] {
            tx.execute(&sql.replace("OLD", OLD), [minecraft::ID])?;
        }
        tx.commit()
    }

    pub fn counts(&self) -> Result<HashMap<String, Count>> {
        let mut q = self.0.prepare("SELECT game_id, bytes, version, at FROM sizes")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, Count { bytes: r.get(1)?, version: r.get(2)?, at: r.get(3)? })))?;
        r.collect()
    }

    /// Saves a count, or forgets it so the game is counted again.
    pub fn set_count(&self, id: &str, c: Option<&Count>) -> Result<()> {
        match c {
            Some(c) => self.0.execute("INSERT OR REPLACE INTO sizes VALUES(?1, ?2, ?3, ?4)", params![id, c.bytes, c.version, c.at])?,
            None => self.0.execute("DELETE FROM sizes WHERE game_id = ?1", [id])?,
        };
        Ok(())
    }

    /// Install folders the player chose.
    pub fn folders(&self) -> Result<HashMap<String, PathBuf>> {
        let mut q = self.0.prepare("SELECT game_id, path FROM game_folders")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?))))?;
        r.collect()
    }

    pub fn set_folder(&self, id: &str, path: &Path) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO game_folders VALUES(?1, ?2)", params![id, path.to_string_lossy()])?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.0.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO settings VALUES(?1, ?2)", [key, value])?;
        Ok(())
    }

    /// A Roblox game's name and icon, and when they were looked up.
    pub fn roblox_game(&self, universe: u64) -> Option<(crate::roblox::Info, i64)> {
        let mut q = self.0.prepare("SELECT name, icon, at FROM roblox_games WHERE universe = ?1").ok()?;
        q.query_row([universe as i64], |r| Ok((crate::roblox::Info { name: r.get(0)?, icon: r.get(1)? }, r.get(2)?))).ok()
    }

    pub fn save_roblox_game(&self, universe: u64, i: &crate::roblox::Info, at: i64) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO roblox_games VALUES(?1, ?2, ?3, ?4)", params![universe as i64, i.name, i.icon, at])?;
        Ok(())
    }

    /// Every Roblox game played, the most played first.
    pub fn roblox_played(&self) -> Result<Vec<RobloxPlayed>> {
        let mut q = self.0.prepare(
            "SELECT t.universe, g.name, g.icon, SUM(t.active_secs), MAX(t.last_played)
             FROM roblox_time t LEFT JOIN roblox_games g ON g.universe = t.universe
             GROUP BY t.universe ORDER BY 4 DESC, 5 DESC",
        )?;
        let r = q.query_map([], |r| {
            Ok(RobloxPlayed {
                universe: r.get::<_, i64>(0)? as u64, name: r.get(1)?, icon: r.get(2)?,
                active: r.get(3)?, last_played: r.get(4)?,
            })
        })?;
        r.collect()
    }

    /// Forgets one Roblox game. Its time stays in Roblox's total.
    pub fn delete_roblox_game(&mut self, universe: u64) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM roblox_time WHERE universe = ?1", [universe as i64])?;
        tx.execute("DELETE FROM roblox_games WHERE universe = ?1", [universe as i64])?;
        tx.commit()
    }

    /// The database's own file, unless it is only in memory.
    pub fn file(&self) -> Option<PathBuf> {
        self.0.path().filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    /// When a scan for installed games last finished.
    pub fn last_scan(&self) -> Option<i64> {
        self.setting("last_scan").ok()??.parse().ok()
    }

    pub fn set_last_scan(&self, at: i64) -> Result<()> {
        self.set_setting("last_scan", &at.to_string())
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
             -- Public names and icons of Roblox games, so each is rarely looked up twice.
             CREATE TABLE IF NOT EXISTS roblox_games(
               universe INTEGER PRIMARY KEY, name TEXT NOT NULL, icon TEXT, at INTEGER NOT NULL);
             -- How much of a Roblox session was spent in each game.
             CREATE TABLE IF NOT EXISTS roblox_time(
               session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               universe INTEGER NOT NULL, active_secs INTEGER NOT NULL, last_played INTEGER NOT NULL,
               PRIMARY KEY(session_id, universe));
             CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS sizes(
               game_id TEXT PRIMARY KEY REFERENCES games(id), bytes INTEGER, version TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS game_folders(game_id TEXT PRIMARY KEY REFERENCES games(id), path TEXT NOT NULL);
             -- Pictures found automatically. A custom cover goes before these.
             CREATE TABLE IF NOT EXISTS favorites(game_id TEXT PRIMARY KEY REFERENCES games(id));
             -- Ids are never used again, so a remembered tab can't open another group.
             CREATE TABLE IF NOT EXISTS game_groups(
               id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, place INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS group_games(
               group_id INTEGER NOT NULL REFERENCES game_groups(id) ON DELETE CASCADE,
               game_id TEXT NOT NULL REFERENCES games(id), PRIMARY KEY(group_id, game_id));
             CREATE TABLE IF NOT EXISTS heroes(
               game_id TEXT PRIMARY KEY REFERENCES games(id), art TEXT, logo TEXT, checked INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS news(
               game_id TEXT NOT NULL REFERENCES games(id), key TEXT NOT NULL, title TEXT NOT NULL, url TEXT NOT NULL,
               date INTEGER NOT NULL, source TEXT NOT NULL, excerpt TEXT NOT NULL, patch INTEGER NOT NULL,
               seen INTEGER NOT NULL, PRIMARY KEY(game_id, key));
             -- When each game's news was looked for, and whether that worked.
             CREATE TABLE IF NOT EXISTS news_checks(
               game_id TEXT PRIMARY KEY REFERENCES games(id), ok INTEGER NOT NULL, next INTEGER NOT NULL, error TEXT);
             CREATE TABLE IF NOT EXISTS art(
               game_id TEXT PRIMARY KEY REFERENCES games(id), cover TEXT, banner TEXT, checked INTEGER NOT NULL);",
        )?;
        for (column, kind) in [
            ("store_last_played", "INTEGER NOT NULL DEFAULT 0"),
            ("store_size", "INTEGER NOT NULL DEFAULT 0"),
            ("version", "TEXT NOT NULL DEFAULT ''"),
        ] {
            if c.prepare(&format!("SELECT {column} FROM games")).is_err() {
                // If another copy adds it at the same moment, that's just as good.
                let _ = c.execute(&format!("ALTER TABLE games ADD COLUMN {column} {kind}"), []);
            }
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
        self.list("AND ignored = 0")
    }

    /// Installed games, including ignored ones.
    pub fn installed(&self) -> Result<Vec<Game>> {
        self.list("")
    }

    fn list(&self, only: &str) -> Result<Vec<Game>> {
        let mut q = self.0.prepare(&format!(
            "SELECT id,name,store,detect_kind,detect_path,launch,launch_args,exe_names,foreground_only,prior_minutes,
                    store_last_played,store_size,version
             FROM games WHERE installed = 1 {only} ORDER BY store, name COLLATE NOCASE"
        ))?;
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
                store_size: r.get(11)?,
                version: r.get(12)?,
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
        let mut heroes = self.heroes()?;
        let favorites = self.favorites()?;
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
                    favorite: favorites.contains(&game.id),
                    hero: heroes.remove(&game.id).unwrap_or_default(),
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

    pub fn set_favorite(&self, id: &str, on: bool) -> Result<()> {
        self.0.execute(if on { "INSERT OR IGNORE INTO favorites VALUES(?1)" } else { "DELETE FROM favorites WHERE game_id = ?1" }, [id])?;
        Ok(())
    }

    pub fn favorites(&self) -> Result<HashSet<String>> {
        let mut q = self.0.prepare("SELECT game_id FROM favorites")?;
        let r = q.query_map([], |r| r.get(0))?;
        r.collect()
    }

    /// Replaces a game's news. What was seen stays seen, and so does
    /// everything that was already out the first time.
    pub fn save_news(&self, id: &str, items: &[Item], now: i64) -> Result<()> {
        let tx = self.0.unchecked_transaction()?;
        let first = !tx.prepare("SELECT 1 FROM news_checks WHERE game_id = ?1 AND ok > 0")?.exists([id])?;
        let seen = {
            let mut q = tx.prepare("SELECT key FROM news WHERE game_id = ?1 AND seen = 1")?;
            let r = q.query_map([id], |r| r.get::<_, String>(0))?;
            r.collect::<Result<HashSet<_>>>()?
        };
        // An empty answer is no reason to forget the old news.
        if !items.is_empty() {
            tx.execute("DELETE FROM news WHERE game_id = ?1", [id])?;
        }
        for i in items {
            tx.execute(
                "INSERT OR IGNORE INTO news VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![id, i.key, i.title, i.url, i.date.min(now), i.source, i.excerpt, i.patch, first || seen.contains(&i.key)],
            )?;
        }
        tx.execute("INSERT OR REPLACE INTO news_checks VALUES(?1, ?2, ?3, NULL)", params![id, now, now + crate::news::EVERY])?;
        tx.commit()
    }

    /// Keeps the news there is, and when it was last updated.
    pub fn news_failed(&self, id: &str, error: &str, next: i64) -> Result<()> {
        self.0.execute(
            "INSERT INTO news_checks VALUES(?1, 0, ?2, ?3) ON CONFLICT DO UPDATE SET next = ?2, error = ?3",
            params![id, next, error],
        )?;
        Ok(())
    }

    pub fn news_checks(&self) -> Result<HashMap<String, Check>> {
        let mut q = self.0.prepare("SELECT game_id, ok, next, error FROM news_checks")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, Check { ok: r.get(1)?, next: r.get(2)?, error: r.get(3)? })))?;
        r.collect()
    }

    /// All saved news with its game and whether it was seen, newest first.
    pub fn news(&self) -> Result<Vec<(String, Item, bool)>> {
        let mut q = self.0.prepare(
            "SELECT game_id, key, title, url, date, source, excerpt, patch, seen FROM news ORDER BY date DESC, game_id, key",
        )?;
        let r = q.query_map([], |r| {
            let item = Item {
                key: r.get(1)?, title: r.get(2)?, url: r.get(3)?, date: r.get(4)?,
                source: r.get(5)?, excerpt: r.get(6)?, patch: r.get(7)?,
            };
            Ok((r.get(0)?, item, r.get(8)?))
        })?;
        r.collect()
    }

    /// Whoever saw a patch is up to date, so everything older of that game counts as seen too.
    pub fn see_news(&self, id: &str, key: &str) -> Result<()> {
        self.0.execute(
            "UPDATE news SET seen = 1 WHERE game_id = ?1 AND (key = ?2 OR date <=
               (SELECT date FROM news WHERE game_id = ?1 AND key = ?2 AND patch = 1))",
            [id, key],
        )?;
        Ok(())
    }

    /// The player's groups, in their order.
    pub fn groups(&self) -> Result<Vec<Group>> {
        let mut q = self.0.prepare("SELECT id, name FROM game_groups ORDER BY place, id")?;
        let r = q.query_map([], |r| Ok(Group { id: r.get(0)?, name: r.get(1)?, games: vec![] }))?;
        let mut all = r.collect::<Result<Vec<_>>>()?;
        let mut q = self.0.prepare("SELECT game_id FROM group_games WHERE group_id = ?1 ORDER BY rowid")?;
        for g in &mut all {
            g.games = q.query_map([g.id], |r| r.get(0))?.collect::<Result<_>>()?;
        }
        Ok(all)
    }

    /// Makes a group, last in the row, with these games in it. Returns its id.
    pub fn add_group(&mut self, name: &str, games: &[String]) -> Result<i64> {
        let tx = self.0.transaction()?;
        tx.execute("INSERT INTO game_groups(name, place) SELECT ?1, COALESCE(MAX(place), -1) + 1 FROM game_groups", [name])?;
        let id = tx.last_insert_rowid();
        put_in_group(&tx, id, games, true)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn rename_group(&self, id: i64, name: &str) -> Result<()> {
        self.0.execute("UPDATE game_groups SET name = ?2 WHERE id = ?1", params![id, name])?;
        Ok(())
    }

    /// Only the group goes. Its games stay in the library.
    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM game_groups WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Brings a deleted group back as it was. `order` is the row it belongs in.
    pub fn restore_group(&mut self, g: &Group, order: &[i64]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("INSERT OR IGNORE INTO game_groups(id, name, place) VALUES(?1, ?2, 0)", params![g.id, g.name])?;
        put_in_group(&tx, g.id, &g.games, true)?;
        place_groups(&tx, order)?;
        tx.commit()
    }

    /// Adds games to a group, or takes them out.
    pub fn set_in_group(&mut self, id: i64, games: &[String], on: bool) -> Result<()> {
        let tx = self.0.transaction()?;
        put_in_group(&tx, id, games, on)?;
        tx.commit()
    }

    pub fn order_groups(&mut self, order: &[i64]) -> Result<()> {
        let tx = self.0.transaction()?;
        place_groups(&tx, order)?;
        tx.commit()
    }

    pub fn heroes(&self) -> Result<HashMap<String, Hero>> {
        let mut q = self.0.prepare("SELECT game_id, art, logo, checked FROM heroes")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, Hero { art: r.get(1)?, logo: r.get(2)?, checked: r.get(3)? })))?;
        r.collect()
    }

    pub fn set_hero(&self, id: &str, h: &Hero) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO heroes(game_id, art, logo, checked) VALUES(?1, ?2, ?3, ?4)",
            params![id, h.art, h.logo, h.checked],
        )?;
        Ok(())
    }

    /// Ask SteamGridDB again about everything still missing, such as after a new key.
    pub fn retry_art(&self) -> Result<()> {
        self.0.execute("UPDATE art SET checked = 0 WHERE cover IS NULL OR banner IS NULL", [])?;
        self.0.execute("UPDATE heroes SET checked = 0 WHERE art IS NULL OR logo IS NULL", [])?;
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

    /// How long the current session has been open, or 0 if it only just started.
    pub fn session_open(&self, game: &str, now: i64) -> Result<i64> {
        let Some((id, _, end)) = self.latest(game)? else { return Ok(0) };
        if now - end > RESUME {
            return Ok(0);
        }
        self.0.query_row("SELECT COALESCE(SUM(open_secs), 0) FROM session_days WHERE session_id = ?1", [id], |r| r.get(0))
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
                Event::Part { game, part, at, active } => {
                    let Some((id, _, _)) = self.latest(game)? else { continue };
                    self.0.execute(
                        "INSERT INTO roblox_time VALUES(?1, ?2, ?3, ?4)
                         ON CONFLICT DO UPDATE SET active_secs = active_secs + ?3, last_played = MAX(last_played, ?4)",
                        params![id, *part as i64, active, at],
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

fn put_in_group(c: &Connection, id: i64, games: &[String], on: bool) -> Result<()> {
    let mut q = c.prepare(if on {
        "INSERT OR IGNORE INTO group_games VALUES(?1, ?2)"
    } else {
        "DELETE FROM group_games WHERE group_id = ?1 AND game_id = ?2"
    })?;
    for g in games {
        q.execute(params![id, g])?;
    }
    Ok(())
}

/// Groups that aren't listed, such as one made a moment ago, go last.
fn place_groups(c: &Connection, order: &[i64]) -> Result<()> {
    c.execute("UPDATE game_groups SET place = place + ?1", [order.len() as i64])?;
    for (i, id) in order.iter().enumerate() {
        c.execute("UPDATE game_groups SET place = ?2 WHERE id = ?1", params![id, i as i64])?;
    }
    Ok(())
}

/// A group's name without spaces around it. An error says what is wrong with it.
/// `id` is the group being renamed, which may keep its own name.
pub fn group_name(name: &str, groups: &[Group], id: Option<i64>) -> std::result::Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Give the group a name".into());
    }
    if name.chars().count() > 40 {
        return Err("That name is too long. Use 40 characters or fewer.".into());
    }
    let same = |other: &str| other.to_lowercase() == name.to_lowercase();
    if same("All") || same("Favorites") || groups.iter().any(|g| Some(g.id) != id && same(&g.name)) {
        return Err(format!("There is already a group called {name}"));
    }
    Ok(name)
}

/// Seconds of a stretch of time that fall on each local day.
fn split_days(start: i64, end: i64) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    let mut t = start;
    while t < end {
        let midnight = Local
            .timestamp_opt(t, 0)
            .single()
            .and_then(|d| d.date_naive().succ_opt()?.and_hms_opt(0, 0, 0)?.and_local_timezone(Local).earliest())
            .map_or(end, |d| d.timestamp());
        let next = midnight.clamp(t + 1, end);
        *out.entry(local_day(t)).or_insert(0) += next - t;
        t = next;
    }
    out
}

fn upsert(c: &Connection, g: &Game) -> Result<()> {
    c.execute(
        "INSERT INTO games(id,name,store,detect_kind,detect_path,launch,launch_args,exe_names,foreground_only,prior_minutes,
                           store_last_played,store_size,version)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
         ON CONFLICT(id) DO UPDATE SET name=?2, detect_kind=?4, detect_path=?5, launch=?6, launch_args=?7,
           exe_names=?8, foreground_only=?9, installed=1, store_last_played=?11,
           store_size=?12, version=?13,
           -- Keep the first figure we saw: later Steam totals include time we tracked too.
           prior_minutes = CASE WHEN prior_minutes = 0 AND NOT EXISTS
             (SELECT 1 FROM sessions WHERE game_id = ?1) THEN ?10 ELSE prior_minutes END",
        params![
            g.id, g.name, g.store, g.detect.kind(), g.detect.path().to_string_lossy(),
            g.launch, g.launch_args, g.exe_names.join("|"), g.foreground_only, g.prior_minutes,
            g.store_last_played, g.store_size, g.version
        ],
    )?;
    Ok(())
}
