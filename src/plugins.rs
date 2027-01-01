//! Optional parts that come with PugPlay and can be turned on and off. Each has
//! its own folder in `app/plugins` with a `plugin.json`. One that fails is
//! switched off with its error, and the rest of PugPlay goes on.

use crate::update;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

/// What `plugin.json` says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// The same as its folder's name.
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// A picture in its folder.
    pub icon: String,
    /// The page, a .tsx file in its folder.
    pub entry: String,
    /// The oldest PugPlay it works with.
    pub min_pugplay: String,
}

impl Manifest {
    /// Checks everything, so the rest can rely on it.
    pub fn read(text: &str, folder: &str, pugplay: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| format!("Its plugin.json can't be read: {e}"))?;
        let bad = |what: &str| Err(format!("Its plugin.json has a wrong {what}"));
        if m.id != folder || !safe(&m.id) {
            return bad("id");
        }
        if m.name.trim().is_empty() {
            return bad("name");
        }
        if update::version(&m.version).is_none() {
            return bad("version");
        }
        let file = |f: &str, kinds: &[&str]| f.rsplit_once('.').is_some_and(|(n, kind)| safe(n) && kinds.contains(&kind));
        if !file(&m.icon, &["svg", "png"]) {
            return bad("icon");
        }
        if !file(&m.entry, &["tsx"]) {
            return bad("entry");
        }
        match update::version(&m.min_pugplay) {
            None => bad("minPugplay"),
            needs if needs > update::version(pugplay) => Err(format!("It needs PugPlay {} or newer", m.min_pugplay)),
            _ => Ok(m),
        }
    }
}

/// Fine as a file name anywhere, and never a path.
fn safe(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A plugin's own folder for settings and data. It is made by the first save.
#[derive(Debug, Clone)]
pub struct Data(PathBuf);

impl Data {
    pub fn new(dir: PathBuf) -> Self {
        Data(dir)
    }

    fn file(&self, name: &str) -> Result<PathBuf, String> {
        if !safe(name) {
            return Err(format!("\"{name}\" can't be a file name"));
        }
        Ok(self.0.join(format!("{name}.json")))
    }

    /// None if it was never saved. Something unreadable is an error, so it isn't
    /// taken for nothing and then overwritten.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, String> {
        let file = self.file(name)?;
        match std::fs::read(&file) {
            Ok(d) => serde_json::from_slice(&d).map(Some).map_err(|e| format!("{name}.json can't be read: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{name}.json can't be read: {e}")),
        }
    }

    /// Writes beside the old file first, so a crash never leaves half of one.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let file = self.file(name)?;
        let text = |e: &dyn std::fmt::Display| format!("{name}.json can't be saved: {e}");
        let data = serde_json::to_vec_pretty(value).map_err(|e| text(&e))?;
        let new = file.with_extension("json.new");
        std::fs::create_dir_all(&self.0)
            .and_then(|_| std::fs::write(&new, data))
            .and_then(|_| std::fs::rename(&new, &file))
            .map_err(|e| text(&e))
    }
}

impl Data {
    /// Everything that was saved, in order.
    pub fn names(&self) -> Result<Vec<String>, String> {
        let all = match std::fs::read_dir(&self.0) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(format!("The plugin's folder can't be read: {e}")),
        };
        let name = |f: std::fs::DirEntry| f.file_name().to_str()?.strip_suffix(".json").map(String::from);
        let mut names: Vec<String> = all.flatten().filter_map(name).collect();
        names.sort();
        Ok(names)
    }

    /// A folder inside for other files, such as pictures. It is made if needed.
    pub fn folder(&self, name: &str) -> Result<PathBuf, String> {
        if !safe(name) {
            return Err(format!("\"{name}\" can't be a folder name"));
        }
        let dir = self.0.join(name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("The folder {name} can't be made: {e}"))?;
        Ok(dir)
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        std::fs::remove_file(self.file(name)?).map_err(|e| format!("{name}.json can't be deleted: {e}"))
    }
}

/// The part of a plugin that runs outside its page.
pub trait Plugin: Send + Sync {
    /// Runs away from the window's thread.
    fn start(&self, _data: &Data) -> Result<(), String> {
        Ok(())
    }

    /// Ends everything `start` and `call` began. Also called if `start` failed.
    fn stop(&self) {}

    /// Answers the plugin's page. Several can run at once.
    fn call(&self, name: &str, _args: Value) -> Result<Value, String> {
        Err(format!("There is no \"{name}\""))
    }
}

/// How a plugin is built into PugPlay.
pub struct Source {
    pub folder: &'static str,
    pub manifest: &'static str,
    pub make: fn() -> Box<dyn Plugin>,
}

#[derive(Clone)]
enum State {
    Off,
    Starting,
    On(Arc<dyn Plugin>),
    /// What went wrong. Turning it on again tries again.
    Failed(String),
}

struct Slot {
    source: Source,
    manifest: Result<Manifest, String>,
    /// Held while starting or stopping, so the two never overlap.
    turn: Mutex<()>,
    state: Mutex<State>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Info {
    pub id: String,
    /// None if it can't be used at all.
    pub manifest: Option<Manifest>,
    /// "off", "starting", "on" or "failed".
    pub state: &'static str,
    pub error: Option<String>,
}

pub struct Host {
    dir: PathBuf,
    slots: Vec<Slot>,
    changed: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs a plugin's code. A panic becomes an error, which relies on PugPlay
/// being built without `panic = "abort"`.
fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|p: Box<dyn Any + Send>| {
        let why = p.downcast_ref::<String>().map(String::as_str).or(p.downcast_ref::<&str>().copied());
        format!("It crashed: {}", why.unwrap_or("no reason given"))
    })
}

