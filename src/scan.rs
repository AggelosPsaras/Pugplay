//! Finds installed games. Everything here only reads files and registry keys.

use crate::matcher::norm;
use crate::model::{Detect, Game};
use crate::vdf;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn read(p: &Path) -> Option<String> {
    let b = fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

// ---------------------------------------------------------------- Steam

/// Things Steam installs that aren't games you play.
const STEAM_SKIP: &[&str] = &["228980", "431960", "431730"]; // redistributables, Wallpaper Engine, Aseprite

pub fn steam(root: &Path) -> Vec<Game> {
    let mut libs = vec![root.to_path_buf()];
    if let Some(t) = read(&root.join("steamapps/libraryfolders.vdf")) {
        if let Some(f) = vdf::parse(&t).get("libraryfolders") {
            for (_, n) in f.entries() {
                if let Some(p) = n.get("path").and_then(|p| p.text()).or(n.text()) {
                    libs.push(PathBuf::from(p));
                }
            }
        }
    }
    let prior = steam_playtime(root);
    let mut seen = HashSet::new();
    let mut out = vec![];
    for lib in libs {
        let apps = lib.join("steamapps");
        for e in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let f = file_name(&e.path());
            if !(f.starts_with("appmanifest_") && f.ends_with(".acf")) {
                continue;
            }
            let Some(t) = read(&e.path()) else { continue };
            let doc = vdf::parse(&t);
            let s = |k| doc.at(&["AppState", k]).and_then(|n| n.text()).unwrap_or("");
            let (id, name, dir) = (s("appid"), s("name"), s("installdir"));
            if id.is_empty() || name.is_empty() || dir.is_empty() {
                continue;
            }
            if STEAM_SKIP.contains(&id)
                || name.starts_with("Proton ")
                || name.starts_with("Steam Linux Runtime")
                || !seen.insert(id.to_string())
            {
                continue;
            }
            let mut g = Game::new("Steam", id, name, Detect::Folder(apps.join("common").join(dir)));
            g.launch = Some(format!("steam://rungameid/{id}"));
            (g.prior_minutes, g.store_last_played) = prior.get(id).copied().unwrap_or_default();
            out.push(g);
        }
    }
    out
}

/// Total minutes and last played time per game, from the most recently used Steam account.
fn steam_playtime(root: &Path) -> HashMap<String, (i64, i64)> {
    let newest = subdirs(&root.join("userdata"))
        .into_iter()
        .map(|d| d.join("config/localconfig.vdf"))
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max();
    let Some(t) = newest.and_then(|(_, p)| read(&p)) else { return HashMap::new() };
    let doc = vdf::parse(&t);
    let Some(apps) = doc.at(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]) else {
        return HashMap::new();
    };
    apps.entries()
        .iter()
        .map(|(id, n)| {
            let num = |k| n.get(k).and_then(|v| v.text()).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
            // Steam writes a date in 1970 when it doesn't know.
            let last = Some(num("LastPlayed")).filter(|t| *t > 1_000_000_000).unwrap_or(0);
            (id.clone(), (num("Playtime"), last))
        })
        .collect()
}

// ----------------------------------------------------------------- Epic

pub fn epic(manifests: &Path) -> Vec<Game> {
    let mut out = vec![];
    for e in fs::read_dir(manifests).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().map_or(true, |x| x != "item") {
            continue;
        }
        let Some(v) = read(&p).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let (app, name, dir) = (s("AppName"), s("DisplayName"), s("InstallLocation"));
        if app.is_empty() || name.is_empty() || dir.is_empty() {
            continue;
        }
        let main = s("MainGameAppName");
        let is_dlc = !main.is_empty() && main != app;
        let not_game = v["AppCategories"]
            .as_array()
            .map_or(false, |c| !c.is_empty() && !c.iter().any(|x| x == "games"));
        if is_dlc || not_game {
            continue;
        }
        let (ns, item) = (s("CatalogNamespace"), s("CatalogItemId"));
        let mut g = Game::new("Epic", &app, &name, Detect::Folder(dir.into()));
        let target = if ns.is_empty() || item.is_empty() { app } else { format!("{ns}%3A{item}%3A{app}") };
        g.launch = Some(format!("com.epicgames.launcher://apps/{target}?action=launch&silent=true"));
        out.push(g);
    }
    out
}

// ----------------------------------------------------------------- Riot

fn yaml_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let v = l.trim().strip_prefix(key)?.strip_prefix(':')?.trim();
        let v = v.trim_matches('"').trim_matches('\'').replace("\\\\", "\\");
        (!v.is_empty()).then_some(v)
    })
}

