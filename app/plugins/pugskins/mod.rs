//! PugSkins: a preferred League of Legends skin for every champion. `league`
//! talks to the League client, `skins` understands its answers, and this keeps
//! the player's choices and saves them to League when asked. Every save makes a
//! backup first and is read back afterwards.
//!
//! Champions, owned skins and their pictures are kept on this PC. Each time
//! League is opened, what has changed since is added.

mod league;
mod skins;

use league::{json, Client, Problem, SETTINGS};
use pugplay::plugins::{Data, Plugin};
use serde::{Deserialize, Serialize};
use serde_json::{json as j, Value};
use skins::{Champion, Choices};
use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const SUMMONER: &str = "/lol-summoner/v1/current-summoner";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
/// How many backups to keep for each account, and always the very first.
const BACKUPS: usize = 30;

/// How often to see whether League was opened.
const LOOK: Duration = Duration::from_secs(10);

pub struct PugSkins {
    core: Arc<Core>,
    look: Duration,
    watch: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
}

struct Core {
    league: Box<dyn Client>,
    data: Mutex<Option<Data>>,
    /// Held while anything is changed, so two changes can't undo each other.
    turn: Mutex<()>,
}

/// What is kept of an account, to show while League is closed.
#[derive(Serialize, Deserialize, PartialEq)]
struct Kept {
    champions: Vec<Champion>,
    /// What League had saved when last seen.
    saved: Choices,
}

#[derive(Deserialize)]
struct Choose {
    account: i64,
    champion: i64,
    /// None forgets the choice, so League's own counts again.
    skin: Option<i64>,
}

#[derive(Deserialize)]
struct Many {
    account: i64,
    choices: Choices,
}

#[derive(Deserialize)]
struct Restore {
    account: i64,
    backup: String,
}

/// The settings as they were before a save.
#[derive(Serialize, Deserialize, PartialEq)]
struct Backup {
    /// In milliseconds since 1970.
    at: i64,
    /// What the save was about to change.
    changes: Choices,
    /// The save was itself a restore.
    restore: bool,
    settings: Value,
}

fn said(p: Problem) -> String {
    match p {
        Problem::Closed => "League is closed".into(),
        Problem::Login => "Log in to League first".into(),
        Problem::Other(e) => e,
    }
}

impl PugSkins {
    pub fn new() -> Self {
        Self::with(Box::new(league::Local::new()))
    }

    pub fn with(league: Box<dyn Client>) -> Self {
        let core = Core { league, data: Mutex::new(None), turn: Mutex::new(()) };
        PugSkins { core: Arc::new(core), look: LOOK, watch: Mutex::new(None) }
    }
}

impl Core {
    /// Waits for League to be opened, each time, and then adds what is new.
    fn watch(&self, look: Duration, stop: &Receiver<()>) {
        pugplay::win::background_thread();
        let mut done = None;
        while stop.recv_timeout(look) == Err(RecvTimeoutError::Timeout) {
            let now = self.league.running();
            if now.is_none() {
                done = None;
            } else if now != done && self.sync(stop) {
                done = now;
            }
        }
    }

    /// Whether everything is up to date. If not, it has to be tried again: League
    /// can still be starting, nobody can be logged in, or a game can be running.
    fn sync(&self, stop: &Receiver<()>) -> bool {
        let quiet = || matches!(self.status()["state"].as_str(), Some("ready" | "select" | "busy"));
        if !quiet() {
            return false;
        }
        let Ok((_, kept)) = self.refresh() else { return false };
        let Ok(dir) = self.data().and_then(|d| d.folder(PICTURES)) else { return false };
        let paths: BTreeSet<&str> = kept.champions.iter().flat_map(|c| &c.skins).map(|s| s.tile.as_str()).collect();
        let missing = paths.into_iter().filter(|p| league::picture_file(p).is_some_and(|f| !dir.join(f).is_file()));
        for (n, path) in missing.enumerate() {
            // A short rest between them, so League and the PC don't notice.
            if stop.recv_timeout(Duration::from_millis(15)) != Err(RecvTimeoutError::Timeout) || (n % 20 == 19 && !quiet()) {
                return false;
            }
            if league::picture(&*self.league, &dir, path) == Err(Problem::Closed) {
                return false;
            }
        }
        true
    }

