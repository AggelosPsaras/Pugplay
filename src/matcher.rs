//! Decides which game, if any, a running program belongs to.

use crate::model::{Detect, Game};

pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    /// Only filled in for Java programs.
    pub cmdline: Option<String>,
}

pub fn norm(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Helpers that live in game folders but don't mean you're playing.
fn is_helper(exe: &str) -> bool {
    const PARTS: &[&str] = &[
        "crash", "redist", "vcredist", "dxsetup", "dotnetfx", "unins", "setup", "updater",
        "easyanticheat", "beservice", "battleye", "webhelper", "robloxstudio", "installer",
    ];
    const EXACT: &[&str] = &[
        "dowser.exe", "launcher.exe", "paradox launcher.exe", "bootstrapper.exe", "service.exe",
        // HoYoPlay, which the Steam version of Zenless Zone Zero keeps in the game's folder.
        "hyp.exe", "hyphelper.exe", "hypworker.exe", "hpatchz.exe", "7z.exe",
    ];
    EXACT.contains(&exe) || exe.ends_with("launcher.exe") || PARTS.iter().any(|p| exe.contains(p))
}

fn inside(path: &str, dir: &str) -> bool {
    !dir.is_empty() && path.strip_prefix(dir).map_or(false, |r| r.starts_with('\\'))
}

fn mentions(cmd: &str, dir: &str) -> bool {
    !dir.is_empty()
        && cmd.match_indices(dir).any(|(i, _)| {
            matches!(cmd[i + dir.len()..].chars().next(), None | Some('\\' | '"' | ' ' | ';'))
        })
}

/// The longest matching path wins, so nested folders resolve correctly.
pub fn find<'a>(p: &Proc, games: &'a [Game]) -> Option<&'a Game> {
    let exe = p.name.to_lowercase();
    let is_java = exe == "javaw.exe" || exe == "java.exe";
    let path = p.path.as_deref().map(norm);
    let cmd = p.cmdline.as_deref().map(|c| c.replace('/', "\\").to_lowercase());
    games
        .iter()
        .filter_map(|g| {
            let d = norm(&g.detect.path().to_string_lossy());
            let hit = match &g.detect {
                Detect::Exe(_) => path.as_deref() == Some(d.as_str()),
                Detect::JavaInstance(_) => is_java && cmd.as_deref().map_or(false, |c| mentions(c, &d)),
                Detect::Folder(_) => match &path {
                    Some(p) => !is_helper(&exe) && inside(p, &d),
                    None => g.exe_names.contains(&exe),
                },
            };
            hit.then_some((d.len(), g))
        })
        .max_by_key(|(l, _)| *l)
        .map(|(_, g)| g)
}
