//! Finds out which Roblox game is being played, from the log Roblox itself
//! writes. Lines are looked at one at a time and never kept, printed or
//! passed on: they also hold server addresses. Only the place, the universe
//! and the time leave this file.

use crate::db::Db;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Roblox itself in the library.
pub const ID: &str = "roblox:player";
pub const EXE: &str = "RobloxPlayerBeta.exe";

/// Moving between places of the same game this quickly is a teleport.
const TELEPORT: i64 = 60;
/// Names and icons are looked up again after this long.
pub const FRESH: i64 = 7 * 86400;
/// The same, if Roblox had no icon ready.
pub const NO_ICON: i64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visit {
    pub place: Option<u64>,
    /// What Roblox calls a whole game, which can have many places.
    pub universe: Option<u64>,
    /// Unix time.
    pub since: i64,
}

/// Follows joins, leaves and teleports.
#[derive(Default)]
pub struct Follow {
    now: Option<Visit>,
    /// When the current place was joined.
    joined: i64,
    /// The last visit, and when it ended.
    before: Option<(Visit, i64)>,
}

fn number(text: &str, after: &str) -> Option<u64> {
    let t = text.split_once(after)?.1;
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    t[..end].parse().ok().filter(|n| *n > 0)
}

impl Follow {
    pub fn visit(&self) -> Option<Visit> {
        self.now
    }

    /// Lines look like `2026-01-31T20:29:18.861Z,1.23,c4c0,6 [Channel] text`.
    pub fn line(&mut self, line: &str) {
        let Some((head, rest)) = line.split_once(' ') else { return };
        let at = || {
            let time = head.split(',').next().unwrap_or("");
            chrono::DateTime::parse_from_rfc3339(time).map_or_else(|_| chrono::Utc::now().timestamp(), |t| t.timestamp())
        };
        // The channel has to come first, as games can write text of their own.
        let Some((channel, text)) = rest.strip_prefix('[').and_then(|r| r.split_once("] ")) else { return };
        match channel {
            // Games can print to this channel too, so it never replaces a known game.
            "FLog::Output" if text.starts_with("! Joining game '") && self.now.is_none() => {
                self.join(number(text, "' place "), None, at());
            }
            "FLog::GameJoinLoadTime" if text.starts_with("Report game_join_loadtime:") => {
                let id = |k| number(text, k);
                if id("placeid:").is_some() || id("universeid:").is_some() {
                    self.join(id("placeid:"), id("universeid:"), at());
                }
            }
            "FLog::SingleSurfaceApp"
                if ["leaveUGCGame", "returnToLuaApp", "shutDown"].iter().any(|t| text.starts_with(t)) =>
            {
                self.leave(at())
            }
            "FLog::Network"
                if text.starts_with("Time to disconnect replication data")
                    || text.starts_with("Client has been disconnected") =>
            {
                self.leave(at())
            }
            _ => {}
        }
    }

    fn join(&mut self, place: Option<u64>, universe: Option<u64>, at: i64) {
        let since = match (self.now, self.before) {
            // More about the same join.
            (Some(v), _) if v.universe.is_none() || v.universe == universe => v.since,
            _ => at,
        };
        // Teleported within the game: the time goes on.
        let since = match self.before {
            Some((v, left)) if universe.is_some() && v.universe == universe && at - left <= TELEPORT => v.since,
            _ => since,
        };
        self.joined = at;
        self.now = Some(Visit { place, universe, since });
    }

    fn leave(&mut self, at: i64) {
        if let Some(v) = self.now.take() {
            self.before = Some((v, at));
        }
    }
}

fn seconds(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Where Roblox writes its logs.
pub fn log_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Roblox\\logs")
}

/// The player logs made since Roblox started. There can be several: opening a
/// game while Roblox runs starts a second copy for a moment, with its own log.
pub fn logs(dir: &Path, started: i64) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.ends_with(".log") && n.contains("_Player_") && !n.contains("CrashHandler")
        })
        .filter(|e| e.metadata().is_ok_and(|m| seconds(m.created()) >= started - 10))
        .map(|e| e.path())
        .collect()
}

/// Reads new lines from one log. Only ever opens it for reading.
#[derive(Default)]
struct Log {
    read: u64,
    follow: Follow,
}

impl Log {
    fn poll(&mut self, path: &Path) -> std::io::Result<()> {
        let mut f = File::open(path)?;
        if f.metadata()?.len() < self.read {
            *self = Log::default();
        }
        f.seek(SeekFrom::Start(self.read))?;
        let mut new = vec![];
        f.take(64 * 1024 * 1024).read_to_end(&mut new)?;
        // A line still being written waits for the next time.
        let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        for l in new[..whole].split(|b| *b == b'\n') {
            self.follow.line(String::from_utf8_lossy(l).trim_end());
        }
        self.read += whole as u64;
        Ok(())
    }
}

#[derive(Default)]
pub struct Logs(HashMap<PathBuf, Log>);

