//! Finds cover art: Steam's own files on this PC first, then a cover provider.
//! Every picture is saved in PugPlay's covers folder.
//!
//! Pictures found here go in the `art` table. Custom covers live in `covers`,
//! which nothing in this file writes to, so they can't be overwritten.

use crate::db::{Art, Db, Hero};
use crate::model::Game;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Look again this long after finding nothing.
const RETRY: i64 = 7 * 86400;
const MAX_BYTES: u64 = 15 * 1024 * 1024;

/// The file type, going by the contents and not the name.
pub fn image_ext(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        d if d.len() > 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" => Some("webp"),
        _ => None,
    }
}

/// One of Steam's own pictures. Newer ones sit in a folder with a random name.
pub fn steam_file(steam: &Path, appid: &str, shape: Shape) -> Option<PathBuf> {
    let names: &[&str] = match shape {
        Shape::Cover => &["library_600x900.jpg", "library_capsule.jpg"],
        Shape::Banner => &["header.jpg", "library_header.jpg"],
        Shape::Hero => &["library_hero.jpg"],
        Shape::Logo => &["logo.png"],
    };
    let dir = steam.join("appcache/librarycache").join(appid);
    let mut dirs = vec![dir.clone()];
    dirs.extend(fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    names.iter().find_map(|n| dirs.iter().map(|d| d.join(n)).find(|p| p.is_file()))
}

#[derive(Debug, PartialEq)]
pub enum Error {
    BadKey,
    /// Offline, blocked or busy: worth trying again later.
    Unavailable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::BadKey => write!(f, "SteamGridDB didn't accept that key"),
            Error::Unavailable(e) => write!(f, "Couldn't get covers from SteamGridDB ({e})"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// 2:3, for the library.
    Cover,
    /// Wide, for thumbnails.
    Banner,
    /// Very wide, without the game's name, for the top of the library.
    Hero,
    /// The game's name as a see-through picture.
    Logo,
}

/// The game to find pictures for.
pub struct Query {
    pub steam_id: Option<String>,
    pub name: String,
}

pub struct Choice {
    pub url: String,
    /// A smaller version for choosing from.
    pub thumb: String,
}

/// Somewhere covers come from. To use another server, implement this and
/// return it from `provider()` in the app's commands.rs.
pub trait CoverProvider {
    /// Whether the service can be used, for example that it accepts the key.
    fn check(&self) -> Result<(), Error>;
    /// Pictures for this game, best first. Empty if there is no good match.
    fn options(&self, game: &Query, shape: Shape) -> Result<Vec<Choice>, Error>;
    /// Fetches a `url` or `thumb` from `options`.
    fn download(&self, url: &str) -> Result<Vec<u8>, Error>;
}

pub struct SteamGridDb {
    agent: ureq::Agent,
    base: String,
    key: String,
    /// Search results, so a cover and a banner need only one search.
    ids: Mutex<HashMap<String, Option<i64>>>,
}

impl SteamGridDb {
    pub fn new(key: &str) -> Self {
        Self::at("https://www.steamgriddb.com/api/v2", key)
    }

    pub fn at(base: &str, key: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .into();
        SteamGridDb { agent, base: base.into(), key: key.into(), ids: Default::default() }
    }

    /// The `data` list of an answer. Empty if there is no such game.
    fn get(&self, path: &str) -> Result<Vec<Value>, Error> {
        let mut r = self
            .agent
            .get(format!("{}{path}", self.base))
            .header("Authorization", format!("Bearer {}", self.key))
            .call()
            .map_err(offline)?;
        match r.status().as_u16() {
            200 => {}
            401 | 403 => return Err(Error::BadKey),
            404 => return Ok(vec![]),
            s => return Err(Error::Unavailable(format!("error {s}"))),
        }
        let body = r.body_mut().read_to_vec().map_err(offline)?;
        let v: Value = serde_json::from_slice(&body).map_err(|e| Error::Unavailable(e.to_string()))?;
        Ok(v["data"].as_array().cloned().unwrap_or_default())
    }

    /// The game's number on SteamGridDB, if a result really has this name.
    fn search(&self, name: &str) -> Result<Option<i64>, Error> {
        if let Some(id) = self.ids.lock().unwrap_or_else(|e| e.into_inner()).get(name) {
            return Ok(*id);
        }
        let found = self.get(&format!("/search/autocomplete/{}", encode(name)))?;
        let title = |v: &Value| v["name"].as_str().unwrap_or("").to_string();
        let best = found
            .iter()
            .find(|v| letters(&title(v)) == letters(name))
            .or_else(|| found.iter().find(|v| same_game(&title(v), name)))
            .and_then(|v| v["id"].as_i64());
        self.ids.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into(), best);
        Ok(best)
    }

    fn trusted(&self, url: &str) -> bool {
        let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
        host.ends_with(".steamgriddb.com") || url.starts_with(&self.base)
    }
}

impl CoverProvider for SteamGridDb {
    fn check(&self) -> Result<(), Error> {
        self.get("/search/autocomplete/minecraft").map(|_| ())
    }

    fn options(&self, game: &Query, shape: Shape) -> Result<Vec<Choice>, Error> {
        let of = match &game.steam_id {
            Some(id) => format!("steam/{id}"),
            None => match self.search(&game.name)? {
                Some(n) => format!("game/{n}"),
                None => return Ok(vec![]),
            },
        };
        let (kind, only) = match shape {
            Shape::Cover => ("grids", "dimensions=600x900&"),
            Shape::Banner => ("grids", "dimensions=460x215,920x430&"),
            Shape::Hero => ("heroes", "dimensions=1920x620&"),
            Shape::Logo => ("logos", "mimes=image/png&"),
        };
        let list = self.get(&format!("/{kind}/{of}?{only}types=static&nsfw=false&humor=false"))?;
        Ok(list
            .iter()
            .filter_map(|v| {
                let url = v["url"].as_str().filter(|u| self.trusted(u))?;
                let thumb = v["thumb"].as_str().filter(|u| self.trusted(u)).unwrap_or(url);
                Some(Choice { url: url.into(), thumb: thumb.into() })
            })
            .collect())
    }

    fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        if !self.trusted(url) {
            return Err(Error::Unavailable("that picture isn't on SteamGridDB".into()));
        }
        // The key is only for the API, so it isn't sent here.
        let mut r = self.agent.get(url).call().map_err(offline)?;
        match r.status().as_u16() {
            200 => r.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(offline),
            s => Err(Error::Unavailable(format!("error {s}"))),
        }
    }
}

