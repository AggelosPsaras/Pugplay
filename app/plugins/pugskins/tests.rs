//! Against a League that only exists here.

use super::league::Answer;
use super::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct Fake {
    /// Nothing for a path means League answers 404.
    pages: HashMap<String, Value>,
    closed: bool,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Fake>>);

impl Client for Shared {
    fn get(&self, path: &str) -> Result<Answer, Problem> {
        let f = self.0.lock().unwrap();
        if f.closed {
            return Err(Problem::Closed);
        }
        Ok(match f.pages.get(path) {
            Some(v) => Answer { status: 200, body: serde_json::to_vec(v).unwrap() },
            None => Answer { status: 404, body: br#"{"errorCode":"RESOURCE_NOT_FOUND"}"#.to_vec() },
        })
    }
}

impl Shared {
    fn set(&self, path: &str, v: Value) {
        self.0.lock().unwrap().pages.insert(path.into(), v);
    }

    /// Logged in as `id`, with the same champions for everyone.
    fn login(&self, id: i64) {
        self.set(SUMMONER, j!({ "summonerId": id }));
        self.set(PHASE, j!("None"));
        self.set(SAVED, j!({ "data": { "skins": { "1": 1000, "7": 7005, "14": 14015 }, "spells": {} }, "schemaVersion": 3 }));
        let skin = |id: i64, owned: bool, chromas: Value| {
            j!({ "id": id, "name": format!("Skin {id}"), "tilePath": format!("/lol-game-data/assets/{id}.jpg"),
                 "ownership": { "owned": owned, "rental": { "rented": !owned } }, "chromas": chromas })
        };
        let chroma = |id: i64, owned: bool| j!({ "id": id, "name": "Ruby", "colors": ["#D33528", "#D33528"], "ownership": { "owned": owned } });
        let champion = |id: i64, name: &str, skins: Value| j!({ "id": id, "name": name, "skins": skins });
        self.set(
            &format!("/lol-champions/v1/inventories/{id}/champions"),
            j!([
                champion(-1, "None", j!([])),
                champion(14, "Sion", j!([skin(14014, true, j!([chroma(14015, true), chroma(14016, false)])), skin(14000, false, j!([]))])),
                champion(7, "LeBlanc", j!([skin(7000, true, j!([])), skin(7005, true, j!([])), skin(7006, false, j!([]))])),
                champion(1, "annie", j!([skin(1000, true, j!([]))])),
                champion(60001, "Annie", j!([skin(60001000, true, j!([]))])),
            ]),
        );
    }
}

struct Setup {
    league: Shared,
    plugin: PugSkins,
    dir: std::path::PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn setup(name: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("pugskins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let league = Shared::default();
    let plugin = PugSkins::with(Box::new(league.clone()));
    plugin.start(&Data::new(dir.clone())).unwrap();
    Setup { league, plugin, dir }
}

impl Setup {
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        self.plugin.call(name, args)
    }
    fn state(&self) -> String {
        self.call("status", j!(null)).unwrap()["state"].as_str().unwrap().into()
    }
    fn choose(&self, account: i64, champion: i64, skin: Option<i64>) -> Result<Value, String> {
        self.call("choose", j!({ "account": account, "champion": champion, "skin": skin }))
    }
}

#[test]
fn says_what_league_is_doing() {
    let s = setup("status");
    s.league.0.lock().unwrap().closed = true;
    assert_eq!(s.state(), "closed");
    assert_eq!(s.call("load", j!(null)), Err("League is closed".into()));
    s.league.0.lock().unwrap().closed = false;
    assert_eq!(s.state(), "login");
    assert_eq!(s.call("load", j!(null)), Err("Log in to League first".into()));
    s.league.login(5);
    for (phase, state) in [
        ("None", "ready"), ("Lobby", "ready"), ("ChampSelect", "select"), ("GameStart", "game"), ("InProgress", "game"),
        ("Reconnect", "game"), ("Matchmaking", "busy"), ("SomethingNew", "busy"),
    ] {
        s.league.set(PHASE, j!(phase));
        assert_eq!(s.state(), state, "{phase}");
    }
    s.league.0.lock().unwrap().pages.remove(PHASE);
    assert_eq!(s.state(), "error");
}

#[test]
fn offers_only_what_is_owned() {
    let s = setup("owned");
    s.league.login(5);
    let all = s.call("load", j!(null)).unwrap();
    let names: Vec<&str> = all["champions"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["annie", "LeBlanc", "Sion"]);
    let ids = |c: usize| -> Vec<i64> { all["champions"][c]["skins"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect() };
    // The default skin also if the champion isn't owned.
    assert_eq!((ids(0), ids(1), ids(2)), (vec![1000], vec![7000, 7005], vec![14000, 14014]));
    assert_eq!(all["champions"][2]["skins"][1]["chromas"], j!([{ "id": 14015, "name": "Ruby", "colors": ["#D33528", "#D33528"] }]));
    assert_eq!(all["saved"], j!({ "1": 1000, "7": 7005, "14": 14015 }));
    assert_eq!(all["choices"], j!({}));
}

#[test]
fn missing_or_changed_data_is_an_error() {
    let s = setup("missing");
    s.league.login(5);
    for bad in [j!({}), j!({ "data": {} }), j!({ "data": { "skins": { "x": 1 } } }), j!({ "data": { "skins": { "1": "a" } } })] {
        s.league.set(SAVED, bad);
        assert_eq!(s.call("load", j!(null)), Err("League didn't say which skins it has saved".into()));
    }
    s.league.login(5);
    s.league.set("/lol-champions/v1/inventories/5/champions", j!([]));
    assert!(s.call("load", j!(null)).unwrap_err().contains("hasn't loaded"));
}

#[test]
fn remembers_choices_for_each_account() {
    let s = setup("choices");
    s.league.login(5);
    assert!(s.choose(5, 7, Some(7005)).is_err());
    s.call("load", j!(null)).unwrap();
    assert_eq!(s.choose(5, 7, Some(7000)), Ok(j!({ "7": 7000 })));
    assert_eq!(s.choose(5, 14, Some(14015)), Ok(j!({ "7": 7000, "14": 14015 })));
    for (champion, skin) in [(7, 7006), (14, 14016), (7, 14014), (99, 99000)] {
        assert!(s.choose(5, champion, Some(skin)).is_err(), "{skin}");
    }
    assert_eq!(s.choose(5, 7, None), Ok(j!({ "14": 14015 })));

    s.league.login(6);
    assert_eq!(s.call("load", j!(null)).unwrap()["choices"], j!({}));
    // A page that still shows the other account.
    assert!(s.choose(5, 7, Some(7005)).is_err());
    s.league.login(5);
    assert_eq!(s.call("load", j!(null)).unwrap()["choices"], j!({ "14": 14015 }));
}

#[test]
fn pictures_come_only_from_leagues_assets() {
    let s = setup("pictures");
    for bad in ["", "/lol-summoner/v1/current-summoner", "/lol-game-data/assets/../x.png", "/lol-game-data/assets/a.png?x=1", "https://example.com/a.png"] {
        assert_eq!(s.call("picture", j!(bad)), Err("That isn't one of League's pictures".into()), "{bad}");
    }
    assert!(s.call("picture", j!("/lol-game-data/assets/none.jpg")).is_err());
    s.league.set("/lol-game-data/assets/a.jpg", j!("not a picture"));
    assert!(s.call("picture", j!("/lol-game-data/assets/a.jpg")).is_err());
}
