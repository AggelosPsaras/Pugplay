use std::path::PathBuf;

/// How a running program is recognised as this game.
#[derive(Debug, Clone, PartialEq)]
pub enum Detect {
    /// Any program running from inside this folder.
    Folder(PathBuf),
    /// One specific program (games added by hand).
    Exe(PathBuf),
    /// Minecraft instances share one Java program, so look for the
    /// instance folder in its command line instead.
    JavaInstance(PathBuf),
}

impl Detect {
    pub fn path(&self) -> &PathBuf {
        match self {
            Detect::Folder(p) | Detect::Exe(p) | Detect::JavaInstance(p) => p,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Detect::Folder(_) => "folder",
            Detect::Exe(_) => "exe",
            Detect::JavaInstance(_) => "java",
        }
    }
    pub fn from_parts(kind: &str, path: String) -> Self {
        let p = PathBuf::from(path);
        match kind {
            "exe" => Detect::Exe(p),
            "java" => Detect::JavaInstance(p),
            _ => Detect::Folder(p),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    /// Stable id, for example "steam:570".
    pub id: String,
    pub name: String,
    pub store: String,
    pub detect: Detect,
    /// A link (steam://...) or a program path. None if it can't be started directly.
    pub launch: Option<String>,
    pub launch_args: String,
    /// Program names used only when Windows hides the full path from us.
    pub exe_names: Vec<String>,
    /// For apps that linger in the background: only count a session
    /// while the window is actually being used.
    pub foreground_only: bool,
    /// Minutes the store already recorded before we started tracking.
    pub prior_minutes: i64,
    /// When the store says it was last played (Unix time), or 0.
    pub store_last_played: i64,
}

impl Game {
    pub fn new(store: &str, key: &str, name: &str, detect: Detect) -> Self {
        Game {
            id: format!("{}:{}", store.to_lowercase().replace(' ', ""), key),
            name: name.to_string(),
            store: store.to_string(),
            detect,
            launch: None,
            launch_args: String::new(),
            exe_names: vec![],
            foreground_only: false,
            prior_minutes: 0,
            store_last_played: 0,
        }
    }
}
