//! PugSkins: a preferred League of Legends skin for every champion. `league`
//! talks to the League client, `skins` understands its answers, and this keeps
//! the player's choices. So far League itself is only read.

mod league;
mod skins;

use league::{json, Client, Problem};
use pugplay::plugins::{Data, Plugin};
use serde::Deserialize;
use serde_json::{json as j, Value};
use skins::{Champion, Choices};
use std::sync::Mutex;

const SUMMONER: &str = "/lol-summoner/v1/current-summoner";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
const SAVED: &str = "/lol-settings/v2/account/LCUPreferences/champ-select";

pub struct PugSkins {
    league: Box<dyn Client>,
    data: Mutex<Option<Data>>,
    /// Whose champions the page last got, and which.
    loaded: Mutex<Option<(i64, Vec<Champion>)>>,
}

#[derive(Deserialize)]
struct Choose {
    account: i64,
    champion: i64,
    /// None forgets the choice, so League's own counts again.
    skin: Option<i64>,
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
        PugSkins { league, data: Mutex::new(None), loaded: Mutex::new(None) }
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

    fn load(&self) -> Result<Value, String> {
        let account = self.account().map_err(said)?;
        let all = json(&*self.league, &format!("/lol-champions/v1/inventories/{account}/champions")).map_err(said)?;
        let champions = skins::champions(&all);
        if champions.is_empty() {
            return Err("League hasn't loaded your champions yet".into());
        }
        let saved = json(&*self.league, SAVED).map_err(said)?;
        let saved = skins::saved(&saved).ok_or("League didn't say which skins it has saved")?;
        // Choices can only be for the account the champions are from.
        if self.account().map_err(said)? != account {
            return Err("The League account changed. Try again.".into());
        }
        let answer = j!({ "account": account, "champions": champions, "saved": saved, "choices": self.choices(account)? });
        *self.loaded.lock().unwrap() = Some((account, champions));
        Ok(answer)
    }

    /// Remembers a choice on this PC and returns all of them.
    fn choose(&self, c: Choose) -> Result<Value, String> {
        // Held until it is saved, so two quick choices can't undo each other.
        let loaded = self.loaded.lock().unwrap();
        let Some((_, champions)) = loaded.as_ref().filter(|(a, _)| *a == c.account) else {
            return Err("The League account changed. Open PugSkins again.".into());
        };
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
}

fn file(account: i64) -> String {
    format!("choices-{account}")
}

impl Plugin for PugSkins {
    fn start(&self, data: &Data) -> Result<(), String> {
        *self.data.lock().unwrap() = Some(data.clone());
        Ok(())
    }

    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            "status" => Ok(self.status()),
            "load" => self.load(),
            "choose" => self.choose(serde_json::from_value(args).map_err(|e| e.to_string())?),
            "picture" => league::picture(&*self.league, args.as_str().unwrap_or_default()).map(Value::from).map_err(said),
            _ => Err(format!("There is no \"{name}\"")),
        }
    }
}

#[cfg(test)]
mod tests;
