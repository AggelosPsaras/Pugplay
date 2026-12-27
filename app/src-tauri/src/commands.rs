//! What the interface can ask for. `async` keeps slow calls off the window's thread.

use crate::tracking::Tracking;
use crate::Store;
use pugplay::launchers::{self, Opened};
use pugplay::model::{Detect, Game};
use pugplay::{matcher, scan, win};
use serde::Serialize;
use std::path::Path;
use tauri::State;

type Res<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    name: String,
    store: String,
    /// Played seconds, including what the store counted before PugPlay.
    played: i64,
    last_played: i64,
    direct: bool,
    /// What opens when the game can't be started directly.
    launcher: String,
    has_folder: bool,
    cover: Option<String>,
    custom_cover: bool,
}

#[tauri::command(async)]
pub fn library(s: State<Store>) -> Res<Vec<Item>> {
    let entries = s.db().library().map_err(text)?;
    Ok(entries
        .into_iter()
        .map(|e| Item {
            played: e.active + e.game.prior_minutes * 60,
            last_played: e.last_played,
            direct: launchers::direct(&e.game),
            launcher: launchers::launcher(&e.game.store).0.to_string(),
            has_folder: launchers::folder(&e.game).is_some(),
            custom_cover: e.cover.as_ref().is_some_and(|c| c.1),
            cover: e
                .cover
                .map(|c| s.covers.join(c.0))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned()),
            id: e.game.id,
            name: e.game.name,
            store: e.game.store,
        })
        .collect())
}

#[tauri::command(async)]
pub fn rescan(s: State<Store>, t: State<Tracking>) -> Res<()> {
    let games = scan::scan_all();
    s.db().save_scan(&games).map_err(text)?;
    t.refresh();
    Ok(())
}

fn game(s: &Store, id: &str) -> Res<Game> {
    let games = s.db().games().map_err(text)?;
    games.into_iter().find(|g| g.id == id).ok_or_else(|| "That game is no longer installed".into())
}

/// The launcher's name if only that could be opened, or nothing if the game itself is starting.
#[tauri::command(async)]
pub fn play(s: State<Store>, id: String) -> Res<Option<String>> {
    Ok(match launchers::play(&game(&s, &id)?)? {
        Opened::Game => None,
        Opened::Launcher(l) => Some(l),
    })
}

#[tauri::command(async)]
pub fn add_game(s: State<Store>, t: State<Tracking>, name: String, exe: String) -> Res<()> {
    let (name, p) = (name.trim(), Path::new(&exe));
    if name.is_empty() {
        return Err("Give the game a name".into());
    }
    if !p.is_absolute() || !p.is_file() || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("Choose the game's .exe file".into());
    }
    let mut g = Game::new("Manual", &matcher::norm(&exe), name, Detect::Exe(p.into()));
    g.launch = Some(exe.clone());
    s.db().add(&g).map_err(text)?;
    t.refresh();
    Ok(())
}

#[tauri::command(async)]
pub fn set_ignored(s: State<Store>, t: State<Tracking>, id: String, ignored: bool) -> Res<()> {
    s.db().set_ignored(&id, ignored).map_err(text)?;
    t.refresh();
    Ok(())
}

#[tauri::command(async)]
pub fn ignored(s: State<Store>) -> Res<Vec<(String, String, String)>> {
    s.db().ignored().map_err(text)
}

#[tauri::command(async)]
pub fn open_folder(s: State<Store>, id: String) -> Res<()> {
    let dir = launchers::folder(&game(&s, &id)?).ok_or("That folder no longer exists")?;
    let dir = dir.to_string_lossy().replace('/', "\\");
    if win::open(&dir, "") { Ok(()) } else { Err("Windows couldn't open the folder".into()) }
}

/// Copies the picture, so it keeps working if the original is moved.
#[tauri::command(async)]
pub fn set_cover(s: State<Store>, id: String, file: String) -> Res<()> {
    let g = game(&s, &id)?;
    let size = std::fs::metadata(&file).map_err(text)?.len();
    if size > 20 * 1024 * 1024 {
        return Err("That picture is over 20 MB".into());
    }
    let data = std::fs::read(&file).map_err(text)?;
    let ext = match data.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        d if d.len() > 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" => "webp",
        _ => return Err("Choose a PNG, JPEG or WebP picture".into()),
    };
    // A new name each time, so the window never shows the old picture.
    let stamp = std::time::UNIX_EPOCH.elapsed().map_err(text)?.as_millis();
    let safe: String = g.id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(60).collect();
    let name = format!("{safe}-{stamp}.{ext}");
    std::fs::write(s.covers.join(&name), data).map_err(text)?;
    let old = s.db().set_cover(&g.id, Some(&name), true).map_err(text)?;
    remove(&s, old);
    Ok(())
}

#[tauri::command(async)]
pub fn clear_cover(s: State<Store>, id: String) -> Res<()> {
    let old = s.db().set_cover(&id, None, true).map_err(text)?;
    remove(&s, old);
    Ok(())
}

fn remove(s: &Store, old: Option<String>) {
    if let Some(f) = old {
        let _ = std::fs::remove_file(s.covers.join(f));
    }
}

#[tauri::command(async)]
pub fn autostart() -> bool {
    win::autostart_command().is_some()
}

#[tauri::command(async)]
pub fn set_autostart(on: bool) -> Res<()> {
    if on {
        win::autostart_on(&std::env::current_exe().map_err(text)?, "--tray").map_err(text)
    } else {
        win::autostart_off().map_err(text)
    }
}