    /// Asks League for everything, and writes down what is different.
    fn refresh(&self) -> Result<(i64, Kept), String> {
        let account = self.account().map_err(said)?;
        let champions = self.champions(account)?;
        let (_, saved) = self.settings()?;
        // All of it has to be from the same account.
        if self.account().map_err(said)? != account {
            return Err("The League account changed. Try again.".into());
        }
        let _turn = self.turn.lock().unwrap();
        let (data, kept) = (self.data()?, Kept { champions, saved });
        // One that can't be read is simply replaced, as League has it all.
        if self.kept(account).ok().flatten().as_ref() != Some(&kept) {
            data.save(&skins_of(account), &kept)?;
        }
        if data.load::<i64>(LAST).ok().flatten() != Some(account) {
            data.save(LAST, &account)?;
        }
        Ok((account, kept))
    }

    fn kept(&self, account: i64) -> Result<Option<Kept>, String> {
        self.data()?.load(&skins_of(account))
    }

    fn answer(&self, account: i64, k: &Kept) -> Result<Value, String> {
        Ok(j!({
            "account": account, "champions": k.champions, "saved": k.saved,
            "choices": self.choices(account)?, "sent": self.sent(account)?,
        }))
    }

    /// What was kept for an account, or for the last one. Null if there is nothing.
    fn stored(&self, account: Option<i64>) -> Result<Value, String> {
        let Some(account) = account.or(self.data()?.load(LAST).ok().flatten()) else { return Ok(Value::Null) };
        match self.kept(account) {
            Ok(Some(k)) => self.answer(account, &k),
            _ => Ok(Value::Null),
        }
    }

    /// The champions a choice can be for.
    fn known(&self, account: i64) -> Result<Vec<Champion>, String> {
        Ok(self.kept(account)?.ok_or("Open League once, so PugSkins knows your skins")?.champions)
    }

    /// Who is logged in, by League's number for the account.
    fn account(&self) -> Result<i64, Problem> {
        let a = self.league.get(SUMMONER)?;
        let id = serde_json::from_slice::<Value>(&a.body).ok().and_then(|v| v["summonerId"].as_i64());
        match id {
            Some(id) if a.status == 200 && id > 0 => Ok(id),
            _ => Err(Problem::Login),
        }
    }

    /// "closed", "login", "select", "game", "busy", "ready" or "error".
    fn status(&self) -> Value {
        let look = || {
            let account = self.account()?;
            let phase = json(&*self.league, PHASE)?;
            Ok((account, match phase.as_str() {
                Some("None" | "Lobby") => "ready",
                Some("ChampSelect") => "select",
                Some("GameStart" | "InProgress" | "Reconnect") => "game",
                _ => "busy",
            }))
        };
        match look() {
            Ok((account, state)) => j!({ "state": state, "account": account }),
            Err(Problem::Closed) => j!({ "state": "closed" }),
            Err(Problem::Login) => j!({ "state": "login" }),
            Err(Problem::Other(e)) => j!({ "state": "error", "error": e }),
        }
    }

    fn data(&self) -> Result<Data, String> {
        self.data.lock().unwrap().clone().ok_or_else(|| "PugSkins hasn't started".into())
    }

    fn choices(&self, account: i64) -> Result<Choices, String> {
        Ok(self.data()?.load(&file(account))?.unwrap_or_default())
    }

    /// What was last saved to League, to notice when League has changed it since.
    fn sent(&self, account: i64) -> Result<Choices, String> {
        Ok(self.data()?.load(&format!("sent-{account}"))?.unwrap_or_default())
    }

    fn champions(&self, account: i64) -> Result<Vec<Champion>, String> {
        let all = json(&*self.league, &format!("/lol-champions/v1/inventories/{account}/champions")).map_err(said)?;
        let champions = skins::champions(&all);
        if champions.is_empty() || !skins::ready(&all) {
            return Err("League hasn't loaded your champions yet".into());
        }
        Ok(champions)
    }

    /// League's settings as they are, and the skins in them.
    fn settings(&self) -> Result<(Value, Choices), String> {
        let all = json(&*self.league, SETTINGS).map_err(said)?;
        let saved = skins::saved(&all).ok_or("League didn't say which skins it has saved")?;
        Ok((all, saved))
    }

    fn load(&self) -> Result<Value, String> {
        let (account, kept) = self.refresh()?;
        self.answer(account, &kept)
    }

    /// Remembers a choice on this PC and returns all of them.
    fn choose(&self, c: Choose) -> Result<Value, String> {
        let _turn = self.turn.lock().unwrap();
        let champions = self.known(c.account)?;
        let champion = champions.iter().find(|x| x.id == c.champion).ok_or("There is no such champion")?;
        let mut all = self.choices(c.account)?;
        match c.skin {
            Some(s) if champion.has(s) => all.insert(c.champion, s),
            Some(_) => return Err("You don't own that skin".into()),
            None => all.remove(&c.champion),
        };
        self.data()?.save(&file(c.account), &all)?;
        Ok(j!(all))
    }