impl Logs {
    /// `Err` if there is no log that can be read, `Ok(None)` if no game is joined.
    pub fn poll(&mut self, dir: &Path, started: i64) -> Result<Option<Visit>, ()> {
        let paths = logs(dir, started);
        self.0.retain(|p, _| paths.contains(p));
        let mut readable = false;
        for p in paths {
            readable |= self.0.entry(p.clone()).or_default().poll(&p).is_ok();
        }
        // The game joined last, if two copies are really open.
        let last = self.0.values().filter_map(|l| Some((l.follow.joined, l.follow.visit()?))).max_by_key(|(at, _)| *at);
        if readable { Ok(last.map(|(_, v)| v)) } else { Err(()) }
    }
}

/// What anyone can see about a game on Roblox's website.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub name: String,
    pub icon: Option<String>,
}

const GAMES: &str = "https://games.roblox.com/v1/games?universeIds=";
const ICONS: &str = "https://thumbnails.roblox.com/v1/games/icons?returnPolicy=PlaceHolder&size=512x512&format=Png&isCircular=false&universeIds=";
const PLACES: &str = "https://apis.roblox.com/universes/v1/places/";
const PICTURES: &str = "https://tr.rbxcdn.com/";

/// The only three addresses this file may ask, each ending in a number.
pub fn allowed(url: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    url.strip_prefix(GAMES).is_some_and(digits)
        || url.strip_prefix(ICONS).is_some_and(digits)
        || url.strip_prefix(PLACES).and_then(|u| u.strip_suffix("/universe")).is_some_and(digits)
}

/// No cookies, no login and no redirects.
fn fetch(url: &str) -> Option<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let mut r = agent.get(url).call().ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    r.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec().ok()
}

fn get(url: &str) -> Option<Value> {
    if !allowed(url) {
        return None;
    }
    serde_json::from_slice(&fetch(url)?).ok()
}

/// Where a game's icon is kept. A new icon has a new address, so a new name.
pub fn icon_file(dir: &Path, universe: u64, url: &str) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    dir.join(format!("roblox-{universe}-{:x}.png", h.finish()))
}

/// Deletes a game's icons, except one that is still in use.
pub fn remove_icons(dir: &Path, universe: u64, keep: Option<&Path>) {
    let start = format!("roblox-{universe}-");
    for f in fs::read_dir(dir).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(&start) && Some(f.path().as_path()) != keep {
            let _ = fs::remove_file(f.path());
        }
    }
}

/// Copies an icon to this PC, unless it is there already.
pub fn save_icon(dir: &Path, universe: u64, url: &str, fetch: &dyn Fn(&str) -> Option<Vec<u8>>) {
    let file = icon_file(dir, universe, url);
    if file.is_file() || !url.starts_with(PICTURES) {
        return;
    }
    let Some(data) = fetch(url).filter(|d| crate::covers::image_ext(d) == Some("png")) else { return };
    if fs::write(&file, data).is_ok() {
        remove_icons(dir, universe, Some(&file));
    }
}

/// Gets the name and icon of a game being played, and of played games that
/// have no name yet, such as after playing while Roblox's website was down.
pub fn learn(db: &Db, universe: u64, now: i64, dir: &Path) {
    let nameless = db.roblox_played().unwrap_or_default().into_iter().filter(|g| g.name.is_none()).map(|g| g.universe);
    for u in std::iter::once(universe).chain(nameless.filter(|u| *u != universe).take(10)) {
        let Some(i) = info(db, &Visit { place: None, universe: Some(u), since: now }, now) else { continue };
        if let Some(url) = i.icon {
            save_icon(dir, u, &url, &fetch);
        }
    }
}

fn entry<'a>(v: &'a Value, key: &str, universe: u64) -> Option<&'a Value> {
    v["data"].as_array()?.iter().find(|g| g[key].as_u64() == Some(universe))
}

pub fn name_in(v: &Value, universe: u64) -> Option<String> {
    let name = entry(v, "id", universe)?["name"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

pub fn icon_in(v: &Value, universe: u64) -> Option<String> {
    let url = entry(v, "targetId", universe)?["imageUrl"].as_str()?;
    // Discord takes no longer addresses than this.
    (url.starts_with(PICTURES) && url.len() <= 256).then(|| url.to_string())
}

/// Name and icon, asking Roblox only if what is saved is missing or old.
pub fn info(db: &Db, v: &Visit, now: i64) -> Option<Info> {
    // Tracking and Discord can want the same game at once. The second then finds it saved.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    info_with(db, v, now, &get)
}

pub fn info_with(db: &Db, v: &Visit, now: i64, get: &dyn Fn(&str) -> Option<Value>) -> Option<Info> {
    let universe = match (v.universe, v.place) {
        (Some(u), _) => u,
        (None, Some(p)) => get(&format!("{PLACES}{p}/universe"))?["universeId"].as_u64()?,
        _ => return None,
    };
    let saved = db.roblox_game(universe);
    if let Some((i, at)) = &saved {
        if (0..if i.icon.is_some() { FRESH } else { NO_ICON }).contains(&(now - at)) {
            return Some(i.clone());
        }
    }
    let saved = saved.map(|(i, _)| i);
    let Some(name) = get(&format!("{GAMES}{universe}")).and_then(|v| name_in(&v, universe)) else { return saved };
    let icon = get(&format!("{ICONS}{universe}")).and_then(|v| icon_in(&v, universe)).or(saved.and_then(|i| i.icon));
    let found = Info { name, icon };
    let _ = db.save_roblox_game(universe, &found, now);
    Some(found)
}
