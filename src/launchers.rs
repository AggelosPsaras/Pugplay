//! Starts games, or the launcher they belong to when that's as close as we can get.

use crate::minecraft;
use crate::model::{Detect, Game};
use std::path::PathBuf;

/// Whether starting it goes straight to the game.
pub fn direct(g: &Game) -> bool {
    g.launch.is_some() && !matches!(g.store.as_str(), "HoYoPlay" | "Google Play")
}

pub fn launcher_name(store: &str) -> &str {
    match store {
        "Google Play" => "Google Play Games",
        other => other,
    }
}

/// The folder to show for "open install folder".
pub fn folder(g: &Game) -> Option<PathBuf> {
    let p = match &g.detect {
        Detect::Folder(p) | Detect::Minecraft(p) => p.clone(),
        Detect::Exe(p) => p.parent()?.to_path_buf(),
    };
    p.is_dir().then_some(p)
}

#[derive(Debug, PartialEq)]
pub enum Opened {
    Game,
    /// Only the launcher opened: the player has to press play there.
    Launcher(String),
    /// Nothing opened: the player has to choose a Minecraft launcher first.
    Choose,
}

/// `minecraft` is the launcher to use if the game is Minecraft.
#[cfg(windows)]
pub fn play(g: &Game, minecraft: Option<minecraft::Launcher>) -> Result<Opened, String> {
    if g.id == minecraft::ID {
        let Some(l) = minecraft else { return Ok(Opened::Choose) };
        return if crate::win::open(&l.target, &l.args) {
            Ok(Opened::Launcher(l.name))
        } else {
            Err(format!("Windows couldn't start {}", l.name))
        };
    }
    let Some(target) = &g.launch else { return Err(format!("{} can't be started from PugPlay", g.name)) };
    if !crate::win::open(target, &g.launch_args) {
        return Err(format!("Windows couldn't start {}", g.name));
    }
    Ok(if direct(g) { Opened::Game } else { Opened::Launcher(launcher_name(&g.store).into()) })
}
