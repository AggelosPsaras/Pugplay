//! Talks to the League client that runs on this PC, the way its own window
//! does. Nothing here can reach another computer, and the only thing it can
//! change is the page of settings with the last used skins.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Why League can't answer right now.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    Closed,
    /// Open, but nobody is logged in yet.
    Login,
    /// Something unexpected, to show as it is.
    Other(String),
}

pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The settings League keeps for champion select.
pub const SETTINGS: &str = "/lol-settings/v2/account/LCUPreferences/champ-select";

/// The tests have a League of their own.
pub trait Client: Send + Sync {
    /// One GET request.
    fn get(&self, path: &str) -> Result<Answer, Problem>;
    /// Something that is different each time League is opened, or None while it's
    /// closed. Only looks at a file, without asking League.
    fn running(&self) -> Option<String>;
    /// Sends `SETTINGS`, whole. Returns League's status.
    fn save(&self, settings: &Value) -> Result<u16, Problem>;
}

pub fn json(c: &dyn Client, path: &str) -> Result<Value, Problem> {
    let a = c.get(path)?;
    if a.status != 200 {
        return Err(Problem::Other(format!("League answered with error {}", a.status)));
    }
    serde_json::from_slice(&a.body).map_err(|_| Problem::Other("League's answer can't be read".into()))
}

/// The port and password League writes down while it runs. Has no Debug, so
/// the password can't end up in a message.
struct Lock {
    port: u16,
    password: String,
}

impl Lock {
    fn read(text: &str) -> Option<Lock> {
        let p: Vec<&str> = text.trim().split(':').collect();
        let [_, _, port, password, "https"] = p[..] else { return None };
        (!password.is_empty()).then_some(Lock { port: port.parse().ok()?, password: password.into() })
    }
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// League's folder, as Riot's launcher wrote it down.
fn folder() -> Option<PathBuf> {
    let data = std::env::var("PROGRAMDATA").ok()?;
    let games = pugplay::scan::riot(Path::new(&data));
    games.into_iter().find(|g| g.id == pugplay::matcher::LEAGUE).map(|g| g.detect.path().clone())
}

pub struct Local {
    agent: ureq::Agent,
    find: fn() -> Option<PathBuf>,
    /// Where League was last found, as looking for it reads several files.
    found: Mutex<Option<PathBuf>>,
}

impl Local {
    pub fn new() -> Self {
        Self::at(folder)
    }

    pub fn at(find: fn() -> Option<PathBuf>) -> Self {
        // League makes its own certificate, so it can't be checked. That is only
        // fine because `get` never asks anything but 127.0.0.1.
        let tls = ureq::tls::TlsConfig::builder().disable_verification(true).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        Local { agent, find, found: Mutex::new(None) }
    }
}

impl Local {
    fn lockfile(&self) -> Option<PathBuf> {
        let mut found = self.found.lock().unwrap();
        if !found.as_ref().is_some_and(|f| f.is_dir()) {
            *found = (self.find)();
        }
        found.as_ref().map(|f| f.join("lockfile"))
    }

    /// The address for a path, and what proves that we may ask.
    fn door(&self, path: &str) -> Result<(String, String), Problem> {
        if !path.starts_with('/') {
            return Err(Problem::Other("That isn't something to ask League".into()));
        }
        let file = self.lockfile().ok_or(Problem::Closed)?;
        let text = match std::fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Problem::Closed),
            Err(_) => return Err(Problem::Other("League's lockfile can't be read".into())),
        };
        // Empty for a moment while League starts.
        let Some(lock) = Lock::read(&text) else { return Err(Problem::Closed) };
        let auth = format!("Basic {}", base64(format!("riot:{}", lock.password).as_bytes()));
        Ok((format!("https://127.0.0.1:{}{path}", lock.port), auth))
    }
}