pub fn riot(programdata: &Path) -> Vec<Game> {
    let base = programdata.join("Riot Games");
    let client = read(&base.join("RiotClientInstalls.json"))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            ["rc_default", "rc_live"].iter().find_map(|k| v[*k].as_str().map(str::to_string))
        });
    let mut out = vec![];
    for d in subdirs(&base.join("Metadata")) {
        let folder = file_name(&d);
        let Some((product, line)) = folder.rsplit_once('.') else { continue };
        if line.is_empty() || product.eq_ignore_ascii_case("riot client") {
            continue;
        }
        let Some(t) = read(&d.join(format!("{folder}.product_settings.yaml"))) else { continue };
        let Some(dir) = yaml_value(&t, "product_install_full_path") else { continue };
        // Riot leaves the settings file behind after an uninstall.
        if !Path::new(&dir).is_dir() {
            continue;
        }
        let (name, exes): (String, &[&str]) = match product {
            "valorant" => ("VALORANT".into(), &["valorant-win64-shipping.exe"]),
            "league_of_legends" => ("League of Legends".into(), &["league of legends.exe", "leagueclientux.exe"]),
            "teamfighttactics" => ("Teamfight Tactics".into(), &["tftclient-win64-shipping.exe"]),
            "bacon" => ("Legends of Runeterra".into(), &["lor.exe"]),
            "lion" => ("2XKO".into(), &[]),
            other => (other.replace('_', " "), &[]),
        };
        // Test servers such as PBE install next to the normal game.
        let name = if line == "live" { name } else { format!("{name} ({})", line.to_uppercase()) };
        let mut g = Game::new("Riot", &folder, &name, Detect::Folder(dir.into()));
        g.exe_names = exes.iter().map(|s| s.to_string()).collect();
        g.launch = client.clone();
        g.launch_args = format!("--launch-product={product} --launch-patchline={line}");
        out.push(g);
    }
    out
}

// ------------------------------------------------------------- HoYoPlay

pub fn hoyo_game(biz: &str, dir: &str, launcher_dir: Option<&str>) -> Game {
    let (name, exe) = match biz.split('_').next().unwrap_or("") {
        "hk4e" => ("Genshin Impact", "genshinimpact.exe"),
        "hkrpg" => ("Honkai: Star Rail", "starrail.exe"),
        "nap" => ("Zenless Zone Zero", "zenlesszonezero.exe"),
        "bh3" => ("Honkai Impact 3rd", "bh3.exe"),
        _ => (biz, ""),
    };
    let mut g = Game::new("HoYoPlay", biz, name, Detect::Folder(dir.into()));
    if !exe.is_empty() {
        g.exe_names.push(exe.into());
    }
    if let Some(d) = launcher_dir {
        g.launch = Some(format!("{}\\launcher.exe", d.trim_end_matches('\\')));
        g.launch_args = format!("--game={biz}");
    }
    g
}

// ------------------------------------------------- Minecraft, Roblox, Play

pub fn curseforge(home: &Path, appdata: &Path) -> Vec<Game> {
    let mut roots = vec![home.join("curseforge/minecraft")];
    // A custom folder, if one was chosen in CurseForge's settings.
    if let Some(v) = read(&appdata.join("CurseForge/storage.json"))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        let s = &v["minecraft-settings"];
        let inner = s.as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).unwrap_or(s.clone());
        if let Some(p) = inner["minecraftRoot"].as_str() {
            roots.insert(0, p.into());
        }
    }
    let mut out = vec![];
    for root in roots {
        for d in subdirs(&root.join("Instances")) {
            let Some(t) = read(&d.join("minecraftinstance.json")) else { continue };
            let name = serde_json::from_str::<Value>(&t)
                .ok()
                .and_then(|v| v["name"].as_str().map(str::to_string))
                .unwrap_or_else(|| file_name(&d));
            out.push(Game::new("CurseForge", &file_name(&d), &format!("Minecraft: {name}"), Detect::JavaInstance(d)));
        }
    }
    out
}

pub fn modrinth(appdata: &Path) -> Vec<Game> {
    let mut out = vec![];
    for app in ["ModrinthApp", "com.modrinth.theseus"] {
        let root = appdata.join(app);
        let (custom, names) = modrinth_db(&root.join("app.db")).unwrap_or_default();
        for d in subdirs(&custom.unwrap_or(root).join("profiles")) {
            let folder = file_name(&d);
            // Two instances can share a name, but never a folder.
            let name = names
                .get(&folder)
                .filter(|n| names.values().filter(|o| o == n).count() == 1)
                .unwrap_or(&folder);
            out.push(Game::new("Modrinth", &folder, &format!("Minecraft: {name}"), Detect::JavaInstance(d)));
        }
    }
    out
}

/// The custom data folder, if any, and the name shown for each instance folder.
/// Opened read-only. Without it, folder names are used instead.
fn modrinth_db(file: &Path) -> Option<(Option<PathBuf>, HashMap<String, String>)> {
    use rusqlite::{Connection, OpenFlags};
    let c = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    c.busy_timeout(std::time::Duration::from_secs(1)).ok()?;
    let custom = c
        .query_row("SELECT custom_dir FROM settings", [], |r| r.get::<_, Option<String>>(0))
        .ok()
        .flatten()
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    // The table was called "profiles" in older versions of the app.
    let names = ["instances", "profiles"]
        .iter()
        .find_map(|t| {
            let mut q = c.prepare(&format!("SELECT path, name FROM {t}")).ok()?;
            let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
            Some(rows.flatten().collect())
        })
        .unwrap_or_default();
    Some((custom, names))
}

