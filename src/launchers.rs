//! Starts games, or the launcher they belong to when that's as close as we can get.

use crate::model::{Detect, Game};
use std::path::PathBuf;

/// Whether starting it goes straight to the game.
pub fn direct(g: &Game) -> bool {
    g.launch.is_some() && !matches!(g.store.as_str(), "HoYoPlay" | "Google Play")
}

/// The launcher's name, and its Start menu entry if games can't be started through a link.
pub fn launcher(store: &str) -> (&str, Option<&'static str>) {
    match store {
        "Modrinth" => ("Modrinth", Some("shell:AppsFolder\\ModrinthApp")),
        "CurseForge" => ("CurseForge", Some("shell:AppsFolder\\overwolf.cchhcaiapeikjbdbpfplgmpobbcdkdaphclbmkbj")),
        "Minecraft" => {
            ("the Minecraft Launcher", Some("shell:AppsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft"))
        }
        "Google Play" => ("Google Play Games", None),
        other => (other, None),
    }
}

/// The folder to show for "open install folder".
pub fn folder(g: &Game) -> Option<PathBuf> {
    let p = match &g.detect {
        Detect::Folder(p) => p.clone(),
        Detect::Exe(p) => p.parent()?.to_path_buf(),
        // Not tied to one instance, so the usual Minecraft folder is the best answer.
        Detect::JavaInstance(p) if p.as_os_str() == "--gameDir" => {
            PathBuf::from(std::env::var_os("APPDATA")?).join(".minecraft")
        }
        Detect::JavaInstance(p) => p.clone(),
    };
    p.is_dir().then_some(p)
}

#[derive(Debug, PartialEq)]
pub enum Opened {
    Game,
    /// Only the launcher opened: the player has to press play there.
    Launcher(String),
}

#[cfg(windows)]
pub fn play(g: &Game) -> Result<Opened, String> {
    let (name, entry) = launcher(&g.store);
    let (target, args) = match (&g.launch, entry) {
        (Some(t), _) => (t.as_str(), g.launch_args.as_str()),
        (None, Some(e)) => (e, ""),
        (None, None) => return Err(format!("{} can't be started from PugPlay", g.name)),
    };
    if !crate::win::open(target, args) {
        let what = if g.launch.is_some() { &g.name } else { name };
        return Err(format!("Windows couldn't start {what}"));
    }
    Ok(if direct(g) { Opened::Game } else { Opened::Launcher(name.to_string()) })
}
