//! What the interface can ask for. `async` keeps slow calls off the window's thread.

use crate::news::News;
use crate::sizes::{self, Sizes};
use crate::tracking::Tracking;
use crate::Store;
use pugplay::covers::{self, CoverProvider, Finder, Shape, SteamGridDb};
use pugplay::db::{group_name, Group};
use pugplay::launchers::{self, Opened};
use pugplay::model::{Detect, Game};
use pugplay::size::{self, Place, Shown};
use pugplay::{matcher, minecraft, roblox, scan, win};
use serde::Serialize;
use std::path::Path;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, State};

fn key_name() -> String {
    format!("{} SteamGridDB key", win::name())
}

/// Set for a new database until the welcome was shown.
pub const WELCOME: &str = "welcome";

const NO_KEY: &str = "Add a SteamGridDB key under Advanced in Settings first";

/// Where covers come from. This is the one place to change to use another server.
fn provider() -> Option<Box<dyn CoverProvider>> {
    Some(Box::new(SteamGridDb::new(&win::secret::get(&key_name())?)))
}

pub type Res<T> = Result<T, String>;

pub fn text(e: impl std::fmt::Display) -> String {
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
    /// What opens when the game can't be started directly. Empty if Minecraft's isn't chosen yet.
    launcher: String,
    has_folder: bool,
    cover: Option<String>,
    /// A wide picture for thumbnails.
    banner: Option<String>,
    /// Very wide art and the game's logo, for the top of the library.
    hero: Option<String>,
    logo: Option<String>,
    custom_cover: bool,
    favorite: bool,
    /// Bytes on disk, once known.
    size: Option<i64>,
    /// "known", "calculating", "unknown" or "ask".
    size_state: &'static str,
}