fn why(e: ureq::Error) -> Problem {
    match e {
        ureq::Error::Timeout(_) => Problem::Other("League doesn't answer".into()),
        // The lockfile stays behind if League crashed.
        _ => Problem::Closed,
    }
}

impl Client for Local {
    fn get(&self, path: &str) -> Result<Answer, Problem> {
        let (url, auth) = self.door(path)?;
        let mut r = self.agent.get(url).header("Authorization", auth).call().map_err(why)?;
        let body = r.body_mut().with_config().limit(64 * 1024 * 1024).read_to_vec();
        Ok(Answer { status: r.status().as_u16(), body: body.map_err(|_| Problem::Other("League stopped answering".into()))? })
    }

    fn running(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.lockfile()?).ok()?;
        // Its process and port, and never the password.
        Lock::read(&text).and_then(|l| Some(format!("{}:{}", text.split(':').nth(1)?, l.port)))
    }

    fn save(&self, settings: &Value) -> Result<u16, Problem> {
        let (url, auth) = self.door(SETTINGS)?;
        let r = self.agent.patch(url).header("Authorization", auth).header("Content-Type", "application/json").send(settings.to_string());
        Ok(r.map_err(why)?.status().as_u16())
    }
}

/// The name to keep one of League's pictures under. None if it isn't one.
pub fn picture_file(path: &str) -> Option<String> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"/._-".contains(&b);
    let name = path.strip_prefix("/lol-game-data/assets/")?;
    (!name.is_empty() && name.len() < 200 && !name.contains("..") && name.bytes().all(fine)).then(|| name.replace('/', "_").to_lowercase())
}

fn kind(data: &[u8]) -> Option<&'static str> {
    pugplay::covers::image_ext(data).map(|k| if k == "jpg" { "jpeg" } else { k })
}

/// A picture, kept in `dir` from the first time on.
pub fn picture(c: &dyn Client, dir: &Path, path: &str) -> Result<Vec<u8>, Problem> {
    let name = picture_file(path).ok_or_else(|| Problem::Other("That isn't one of League's pictures".into()))?;
    let file = dir.join(&name);
    if let Some(d) = std::fs::read(&file).ok().filter(|d| kind(d).is_some()) {
        return Ok(d);
    }
    let a = c.get(path)?;
    if a.status != 200 || kind(&a.body).is_none() {
        return Err(Problem::Other("League doesn't have that picture".into()));
    }
    // Under another name first, so there is never half a picture. Two can do this
    // at once. If it can't be kept, it can still be shown.
    static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let new = dir.join(format!("{}.new", TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if std::fs::write(&new, &a.body).and_then(|_| std::fs::rename(&new, &file)).is_err() {
        let _ = std::fs::remove_file(&new);
    }
    Ok(a.body)
}

/// A picture as an address the page can show.
pub fn address(picture: &[u8]) -> String {
    format!("data:image/{};base64,{}", kind(picture).unwrap_or("png"), base64(picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_standard() {
        let all: Vec<String> = ["", "f", "fo", "foo", "riot:a"].iter().map(|s| base64(s.as_bytes())).collect();
        assert_eq!(all, ["", "Zg==", "Zm8=", "Zm9v", "cmlvdDph"]);
    }

    #[test]
    fn only_a_complete_lockfile_counts() {
        let l = Lock::read("LeagueClient:1:2999:secret:https\n").unwrap();
        assert_eq!((l.port, l.password.as_str()), (2999, "secret"));
        for bad in ["", "LeagueClient:1:2999", "L:1:x:secret:https", "L:1:2999::https", "L:1:2999:secret:http"] {
            assert!(Lock::read(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn closed_without_a_lockfile() {
        assert_eq!(Local::at(|| None).get("/x").err(), Some(Problem::Closed));
        assert_eq!(Local::at(|| Some("no such folder".into())).get("/x").err(), Some(Problem::Closed));
        assert!(matches!(Local::at(|| None).get("@example.com/"), Err(Problem::Other(_))));
    }
}