fn offline(e: ureq::Error) -> Error {
    Error::Unavailable(e.to_string())
}

fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// "TFT: Teamfight Tactics" is Teamfight Tactics, but "Portal 2" isn't Portal
/// and "Minecraft Dungeons" isn't Minecraft.
pub fn same_game(a: &str, b: &str) -> bool {
    let (a, b) = (letters(a), letters(b));
    let digits = |s: &str| s.chars().filter(|c| c.is_numeric()).collect::<String>();
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    a == b || (short.len() >= 4 && long.contains(short.as_str()) && short.len() * 4 >= long.len() * 3 && digits(&a) == digits(&b))
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// What to search for.
pub fn query(g: &Game) -> Query {
    let name = g.name.replace(['®', '™', '©'], "").split_whitespace().collect::<Vec<_>>().join(" ");
    Query { steam_id: g.id.strip_prefix("steam:").map(String::from), name }
}

/// Letters and digits only, so an id is safe as a file name.
pub fn safe_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(60).collect()
}

/// Where pictures come from and go to.
pub struct Finder<'a> {
    pub db: &'a dyn Fn(&mut dyn FnMut(&Db)),
    pub dir: &'a Path,
    pub steam: Option<&'a Path>,
    pub online: Option<&'a dyn CoverProvider>,
    pub now: i64,
}

