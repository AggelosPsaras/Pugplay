//! Minecraft is one game, whichever launcher starts it.

use std::path::Path;

pub const ID: &str = "minecraft:game";
/// Minecraft for Windows (Bedrock).
pub const BEDROCK_EXE: &str = "minecraft.windows.exe";
/// Setting that holds the chosen launcher's key.
pub const SETTING: &str = "minecraft_launcher";

/// Whether a Java program's command line is the game itself, and not a
/// launcher, server or installer. Command lines can hold a login token, so
/// callers must keep only this answer.
pub fn is_game(command_line: &str) -> bool {
    let c = command_line.to_lowercase();
    [
        "--gamedir",
        "net.minecraft.client.main.main",
        // Modrinth and Prism start the game through a small program of their own.
        "com.modrinth.theseus.minecraftlaunch",
        "org.prismlauncher.entrypoint",
    ]
    .iter()
    .any(|m| c.contains(m))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Launcher {
    /// "official", "modrinth", "curseforge", "prism", or "exe:" and a path.
    pub key: String,
    pub name: String,
    pub target: String,
    pub args: String,
}

/// A launcher the player picked by hand.
pub fn custom(exe: &str) -> Option<Launcher> {
    let p = Path::new(exe);
    let ok = p.is_absolute() && p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    ok.then(|| Launcher {
        key: format!("exe:{exe}"),
        name: p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        target: exe.into(),
        args: String::new(),
    })
}

/// The launcher with this key, if it is still installed.
pub fn by_key(key: &str, installed: &[Launcher]) -> Option<Launcher> {
    match key.strip_prefix("exe:") {
        Some(exe) => custom(exe),
        None => installed.iter().find(|l| l.key == key).cloned(),
    }
}

/// The launcher to use, or None if the player has to choose.
pub fn choose(saved: Option<&str>, installed: &[Launcher]) -> Option<Launcher> {
    saved.and_then(|k| by_key(k, installed)).or_else(|| match installed {
        [only] => Some(only.clone()),
        _ => None,
    })
}

#[cfg(windows)]
pub fn installed() -> Vec<Launcher> {
    use std::path::PathBuf;
    use winreg::{enums::*, RegKey};

    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let (local, x86) = (env("LOCALAPPDATA"), env("ProgramFiles(x86)"));
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut out = vec![];
    let mut add = |key: &str, name: &str, target: String, args: &str| {
        out.push(Launcher { key: key.into(), name: name.into(), target, args: args.into() })
    };
    // The program that opens a launcher's own links, wherever it was installed.
    let handler = |scheme: &str| {
        let k = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!("{scheme}\\shell\\open\\command")).ok()?;
        let cmd: String = k.get_value("").ok()?;
        Some(PathBuf::from(cmd.strip_prefix('"')?.split('"').next()?))
    };
    let first = |paths: Vec<Option<PathBuf>>| {
        paths.into_iter().flatten().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
    };

    const STORE: &str = "Microsoft.4297127D64EC6_";
    let from_store = hkcu
        .open_subkey("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages")
        .is_ok_and(|k| k.enum_keys().flatten().any(|n| n.starts_with(STORE)));
    if from_store {
        add("official", "Minecraft Launcher", format!("shell:AppsFolder\\{STORE}8wekyb3d8bbwe!Minecraft"), "");
    } else if let Some(p) = first(vec![Some(x86.join("Minecraft Launcher\\MinecraftLauncher.exe"))]) {
        add("official", "Minecraft Launcher", p, "");
    }

    if let Some(p) = first(vec![Some(local.join("Modrinth App\\Modrinth App.exe")), handler("modrinth")]) {
        add("modrinth", "Modrinth App", p, "");
    }

    // CurseForge comes either on its own or as an Overwolf app.
    const OVERWOLF_ID: &str = "cchhcaiapeikjbdbpfplgmpobbcdkdaphclbmkbj";
    let in_overwolf = hkcu
        .open_subkey(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Overwolf_{OVERWOLF_ID}"))
        .is_ok();
    if let Some(p) = first(vec![Some(local.join("Programs\\CurseForge Windows\\CurseForge.exe"))]) {
        add("curseforge", "CurseForge", p, "");
    } else if let Some(p) = first(vec![Some(x86.join("Overwolf\\OverwolfLauncher.exe"))]).filter(|_| in_overwolf) {
        add("curseforge", "CurseForge", p, &format!("-launchapp {OVERWOLF_ID}"));
    }

    if let Some(p) = first(vec![Some(local.join("Programs\\PrismLauncher\\prismlauncher.exe")), handler("prismlauncher")]) {
        add("prism", "Prism Launcher", p, "");
    }
    out
}

/// Where the installed launchers keep worlds, instances and game files.
#[cfg(windows)]
pub fn data_folders() -> Vec<std::path::PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(std::path::PathBuf::from).unwrap_or_default();
    let keys: Vec<String> = installed().into_iter().map(|l| l.key).collect();
    folders_for(&keys, &env("USERPROFILE"), &env("APPDATA"))
}

pub fn folders_for(launchers: &[String], home: &Path, appdata: &Path) -> Vec<std::path::PathBuf> {
    let json = |p: &Path| serde_json::from_slice::<serde_json::Value>(&std::fs::read(p).ok()?).ok();
    let mut out = vec![];
    for l in launchers {
        match l.as_str() {
            "official" => out.push(appdata.join(".minecraft")),
            "modrinth" => {
                let root = appdata.join("ModrinthApp");
                out.extend(modrinth_custom(&root.join("app.db")));
                out.push(root);
            }
            "curseforge" => {
                // A custom folder, if one was chosen in CurseForge's settings.
                if let Some(v) = json(&appdata.join("CurseForge/storage.json")) {
                    let s = &v["minecraft-settings"];
                    let inner = s.as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(s.clone());
                    out.extend(inner["minecraftRoot"].as_str().map(Into::into));
                }
                out.push(home.join("curseforge/minecraft"));
            }
            "prism" => out.push(appdata.join("PrismLauncher")),
            _ => {}
        }
    }
    out.retain(|p: &std::path::PathBuf| p.is_dir());
    crate::size::separate(out)
}

/// Modrinth can keep its data somewhere else. Opened read-only.
fn modrinth_custom(db: &Path) -> Option<std::path::PathBuf> {
    use rusqlite::{Connection, OpenFlags};
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let dir: Option<String> = c.query_row("SELECT custom_dir FROM settings", [], |r| r.get(0)).ok()?;
    dir.filter(|d| !d.is_empty()).map(Into::into)
}
