//! How much disk space games use. Only lists folders: it never opens, changes
//! or deletes a file.

use crate::matcher::norm;
use crate::minecraft;
use crate::model::{Detect, Game};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Count again after this long, even without an update.
const WEEK: i64 = 7 * 86400;

/// A finished count. `bytes` is None if the size couldn't be found.
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub bytes: Option<i64>,
    /// The game's version at the time.
    pub version: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Folders(Vec<PathBuf>),
    /// The program sits in a shared folder, so the player has to say which one is the game's.
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown {
    Known(i64),
    Calculating,
    Unknown,
    Ask,
}

/// The store's own figure is instant but leaves out what a game downloads by
/// itself, so a count of the same version replaces it.
pub fn shown(g: &Game, count: Option<&Count>, place: &Place) -> Shown {
    if *place == Place::Ask {
        return Shown::Ask;
    }
    let counted = count.and_then(|c| c.bytes).filter(|b| *b > 0);
    match (count, counted) {
        (Some(c), Some(b)) if c.version == g.version => Shown::Known(b),
        _ if g.store_size > 0 => Shown::Known(g.store_size),
        (_, Some(b)) => Shown::Known(b),
        (Some(_), None) => Shown::Unknown,
        (None, _) => Shown::Calculating,
    }
}

pub fn due(g: &Game, count: Option<&Count>, place: &Place, now: i64) -> bool {
    *place != Place::Ask && count.map_or(true, |c| c.version != g.version || !(0..WEEK).contains(&(now - c.at)))
}

/// Told to stop part-way, for example because a game started.
#[derive(Debug, PartialEq)]
pub struct Stopped;

/// Adds up the files. Links to other places are left out, and so is anything
/// that can't be read. None if there was nothing to count.
pub fn measure(folders: &[PathBuf], stop: &mut dyn FnMut() -> bool) -> Result<Option<i64>, Stopped> {
    let real_dir = |p: &PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
    let mut todo: Vec<PathBuf> = separate(folders.to_vec()).into_iter().filter(real_dir).collect();
    let mut total = 0i64;
    while let Some(dir) = todo.pop() {
        if stop() {
            return Err(Stopped);
        }
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            // On Windows this is true for symlinks and junctions alike.
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                todo.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total += m.len() as i64;
            }
        }
    }
    Ok(Some(total).filter(|t| *t > 0))
}

fn within(inner: &str, outer: &str) -> bool {
    inner == outer || inner.strip_prefix(outer).is_some_and(|r| r.starts_with('\\'))
}

fn key(p: &Path) -> String {
    norm(&p.to_string_lossy())
}

/// Leaves out repeats and folders inside another one on the list.
pub fn separate(mut folders: Vec<PathBuf>) -> Vec<PathBuf> {
    folders.sort_by_key(|p| key(p).len());
    let mut out: Vec<PathBuf> = vec![];
    for f in folders {
        if !out.iter().any(|o| within(&key(&f), &key(o))) {
            out.push(f);
        }
    }
    out
}

/// A folder as Windows writes it: launchers mix up slashes and capitals. If it
/// is a link, this is where it leads.
pub fn tidy(p: &Path) -> String {
    let s = fs::canonicalize(p).unwrap_or_else(|_| p.into()).to_string_lossy().replace('/', "\\");
    let s = match s.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    };
    match s.get(..2) {
        Some(d) if d.ends_with(':') => d.to_uppercase() + &s[2..],
        _ => s,
    }
}

/// Total for all games, without counting a game inside another's folder twice.
pub fn total(mut games: Vec<(Vec<PathBuf>, i64)>) -> i64 {
    games.sort_by_key(|(f, _)| f.iter().map(|p| key(p).len()).min().unwrap_or(0));
    let mut seen: Vec<String> = vec![];
    let mut sum = 0;
    for (folders, bytes) in games {
        let keys: Vec<String> = folders.iter().map(|p| key(p)).collect();
        if keys.is_empty() || !keys.iter().all(|k| seen.iter().any(|s| within(k, s))) {
            sum += bytes;
        }
        seen.extend(keys);
    }
    sum
}

/// Works out which folders belong to each game.
#[derive(Default)]
pub struct Places {
    /// Desktop, Downloads, Program Files and so on.
    pub shared: Vec<PathBuf>,
    /// Data folders of the installed Minecraft launchers.
    pub minecraft: Vec<PathBuf>,
    /// Folders the player chose, by game id.
    pub chosen: HashMap<String, PathBuf>,
    pub games: Vec<Game>,
}

impl Places {
    pub fn of(&self, g: &Game) -> Place {
        if g.id == minecraft::ID {
            return Place::Folders(separate(self.minecraft.clone()));
        }
        if let Some(p) = self.chosen.get(&g.id) {
            return Place::Folders(vec![p.clone()]);
        }
        match &g.detect {
            // Roblox Studio installs next to the player but isn't the game.
            Detect::Folder(p) if g.store == "Roblox" => Place::Folders(crate::scan::roblox_players(p)),
            Detect::Folder(p) | Detect::Minecraft(p) => Place::Folders(vec![p.clone()]),
            Detect::Exe(exe) => {
                const INNER: &[&str] = &["bin", "binaries", "win64", "win32", "x64", "x86"];
                let mut dir = exe.parent();
                while let Some(d) = dir.filter(|d| d.file_name().is_some_and(|n| INNER.contains(&n.to_string_lossy().to_lowercase().as_str()))) {
                    dir = d.parent();
                }
                match dir {
                    Some(d) if !self.is_shared(d, &g.id) => Place::Folders(vec![d.to_path_buf()]),
                    _ => Place::Ask,
                }
            }
        }
    }

    /// Whether a folder holds more than the game with this id.
    pub fn is_shared(&self, dir: &Path, id: &str) -> bool {
        const NAMES: &[&str] = &["games", "my games", "apps", "programs", "portable", "temp", "tmp", "desktop", "downloads"];
        let d = key(dir);
        dir.parent().is_none()
            || dir.file_name().is_some_and(|n| NAMES.contains(&n.to_string_lossy().to_lowercase().as_str()))
            // Being a shared folder, or having one inside, as C:\Users does.
            || self.shared.iter().any(|s| within(&key(s), &d))
            || self.games.iter().filter(|o| o.id != id).any(|o| match &o.detect {
                Detect::Exe(p) => p.parent().is_some_and(|p| within(&key(p), &d)),
                other => key(other.path()) != d && within(&key(other.path()), &d),
            })
    }
}
