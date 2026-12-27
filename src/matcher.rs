//! Decides which game, if any, a running program belongs to.

use crate::minecraft::BEDROCK_EXE;
use crate::model::{Detect, Game};

/// League of Legends keeps its client open between matches, in the same folder.
/// Only this program is a match.
pub const LEAGUE: &str = "riot:league_of_legends.live";
const LEAGUE_MATCH: &str = "league of legends.exe";

pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    /// Whether this is Java running Minecraft. The command line that shows it
    /// can hold a login token, so it is never kept.
    pub minecraft: bool,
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

/// Whether this is League's client or a match. The client only shows as open;
/// it never counts as playtime.
pub fn league_open(p: &Proc, games: &[Game]) -> bool {
    let exe = p.name.to_lowercase();
    (exe == LEAGUE_MATCH || exe == "leagueclient.exe" || exe == "leagueclientux.exe")
        && games.iter().any(|g| {
            let d = norm(&g.detect.path().to_string_lossy());
            g.id == LEAGUE && p.path.as_deref().map_or(true, |p| inside(&norm(p), &d))
        })
}

/// The longest matching path wins, so nested folders resolve correctly.
pub fn find<'a>(p: &Proc, games: &'a [Game]) -> Option<&'a Game> {
    let exe = p.name.to_lowercase();
    let path = p.path.as_deref().map(norm);
    games
        .iter()
        .filter_map(|g| {
            let d = norm(&g.detect.path().to_string_lossy());
            let hit = match &g.detect {
                Detect::Exe(_) => path.as_deref() == Some(d.as_str()),
                Detect::Minecraft(_) => p.minecraft || exe == BEDROCK_EXE,
                Detect::Folder(_) if g.id == LEAGUE => {
                    exe == LEAGUE_MATCH && path.as_ref().map_or(true, |p| inside(p, &d))
                }
                Detect::Folder(_) => match &path {
                    Some(p) => !is_helper(&exe) && inside(p, &d),
                    None => g.exe_names.contains(&exe),
                },
            };
            // Minecraft is recognised for certain, so it beats any folder.
            let certain = matches!(g.detect, Detect::Minecraft(_));
            hit.then_some((if certain { usize::MAX } else { d.len() }, g))
        })
        .max_by_key(|(l, _)| *l)
        .map(|(_, g)| g)
}