/// Catches Minecraft started any other way, such as the official launcher.
/// Being the shortest match, it loses to every specific instance.
pub fn other_minecraft() -> Game {
    Game::new("Minecraft", "other", "Minecraft (other)", Detect::JavaInstance("--gameDir".into()))
}

pub fn roblox(localappdata: &Path) -> Vec<Game> {
    let dir = localappdata.join("Roblox/Versions");
    if !subdirs(&dir).iter().any(|d| d.join("RobloxPlayerBeta.exe").is_file()) {
        return vec![];
    }
    let mut g = Game::new("Roblox", "player", "Roblox", Detect::Folder(dir));
    g.launch = Some("roblox://".into());
    g.foreground_only = true;
    vec![g]
}

pub fn google_play(program_files: &Path) -> Vec<Game> {
    let dir = program_files.join("Google/Play Games");
    if !dir.is_dir() {
        return vec![];
    }
    let mut g = Game::new("Google Play", "all", "Google Play Games", Detect::Folder(dir));
    g.launch = Some("googleplaygames://".into());
    g.foreground_only = true;
    vec![g]
}

/// The same install can appear in two launchers, such as a Ubisoft game
/// bought on Steam. Keep the first one, so stores go in order of priority.
pub fn dedupe(games: Vec<Game>) -> Vec<Game> {
    let (mut paths, mut ids) = (HashSet::new(), HashSet::new());
    games
        .into_iter()
        .filter(|g| paths.insert(norm(&g.detect.path().to_string_lossy())) && ids.insert(g.id.clone()))
        .collect()
}

// ------------------------------------------------------- Whole-PC scan

/// Where Steam itself is installed.
#[cfg(windows)]
pub fn steam_root() -> Option<PathBuf> {
    use winreg::{enums::*, RegKey};
    let read = |root, key, value| RegKey::predef(root).open_subkey(key).and_then(|k| k.get_value::<String, _>(value));
    read(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath")
        .or_else(|_| read(HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"))
        .ok()
        .map(PathBuf::from)
}

#[cfg(windows)]
pub fn scan_all() -> Vec<Game> {
    use winreg::enums::*;
    use winreg::RegKey;

    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let (appdata, local, pdata) = (env("APPDATA"), env("LOCALAPPDATA"), env("PROGRAMDATA"));
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut all = vec![];

    if let Some(p) = steam_root() {
        all.extend(steam(&p));
    }

    let epic_data = hklm
        .open_subkey("SOFTWARE\\WOW6432Node\\Epic Games\\EpicGamesLauncher")
        .and_then(|k| k.get_value::<String, _>("AppDataPath"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| pdata.join("Epic\\EpicGamesLauncher\\Data"));
    all.extend(epic(&epic_data.join("Manifests")));

    if let Ok(k) = hklm.open_subkey("SOFTWARE\\WOW6432Node\\Ubisoft\\Launcher\\Installs") {
        for id in k.enum_keys().flatten() {
            let Ok(dir) = k.open_subkey(&id).and_then(|s| s.get_value::<String, _>("InstallDir")) else { continue };
            if !Path::new(&dir).is_dir() {
                continue;
            }
            let name = hklm
                .open_subkey(format!(
                    "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Uplay Install {id}"
                ))
                .and_then(|u| u.get_value::<String, _>("DisplayName"))
                .unwrap_or_else(|_| file_name(Path::new(&dir)));
            let mut g = Game::new("Ubisoft", &id, &name, Detect::Folder(dir.into()));
            g.launch = Some(format!("uplay://launch/{id}/0"));
            all.push(g);
        }
    }

    all.extend(riot(&pdata));

    for vendor in ["Cognosphere", "miHoYo"] {
        let Ok(hyp) = hkcu.open_subkey(format!("Software\\{vendor}\\HYP")) else { continue };
        // The subkey is the launcher version (1_0, 1_2...), so try them all.
        for ver in hyp.enum_keys().flatten() {
            let Ok(v) = hyp.open_subkey(&ver) else { continue };
            let launcher: Option<String> = v.get_value("InstallPath").ok();
            for biz in v.enum_keys().flatten() {
                let Ok(dir) = v.open_subkey(&biz).and_then(|k| k.get_value::<String, _>("GameInstallPath")) else { continue };
                if Path::new(&dir).is_dir() {
                    all.push(hoyo_game(&biz, &dir, launcher.as_deref()));
                }
            }
        }
    }

    all.extend(modrinth(&appdata));
    all.extend(curseforge(&env("USERPROFILE"), &appdata));
    if appdata.join(".minecraft").is_dir() || all.iter().any(|g| matches!(g.detect, Detect::JavaInstance(_))) {
        all.push(other_minecraft());
    }
    all.extend(roblox(&local));
    all.extend(google_play(&env("ProgramFiles")));
    dedupe(all)
}

#[cfg(not(windows))]
pub fn scan_all() -> Vec<Game> {
    vec![]
}