    /// Puts other choices in place of all there are.
    fn choose_all(&self, m: Many) -> Result<Value, String> {
        let _turn = self.turn.lock().unwrap();
        owns(&self.known(m.account)?, &m.choices)?;
        self.data()?.save(&file(m.account), &m.choices)?;
        Ok(j!(m.choices))
    }

    /// Whether League can be changed now, and still for the same account.
    fn safe(&self, account: i64) -> Result<(), String> {
        let s = self.status();
        match s["state"].as_str() {
            Some("ready") if s["account"] == account => Ok(()),
            Some("ready") => Err("The League account changed. Nothing was saved.".into()),
            Some("closed") => Err("League is closed. Nothing was saved.".into()),
            Some("login") => Err("You aren't logged in to League. Nothing was saved.".into()),
            Some("select") => Err("You're in champion select. Nothing was saved.".into()),
            Some("game") => Err("You're in a game. Nothing was saved.".into()),
            Some("busy") => Err("League is busy with a queue or the end of a game. Nothing was saved.".into()),
            _ => Err(format!("{}. Nothing was saved.", s["error"].as_str().unwrap_or("League can't be reached"))),
        }
    }

    /// Changes these skins in League and nothing else. `original` is what League
    /// had when the changes were worked out.
    fn write(&self, account: i64, original: &Value, changes: &Choices, restore: bool) -> Result<(), String> {
        let data = self.data()?;
        let now = std::time::UNIX_EPOCH.elapsed().map_err(|e| e.to_string())?.as_millis() as i64;
        let backup = Backup { at: now, changes: changes.clone(), restore, settings: original.clone() };
        let name = format!("{}{now}", backups(account));
        data.save(&name, &backup)?;
        if data.load::<Backup>(&name)?.as_ref() != Some(&backup) {
            return Err("The backup isn't right. Nothing was saved.".into());
        }

        let mut wanted = original.clone();
        for (c, s) in changes {
            wanted["data"]["skins"][c.to_string()] = j!(s);
        }
        // A last look, as making the backup took a moment.
        self.safe(account)?;
        if self.settings()?.0 != *original {
            return Err("League's settings changed in the meantime. Nothing was saved. Try again.".into());
        }
        // All of it is sent, so it doesn't matter whether League merges or replaces.
        let answer = self.league.save(&wanted);
        // Only reading it back tells what happened, also if the answer was an error.
        let after = self.settings().map_err(|e| format!("{e}. It isn't known whether League saved your skins. Check again when it's back."))?.0;
        if after == wanted {
            // The backup is what matters, and it's there.
            let _ = self.tidy(account);
            Ok(())
        } else if after == *original {
            Err(match answer {
                Ok(200..=299) => "League didn't keep the change. Your skins there are as they were.".into(),
                Ok(s) => format!("League refused to save, with error {s}. Your skins there are as they were."),
                Err(p) => format!("{}. Your skins in League are as they were.", said(p)),
            })
        } else {
            Err("League saved something else than it was sent. Use Restore to go back to how it was.".into())
        }
    }

    /// Keeps the first backup, which is from before PugSkins changed anything, and the newest.
    fn tidy(&self, account: i64) -> Result<(), String> {
        let data = self.data()?;
        let all = self.backup_names(account)?;
        let old = all.len().saturating_sub(BACKUPS);
        all.iter().skip(1).take(old).try_for_each(|n| data.remove(n))
    }

    /// The oldest first.
    fn backup_names(&self, account: i64) -> Result<Vec<String>, String> {
        Ok(self.data()?.names()?.into_iter().filter(|n| n.starts_with(&backups(account))).collect())
    }

    /// Saves the choices that League doesn't have yet. `choices` is what the page
    /// showed would change, and nothing else is ever saved.
    fn save(&self, m: Many) -> Result<Value, String> {
        let _turn = self.turn.lock().unwrap();
        self.safe(m.account)?;
        let (original, saved) = self.settings()?;
        let all = self.choices(m.account)?;
        let changes: Choices = all.into_iter().filter(|(c, s)| saved.get(c).unwrap_or(&(c * 1000)) != s).collect();
        if changes != m.choices {
            return Err("Something changed since you looked. Nothing was saved. Check the list and try again.".into());
        }
        if changes.is_empty() {
            return Err("There is nothing to save".into());
        }
        if saved.is_empty() {
            return Err("League has no saved skins yet, which can also mean it isn't ready. Nothing was saved.".into());
        }
        // Asked again, as a skin can be refunded.
        owns(&self.champions(m.account)?, &changes)?;
        self.write(m.account, &original, &changes, false)?;
        let mut sent = self.sent(m.account)?;
        sent.extend(&changes);
        self.data()?.save(&format!("sent-{}", m.account), &sent)?;
        Ok(j!(changes.len()))
    }