impl Finder<'_> {
    /// Saves under a new name each time, so the window never shows an old picture.
    fn save(&self, id: &str, shape: Shape, data: &[u8]) -> Option<String> {
        let (start, kind) = match shape {
            Shape::Cover => ("art", "tall"),
            Shape::Banner => ("art", "wide"),
            Shape::Hero => ("hero", "art"),
            Shape::Logo => ("hero", "logo"),
        };
        let name = format!("{start}-{}-{kind}-{}.{}", safe_name(id), self.now, image_ext(data)?);
        fs::write(self.dir.join(&name), data).ok()?;
        Some(name)
    }

    fn from_steam(&self, g: &Game, shape: Shape) -> Option<String> {
        let file = steam_file(self.steam?, g.id.strip_prefix("steam:")?, shape)?;
        self.save(&g.id, shape, &fs::read(file).ok()?)
    }

    fn from_online(&self, g: &Game, shape: Shape) -> Result<Option<String>, Error> {
        let Some(p) = self.online else { return Ok(None) };
        let mut failed = None;
        for c in p.options(&query(g), shape)?.iter().take(3) {
            match p.download(&c.url) {
                Ok(d) => {
                    if let Some(f) = self.save(&g.id, shape, &d) {
                        return Ok(Some(f));
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        // There was a match but it couldn't be fetched, which isn't the same as no match.
        failed.map_or(Ok(None), Err)
    }

    /// Fills in missing art for every game in the library. `changed` is called after each new picture.
    pub fn find_all(&self, changed: &dyn Fn()) -> Result<(), Error> {
        let (mut games, mut known) = (vec![], HashMap::new());
        (self.db)(&mut |d| {
            games = d.games().unwrap_or_default();
            known = d.art().unwrap_or_default();
        });
        let there = |f: &Option<String>| f.clone().filter(|f| self.dir.join(f).is_file());
        let mut todo = vec![];
        for g in games.clone() {
            let old: Art = known.remove(&g.id).unwrap_or_default();
            let art = Art {
                cover: there(&old.cover).or_else(|| self.from_steam(&g, Shape::Cover)),
                banner: there(&old.banner).or_else(|| self.from_steam(&g, Shape::Banner)),
                checked: old.checked,
            };
            if art != old {
                self.store(&g.id, &art);
                changed();
            }
            if (art.cover.is_none() || art.banner.is_none()) && self.now - art.checked > RETRY {
                todo.push((g, art));
            }
        }
        let online = || -> Result<(), Error> {
            if self.online.is_none() {
                return Ok(());
            }
            for (g, mut art) in todo {
                if art.cover.is_none() {
                    art.cover = self.from_online(&g, Shape::Cover)?;
                }
                if art.banner.is_none() {
                    art.banner = self.from_online(&g, Shape::Banner)?;
                }
                art.checked = self.now;
                self.store(&g.id, &art);
                changed();
            }
            Ok(())
        };
        let covers = online();
        // Last, so every cover is there first. Steam's files don't need the internet.
        let heroes = self.find_heroes(games, changed);
        self.sweep();
        covers.and(heroes)
    }

    fn find_heroes(&self, games: Vec<Game>, changed: &dyn Fn()) -> Result<(), Error> {
        let mut known = HashMap::new();
        (self.db)(&mut |d| known = d.heroes().unwrap_or_default());
        let there = |f: &Option<String>| f.clone().filter(|f| self.dir.join(f).is_file());
        let mut todo = vec![];
        for g in games {
            let old: Hero = known.remove(&g.id).unwrap_or_default();
            let hero = Hero {
                art: there(&old.art).or_else(|| self.from_steam(&g, Shape::Hero)),
                logo: there(&old.logo).or_else(|| self.from_steam(&g, Shape::Logo)),
                checked: old.checked,
            };
            if hero != old {
                self.store_hero(&g.id, &hero);
                changed();
            }
            if (hero.art.is_none() || hero.logo.is_none()) && self.now - hero.checked > RETRY {
                todo.push((g, hero));
            }
        }
        if self.online.is_none() {
            return Ok(());
        }
        for (g, mut hero) in todo {
            if hero.art.is_none() {
                hero.art = self.from_online(&g, Shape::Hero)?;
            }
            if hero.logo.is_none() {
                hero.logo = self.from_online(&g, Shape::Logo)?;
            }
            hero.checked = self.now;
            self.store_hero(&g.id, &hero);
            changed();
        }
        Ok(())
    }

    /// Looks again for one game. Keeps what it had if the search fails, and
    /// leaves it without a picture if there is no good match.
    pub fn refresh(&self, g: &Game) -> Result<bool, Error> {
        let find = |shape| match self.from_steam(g, shape) {
            Some(f) => Ok(Some(f)),
            None => self.from_online(g, shape),
        };
        let art = Art { cover: find(Shape::Cover)?, banner: find(Shape::Banner)?, checked: self.now };
        self.store(&g.id, &art);
        // The large art is extra: keep the old one if it can't be fetched now.
        if let (Ok(art), Ok(logo)) = (find(Shape::Hero), find(Shape::Logo)) {
            self.store_hero(&g.id, &Hero { art, logo, checked: self.now });
        }
        self.sweep();
        Ok(art.cover.is_some())
    }

    fn store(&self, id: &str, art: &Art) {
        (self.db)(&mut |d| drop(d.set_art(id, art)));
    }

    fn store_hero(&self, id: &str, hero: &Hero) {
        (self.db)(&mut |d| drop(d.set_hero(id, hero)));
    }

    /// Deletes found pictures no game uses any more. Custom covers have other names.
    fn sweep(&self) {
        let mut used: Option<HashSet<String>> = None;
        (self.db)(&mut |d| {
            let (Ok(art), Ok(heroes)) = (d.art(), d.heroes()) else { return };
            let art = art.into_values().flat_map(|a| [a.cover, a.banner]);
            used = Some(art.chain(heroes.into_values().flat_map(|h| [h.art, h.logo])).flatten().collect());
        });
        let Some(used) = used else { return };
        for e in fs::read_dir(self.dir).into_iter().flatten().flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            if ["art-", "hero-", "grid-", "steam-"].iter().any(|p| f.starts_with(p)) && !used.contains(&f) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}