impl Host {
    /// Nothing runs until `start`. `wanted` tells which ones the player turned on.
    pub fn new(
        dir: PathBuf,
        pugplay: &str,
        sources: Vec<Source>,
        wanted: impl Fn(&str) -> bool,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Host {
        let slots = sources.into_iter().map(|source| {
            let manifest = Manifest::read(source.manifest, source.folder, pugplay);
            let state = if manifest.is_ok() && wanted(source.folder) { State::Starting } else { State::Off };
            Slot { source, manifest, turn: Mutex::new(()), state: Mutex::new(state) }
        });
        Host { dir, slots: slots.collect(), changed: Box::new(changed) }
    }

    /// Starts the wanted ones. Each has its own thread, so a slow one holds up no other.
    pub fn start(self: &Arc<Self>) {
        for (i, s) in self.slots.iter().enumerate() {
            if matches!(*lock(&s.state), State::Starting) {
                let host = self.clone();
                std::thread::spawn(move || {
                    let s = &host.slots[i];
                    let _turn = lock(&s.turn);
                    // It can have been turned off before its turn came.
                    if matches!(*lock(&s.state), State::Starting) {
                        host.run(s);
                    }
                });
            }
        }
    }

    pub fn list(&self) -> Vec<Info> {
        let info = |s: &Slot| {
            let (state, error) = match &*lock(&s.state) {
                _ if s.manifest.is_err() => ("failed", s.manifest.clone().err()),
                State::Off => ("off", None),
                State::Starting => ("starting", None),
                State::On(_) => ("on", None),
                State::Failed(e) => ("failed", Some(e.clone())),
            };
            Info { id: s.source.folder.into(), manifest: s.manifest.clone().ok(), state, error }
        };
        self.slots.iter().map(info).collect()
    }

    fn slot(&self, id: &str) -> Result<&Slot, String> {
        self.slots.iter().find(|s| s.source.folder == id).ok_or_else(|| "There is no such plugin".into())
    }

    fn set(&self, s: &Slot, state: State) {
        let old = std::mem::replace(&mut *lock(&s.state), state);
        // A plugin's own cleanup can crash as well.
        let _ = guard(move || drop(old));
        (self.changed)();
    }

    /// Call while holding the slot's turn.
    fn run(&self, s: &Slot) {
        let data = Data::new(self.dir.join(s.source.folder));
        let started = guard(|| {
            let p: Arc<dyn Plugin> = Arc::from((s.source.make)());
            (p.clone(), guard(|| p.start(&data)).and_then(|r| r))
        });
        let state = match started {
            Ok((p, Ok(()))) => State::On(p),
            Ok((p, Err(e))) => {
                let _ = guard(|| p.stop());
                let _ = guard(move || drop(p));
                State::Failed(e)
            }
            Err(e) => State::Failed(e),
        };
        // Turned off while it was starting.
        if !matches!(*lock(&s.state), State::Starting) {
            if let State::On(p) = state {
                let _ = guard(move || p.stop());
            }
            return;
        }
        self.set(s, state);
    }

    /// Returns once it has started or stopped. Whether it then works is in `list`.
    pub fn turn(&self, id: &str, on: bool) -> Result<(), String> {
        let s = self.slot(id)?;
        if let Err(e) = &s.manifest {
            return Err(e.clone());
        }
        if !on && matches!(*lock(&s.state), State::Starting) {
            // It can hang, so this doesn't wait. `run` stops it if it ever gets there.
            self.set(s, State::Off);
            return Ok(());
        }
        let _turn = match s.turn.try_lock() {
            Err(TryLockError::WouldBlock) => return Err("It is still starting or stopping. Try again in a moment.".into()),
            Ok(t) => t,
            Err(TryLockError::Poisoned(t)) => t.into_inner(),
        };
        let now = lock(&s.state).clone();
        match (now, on) {
            (State::On(_), true) | (State::Off, false) => {}
            (_, true) => {
                self.set(s, State::Starting);
                self.run(s);
            }
            (State::On(p), false) => {
                // Off first, so its page can't ask for more.
                self.set(s, State::Off);
                guard(|| p.stop())?;
            }
            (_, false) => self.set(s, State::Off),
        }
        Ok(())
    }

    /// A question from a plugin's page. If it crashes, the plugin is switched off.
    pub fn call(&self, id: &str, name: &str, args: Value) -> Result<Value, String> {
        let s = self.slot(id)?;
        let State::On(p) = lock(&s.state).clone() else { return Err("This plugin is off".into()) };
        guard(|| p.call(name, args)).unwrap_or_else(|e| {
            let _turn = lock(&s.turn);
            // Not if it was turned off, or on again, in the meantime.
            let same = matches!(&*lock(&s.state), State::On(now) if Arc::ptr_eq(now, &p));
            if same {
                self.set(s, State::Failed(e.clone()));
                let _ = guard(|| p.stop());
            }
            Err(e)
        })
    }

    /// For when PugPlay quits. It doesn't wait longer than `most` for one that hangs.
    pub fn stop(self: &Arc<Self>, most: Duration) {
        if self.slots.iter().all(|s| matches!(*lock(&s.state), State::Off | State::Failed(_))) {
            return;
        }
        let (done, all) = mpsc::channel::<()>();
        for i in 0..self.slots.len() {
            let (host, done) = (self.clone(), done.clone());
            std::thread::spawn(move || {
                let _ = host.turn(host.slots[i].source.folder, false);
                drop(done);
            });
        }
        drop(done);
        // Ends when every sender is gone.
        let _ = all.recv_timeout(most);
    }
}