    /// The newest first.
    fn backups(&self, account: i64) -> Result<Value, String> {
        let data = self.data()?;
        let one = |n: String| {
            let b = data.load::<Backup>(&n).ok()??;
            Some(j!({ "id": n, "at": b.at, "count": b.changes.len(), "restore": b.restore }))
        };
        Ok(self.backup_names(account)?.into_iter().rev().filter_map(one).collect())
    }

    /// Puts every skin back as it was in a backup. Nothing else in it, such as
    /// summoner spells, which can have changed since.
    fn restore(&self, r: Restore) -> Result<Value, String> {
        let _turn = self.turn.lock().unwrap();
        if !self.backup_names(r.account)?.contains(&r.backup) {
            return Err("That backup is gone".into());
        }
        let data = self.data()?;
        let backup: Backup = data.load(&r.backup)?.ok_or("That backup is gone")?;
        let old = skins::saved(&backup.settings).filter(|o| !o.is_empty()).ok_or("That backup is damaged")?;
        self.safe(r.account)?;
        let (original, saved) = self.settings()?;
        let mut changes: Choices = old.iter().filter(|(c, s)| saved.get(c) != Some(s)).map(|(c, s)| (*c, *s)).collect();
        // League had nothing for these, which is the same as the default skin.
        changes.extend(saved.iter().filter(|(c, s)| !old.contains_key(c) && **s != *c * 1000).map(|(c, _)| (*c, c * 1000)));
        if !changes.is_empty() {
            self.write(r.account, &original, &changes, true)?;
        }
        // Otherwise the choices would be waiting to undo this.
        let after = |c: &i64| changes.get(c).or(saved.get(c)).copied().unwrap_or(c * 1000);
        let keep = |mut all: Choices| {
            all.retain(|c, s| after(c) == *s);
            all
        };
        data.save(&file(r.account), &keep(self.choices(r.account)?))?;
        data.save(&format!("sent-{}", r.account), &keep(self.sent(r.account)?))?;
        Ok(j!(changes.len()))
    }
}

fn owns(champions: &[Champion], choices: &Choices) -> Result<(), String> {
    let fine = |(c, s): (&i64, &i64)| champions.iter().any(|x| x.id == *c && x.has(*s));
    if choices.iter().all(fine) { Ok(()) } else { Err("You don't own one of those skins".into()) }
}

/// The account that was last seen.
const LAST: &str = "last-account";
const PICTURES: &str = "pictures";

fn skins_of(account: i64) -> String {
    format!("skins-{account}")
}

fn backups(account: i64) -> String {
    format!("backup-{account}-")
}

fn file(account: i64) -> String {
    format!("choices-{account}")
}

impl Plugin for PugSkins {
    fn start(&self, data: &Data) -> Result<(), String> {
        *self.core.data.lock().unwrap() = Some(data.clone());
        let (stop, stopped) = mpsc::channel();
        let (core, look) = (self.core.clone(), self.look);
        let thread = std::thread::Builder::new().name("pugskins".into()).spawn(move || core.watch(look, &stopped)).map_err(|e| e.to_string())?;
        *self.watch.lock().unwrap() = Some((stop, thread));
        Ok(())
    }

    /// Waits for a save to finish, and for the watching to end.
    fn stop(&self) {
        drop(self.core.turn.lock());
        if let Some((stop, thread)) = self.watch.lock().unwrap().take() {
            drop(stop);
            let _ = thread.join();
        }
    }

    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        fn read<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
            serde_json::from_value(v).map_err(|e| e.to_string())
        }
        let core = &self.core;
        match name {
            "status" => Ok(core.status()),
            "load" => core.load(),
            "stored" => core.stored(read(args)?),
            "choose" => core.choose(read(args)?),
            "chooseAll" => core.choose_all(read(args)?),
            "save" => core.save(read(args)?),
            "backups" => core.backups(read(args)?),
            "restore" => core.restore(read(args)?),
            "picture" => {
                let dir = core.data()?.folder(PICTURES)?;
                let picture = league::picture(&*core.league, &dir, args.as_str().unwrap_or_default()).map_err(said)?;
                Ok(league::address(&picture).into())
            }
            _ => Err(format!("There is no \"{name}\"")),
        }
    }
}

#[cfg(test)]
mod tests;