#[tauri::command(async)]
pub fn library(s: State<Store>) -> Res<Vec<Item>> {
    let entries = s.db().library().map_err(text)?;
    let mc = if entries.iter().any(|e| e.game.id == minecraft::ID) { minecraft_launcher(&s)? } else { None };
    let (places, counts) = { let db = s.db(); (sizes::places(&db), db.counts().unwrap_or_default()) };
    let file = |f: String| Some(s.covers.join(f)).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
    Ok(entries
        .into_iter()
        .map(|e| {
            let (size, size_state) = match size::shown(&e.game, counts.get(&e.game.id), &places.of(&e.game)) {
                Shown::Known(b) => (Some(b), "known"),
                Shown::Calculating => (None, "calculating"),
                Shown::Unknown => (None, "unknown"),
                Shown::Ask => (None, "ask"),
            };
            Item {
                size,
                size_state,
                played: e.active + e.game.prior_minutes * 60,
                last_played: e.last_played,
                direct: launchers::direct(&e.game),
                launcher: if e.game.id == minecraft::ID {
                    mc.as_ref().map(|l| l.name.clone()).unwrap_or_default()
                } else {
                    e.game.store.clone()
                },
                has_folder: launchers::folder(&e.game).is_some(),
                favorite: e.favorite,
                custom_cover: e.cover.as_ref().is_some_and(|c| c.1),
                cover: e.cover.and_then(|c| file(c.0)),
                banner: e.banner.and_then(file),
                hero: e.hero.art.and_then(file),
                logo: e.hero.logo.and_then(file),
                id: e.game.id,
                name: e.game.name,
                store: e.game.store,
            }
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxGame {
    id: u64,
    name: Option<String>,
    icon: Option<String>,
    played: i64,
    last_played: i64,
}

/// Time in each Roblox game. Roblox's own total also has its menu in it.
#[tauri::command(async)]
pub fn roblox_games(s: State<Store>) -> Res<Vec<RobloxGame>> {
    let all = s.db().roblox_played().map_err(text)?;
    Ok(all
        .into_iter()
        .map(|g| RobloxGame {
            icon: g
                .icon
                .map(|url| roblox::icon_file(&s.covers, g.universe, &url))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned()),
            id: g.universe,
            name: g.name,
            played: g.active,
            last_played: g.last_played,
        })
        .collect())
}

#[tauri::command(async)]
pub fn delete_roblox_game(s: State<Store>, id: u64) -> Res<()> {
    s.db().delete_roblox_game(id).map_err(text)?;
    roblox::remove_icons(&s.covers, id, None);
    Ok(())
}

pub fn game(s: &Store, id: &str) -> Res<Game> {
    let games = s.db().games().map_err(text)?;
    games.into_iter().find(|g| g.id == id).ok_or_else(|| "That game is no longer installed".into())
}

fn minecraft_launcher(s: &Store) -> Res<Option<minecraft::Launcher>> {
    let saved = s.db().setting(minecraft::SETTING).map_err(text)?;
    Ok(minecraft::choose(saved.as_deref(), &minecraft::installed()))
}

#[derive(Serialize)]
pub struct Played {
    /// Set if only the launcher could be opened.
    launcher: Option<String>,
    /// Nothing opened: a Minecraft launcher has to be chosen first.
    choose: bool,
}

#[tauri::command(async)]
pub fn play(s: State<Store>, id: String) -> Res<Played> {
    let g = game(&s, &id)?;
    let mc = if g.id == minecraft::ID { minecraft_launcher(&s)? } else { None };
    Ok(match launchers::play(&g, mc)? {
        Opened::Game => Played { launcher: None, choose: false },
        Opened::Launcher(l) => Played { launcher: Some(l), choose: false },
        Opened::Choose => Played { launcher: None, choose: true },
    })
}

#[tauri::command(async)]
pub fn set_favorite(s: State<Store>, n: State<News>, id: String, on: bool) -> Res<()> {
    let g = game(&s, &id)?;
    s.db().set_favorite(&g.id, on).map_err(text)?;
    n.wake();
    Ok(())
}

#[tauri::command(async)]
pub fn groups(s: State<Store>) -> Res<Vec<Group>> {
    s.db().groups().map_err(text)
}

/// Returns the new group's id.
#[tauri::command(async)]
pub fn add_group(s: State<Store>, name: String, games: Vec<String>) -> Res<i64> {
    let mut db = s.db();
    let name = group_name(&name, &db.groups().map_err(text)?, None)?;
    db.add_group(&name, &games).map_err(text)
}

#[tauri::command(async)]
pub fn rename_group(s: State<Store>, id: i64, name: String) -> Res<()> {
    let db = s.db();
    let name = group_name(&name, &db.groups().map_err(text)?, Some(id))?;
    db.rename_group(id, &name).map_err(text)
}

#[tauri::command(async)]
pub fn delete_group(s: State<Store>, id: i64) -> Res<()> {
    s.db().delete_group(id).map_err(text)
}

#[tauri::command(async)]
pub fn restore_group(s: State<Store>, group: Group, order: Vec<i64>) -> Res<()> {
    s.db().restore_group(&group, &order).map_err(text)
}

#[tauri::command(async)]
pub fn set_in_group(s: State<Store>, id: i64, games: Vec<String>, on: bool) -> Res<()> {
    s.db().set_in_group(id, &games, on).map_err(text)
}

#[tauri::command(async)]
pub fn order_groups(s: State<Store>, order: Vec<i64>) -> Res<()> {
    s.db().order_groups(&order).map_err(text)
}

/// Installed Minecraft launchers as (key, name), and the key of the one in use.
#[tauri::command(async)]
pub fn minecraft_launchers(s: State<Store>) -> Res<(Vec<(String, String)>, Option<String>)> {
    let now = minecraft_launcher(&s)?;
    let mut all = minecraft::installed();
    if let Some(l) = now.iter().find(|l| l.key.starts_with("exe:")) {
        all.push(l.clone());
    }
    Ok((all.into_iter().map(|l| (l.key, l.name)).collect(), now.map(|l| l.key)))
}

/// Remembers a launcher by its key, or "exe:" and a path. Returns its name.
#[tauri::command(async)]
pub fn set_minecraft_launcher(s: State<Store>, key: String) -> Res<String> {
    let l = minecraft::by_key(&key, &minecraft::installed()).ok_or("Choose a launcher's .exe file")?;
    s.db().set_setting(minecraft::SETTING, &l.key).map_err(text)?;
    Ok(l.name)
}

/// The new game's id, and whether its folder has to be chosen by hand.
#[tauri::command(async)]
pub fn add_game(s: State<Store>, t: State<Tracking>, z: State<Sizes>, name: String, exe: String) -> Res<(String, bool)> {
    let (name, p) = (name.trim(), Path::new(&exe));
    if name.is_empty() {
        return Err("Give the game a name".into());
    }
    if !p.is_absolute() || !p.is_file() || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("Choose the game's .exe file".into());
    }
    let mut g = Game::new("Manual", &matcher::norm(&exe), name, Detect::Exe(p.into()));
    g.launch = Some(exe.clone());
    g.version = p.parent().map(scan::newest_exe).unwrap_or_default();
    let db = s.db();
    db.add(&g).map_err(text)?;
    let ask = sizes::places(&db).of(&g) == Place::Ask;
    drop(db);
    t.refresh();
    z.wake();
    Ok((g.id, ask))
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
    save_custom(&s, &g, &std::fs::read(&file).map_err(text)?)
}

fn save_custom(s: &Store, g: &Game, data: &[u8]) -> Res<()> {
    let ext = covers::image_ext(data).ok_or("Choose a PNG, JPEG or WebP picture")?;
    // A new name each time, so the window never shows the old picture.
    let stamp = std::time::UNIX_EPOCH.elapsed().map_err(text)?.as_millis();
    let name = format!("custom-{}-{stamp}.{ext}", covers::safe_name(&g.id));
    std::fs::write(s.covers.join(&name), data).map_err(text)?;
    let old = s.db().set_cover(&g.id, Some(&name), true).map_err(text)?;
    remove(s, old);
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

fn finder<R>(s: &Store, f: impl FnOnce(&Finder) -> R) -> R {
    let (steam, online) = (scan::steam_root(), provider());
    f(&Finder {
        db: &|f| f(&s.db()),
        dir: &s.covers,
        steam: steam.as_deref(),
        online: online.as_deref(),
        now: std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64),
    })
}

/// Looks for missing covers. When `quiet`, nobody asked for it: being offline
/// isn't worth reporting, and it leaves the network alone while a game runs.
#[tauri::command(async)]
pub fn find_covers(app: AppHandle, s: State<Store>, t: State<Tracking>, quiet: bool) -> Res<()> {
    if quiet && t.playing() {
        return Ok(());
    }
    let _turn = match s.finding.try_lock() {
        Ok(t) => t,
        Err(_) if quiet => return Ok(()),
        Err(_) => s.finding.lock().unwrap_or_else(|e| e.into_inner()),
    };
    match finder(&s, |f| f.find_all(&|| drop(app.emit("covers", ())))) {
        Err(covers::Error::Unavailable(_)) if quiet => Ok(()),
        r => r.map_err(text),
    }
}

/// Whether a cover was found. Custom covers are never touched.
#[tauri::command(async)]
pub fn refresh_cover(s: State<Store>, id: String) -> Res<bool> {
    let g = game(&s, &id)?;
    let _turn = s.finding.lock().unwrap_or_else(|e| e.into_inner());
    finder(&s, |f| {
        if f.online.is_none() && !g.id.starts_with("steam:") {
            return Err(NO_KEY.into());
        }
        f.refresh(&g).map_err(text)
    })
}

/// Pictures to choose a custom cover from, as (picture, thumbnail). Nothing if no key is saved.
#[tauri::command(async)]
pub fn cover_options(s: State<Store>, id: String) -> Res<Option<Vec<(String, String)>>> {
    let g = game(&s, &id)?;
    let Some(p) = provider() else { return Ok(None) };
    let all = p.options(&covers::query(&g), Shape::Cover).map_err(text)?;
    Ok(Some(all.into_iter().take(24).map(|c| (c.url, c.thumb)).collect()))
}

/// Fetched here so the window itself never needs to reach the internet.
#[tauri::command(async)]
pub fn cover_thumb(url: String) -> Res<Response> {
    let data = provider().ok_or(NO_KEY)?.download(&url).map_err(text)?;
    covers::image_ext(&data).ok_or("Not a picture")?;
    Ok(Response::new(data))
}

#[tauri::command(async)]
pub fn choose_cover(s: State<Store>, id: String, url: String) -> Res<()> {
    let g = game(&s, &id)?;
    save_custom(&s, &g, &provider().ok_or(NO_KEY)?.download(&url).map_err(text)?)
}

/// The key itself is never sent to the interface.
#[tauri::command(async)]
pub fn has_key() -> bool {
    win::secret::get(&key_name()).is_some()
}

/// Checks and saves the SteamGridDB key. An empty one removes it.
#[tauri::command(async)]
pub fn set_key(s: State<Store>, key: String) -> Res<()> {
    let key = key.trim();
    if key.is_empty() {
        win::secret::delete(&key_name());
        return Ok(());
    }
    if !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(covers::Error::BadKey.to_string());
    }
    SteamGridDb::new(key).check().map_err(text)?;
    if !win::secret::set(&key_name(), key) {
        return Err("Windows couldn't save the key".into());
    }
    s.db().retry_art().map_err(text)
}

#[tauri::command(async)]
pub fn open_key_page() {
    win::open("https://www.steamgriddb.com/profile/preferences/api", "");
}

/// Whether to explain PugPlay to someone who just installed it.
#[tauri::command(async)]
pub fn welcome(s: State<Store>) -> bool {
    s.db().setting(WELCOME).ok().flatten().as_deref() == Some("1")
}

#[tauri::command(async)]
pub fn welcomed(s: State<Store>) -> Res<()> {
    s.db().set_setting(WELCOME, "0").map_err(text)
}

#[tauri::command(async)]
pub fn autostart() -> bool {
    win::autostart_command().is_some()
}

#[tauri::command(async)]
pub fn set_autostart(on: bool) -> Res<()> {
    if on {
        // Always the installed copy, also when this one was built by hand.
        let app = win::installed_app().map_or_else(std::env::current_exe, Ok).map_err(text)?;
        win::autostart_on(&app, "--tray").map_err(text)
    } else {
        win::autostart_off().map_err(text)
    }
}
