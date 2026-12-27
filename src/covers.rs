//! Finds cover art: Steam's own files on this PC first, then SteamGridDB.
//! Every picture is saved in PugPlay's covers folder.

use crate::db::{Art, Db};
use crate::matcher::norm;
use crate::model::Game;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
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

/// Steam's tall cover and wide banner. Newer ones sit in a folder with a random name.
pub fn steam_files(steam: &Path, appid: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let dir = steam.join("appcache/librarycache").join(appid);
    let mut dirs = vec![dir.clone()];
    dirs.extend(fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    let find = |names: &[&str]| {
        names.iter().find_map(|n| dirs.iter().map(|d| d.join(n)).find(|p| p.is_file()))
    };
    (find(&["library_600x900.jpg", "library_capsule.jpg"]), find(&["header.jpg", "library_header.jpg"]))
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

pub struct SteamGridDb {
    agent: ureq::Agent,
    base: String,
    key: String,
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
        SteamGridDb { agent, base: base.into(), key: key.into() }
    }

    /// The `data` list of an answer. Empty if there is no such game.
    fn get(&self, path: &str) -> Result<Vec<Value>, Error> {
        let off = |e: ureq::Error| Error::Unavailable(e.to_string());
        let mut r = self
            .agent
            .get(format!("{}{path}", self.base))
            .header("Authorization", format!("Bearer {}", self.key))
            .call()
            .map_err(off)?;
        match r.status().as_u16() {
            200 => {}
            401 | 403 => return Err(Error::BadKey),
            404 => return Ok(vec![]),
            s => return Err(Error::Unavailable(format!("error {s}"))),
        }
        let body = r.body_mut().read_to_vec().map_err(off)?;
        let v: Value = serde_json::from_slice(&body).map_err(|e| Error::Unavailable(e.to_string()))?;
        Ok(v["data"].as_array().cloned().unwrap_or_default())
    }

    pub fn check_key(&self) -> Result<(), Error> {
        self.get("/search/autocomplete/minecraft").map(|_| ())
    }

    /// The game's number on SteamGridDB, if a result really has this name.
    fn search(&self, name: &str) -> Result<Option<i64>, Error> {
        let found = self.get(&format!("/search/autocomplete/{}", encode(name)))?;
        let want = letters(name);
        let title = |v: &Value| letters(v["name"].as_str().unwrap_or(""));
        let best = found.iter().find(|v| title(v) == want).or_else(|| {
            // "Teamfight Tactics" and "TFT: Teamfight Tactics" are the same; an unrelated first hit isn't.
            found.iter().find(|v| {
                let t = title(v);
                t.len() >= 4 && want.len() >= 4 && (t.contains(&want) || want.contains(&t))
            })
        });
        Ok(best.and_then(|v| v["id"].as_i64()))
    }

    /// Saves the best picture of this shape and returns its file name.
    fn picture(&self, of: &str, sizes: &str, dir: &Path, file: &str) -> Result<Option<String>, Error> {
        let list = self.get(&format!("/grids/{of}?dimensions={sizes}&types=static&nsfw=false&humor=false"))?;
        for v in list.iter().take(3) {
            let Some(url) = v["url"].as_str().filter(|u| self.trusted(u)) else { continue };
            // The key is only for the API, so it isn't sent here.
            let Ok(mut r) = self.agent.get(url).call() else { continue };
            if r.status().as_u16() != 200 {
                continue;
            }
            let Ok(data) = r.body_mut().with_config().limit(MAX_BYTES).read_to_vec() else { continue };
            let Some(ext) = image_ext(&data) else { continue };
            let name = format!("{file}.{ext}");
            if fs::write(dir.join(&name), data).is_ok() {
                return Ok(Some(name));
            }
        }
        Ok(None)
    }

    fn trusted(&self, url: &str) -> bool {
        let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or("");
        host.ends_with(".steamgriddb.com") || url.starts_with(&self.base)
    }
}

fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// What to search for. Instance names are the player's own, so they stay on this PC.
fn search_name(g: &Game) -> String {
    match g.store.as_str() {
        "Modrinth" | "CurseForge" | "Minecraft" => "Minecraft".into(),
        _ => g.name.replace(['®', '™', '©'], "").split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// Fills in missing art for every game in the library. `changed` is called after each new picture.
pub fn find_all(
    db: &dyn Fn(&mut dyn FnMut(&Db)),
    dir: &Path,
    steam: Option<&Path>,
    online: Option<&SteamGridDb>,
    now: i64,
    changed: &dyn Fn(),
) -> Result<(), Error> {
    let (mut games, mut known) = (vec![], HashMap::new());
    db(&mut |d| {
        games = d.games().unwrap_or_default();
        known = d.art().unwrap_or_default();
    });
    let there = |f: Option<String>| f.filter(|f| dir.join(f).is_file());
    let mut searched: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    let mut todo = vec![];

    for g in games {
        let old: Art = known.remove(&g.id).unwrap_or_default();
        let mut art = Art { cover: there(old.cover.clone()), banner: there(old.banner.clone()), checked: old.checked };
        if let (Some(root), Some(id)) = (steam, g.id.strip_prefix("steam:")) {
            let (cover, banner) = steam_files(root, id);
            let copy = |from: Option<PathBuf>, to: String| {
                fs::copy(from?, dir.join(&to)).ok()?;
                Some(to)
            };
            art.cover = art.cover.or_else(|| copy(cover, format!("steam-{id}.jpg")));
            art.banner = art.banner.or_else(|| copy(banner, format!("steam-{id}-wide.jpg")));
        }
        if art != old {
            db(&mut |d| drop(d.set_art(&g.id, &art)));
            changed();
        }
        if (art.cover.is_none() || art.banner.is_none()) && now - art.checked > RETRY {
            todo.push((g, art));
        }
    }

    let Some(online) = online else { return Ok(()) };
    for (g, mut art) in todo {
        let steam_id = g.id.strip_prefix("steam:");
        let what = steam_id.map_or_else(|| search_name(&g), |id| format!("steam {id}"));
        let (cover, banner) = match searched.get(&what) {
            Some(f) => f.clone(),
            None => {
                let of = match steam_id {
                    Some(id) => Some(format!("steam/{id}")),
                    None => online.search(&what)?.map(|n| format!("game/{n}")),
                };
                let file: String = norm(&what).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(60).collect();
                let f = match of {
                    Some(of) => (
                        online.picture(&of, "600x900", dir, &format!("grid-{file}"))?,
                        online.picture(&of, "460x215,920x430", dir, &format!("grid-{file}-wide"))?,
                    ),
                    None => (None, None),
                };
                searched.insert(what, f.clone());
                f
            }
        };
        art = Art { cover: art.cover.or(cover), banner: art.banner.or(banner), checked: now };
        db(&mut |d| drop(d.set_art(&g.id, &art)));
        changed();
    }
    Ok(())
}
