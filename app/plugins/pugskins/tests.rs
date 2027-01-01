//! Against a League that only exists here.

use super::league::Answer;
use super::*;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Default)]
struct Fake {
    /// Nothing for a path means League answers 404.
    pages: HashMap<String, Value>,
    closed: bool,
    saving: Saving,
    /// What was sent to be saved.
    sent: Vec<Value>,
    /// Done just before the given number of reads of the phase from now.
    later: Option<(usize, fn(&mut Fake))>,
    /// How often League was opened.
    opened: u32,
    /// Everything that was asked.
    asked: Vec<String>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Saving {
    #[default]
    Works,
    /// Says it worked, but it didn't.
    Forgets,
    Refuses,
    /// Changes something else as well.
    Garbles,
    /// Saves it, and closes before anyone can look.
    Closes,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Fake>>);

impl Client for Shared {
    fn get(&self, path: &str) -> Result<Answer, Problem> {
        let mut f = self.0.lock().unwrap();
        f.asked.push(path.into());
        if path == PHASE {
            if let Some((n, act)) = f.later.take() {
                if n == 0 { act(&mut f) } else { f.later = Some((n - 1, act)) }
            }
        }
        if f.closed {
            return Err(Problem::Closed);
        }
        Ok(match f.pages.get(path) {
            Some(v) if v == "jpg" => Answer { status: 200, body: vec![0xFF, 0xD8, 0xFF, 0xE0] },
            Some(v) => Answer { status: 200, body: serde_json::to_vec(v).unwrap() },
            None => Answer { status: 404, body: br#"{"errorCode":"RESOURCE_NOT_FOUND"}"#.to_vec() },
        })
    }

    fn running(&self) -> Option<String> {
        let f = self.0.lock().unwrap();
        (!f.closed).then(|| f.opened.to_string())
    }

    fn save(&self, settings: &Value) -> Result<u16, Problem> {
        let mut f = self.0.lock().unwrap();
        f.sent.push(settings.clone());
        let mut new = settings.clone();
        match f.saving {
            Saving::Forgets => return Ok(204),
            Saving::Refuses => return Ok(500),
            Saving::Garbles => new["data"]["skins"]["1"] = j!(1001),
            Saving::Closes => f.closed = true,
            Saving::Works => {}
        }
        f.pages.insert(SETTINGS.into(), new);
        Ok(204)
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
        self.set(SETTINGS, j!({ "data": { "skins": { "1": 1000, "7": 7005, "14": 14015 }, "spells": {} }, "schemaVersion": 3 }));
        let skin = |id: i64, owned: bool, chromas: Value| {
            j!({ "id": id, "name": format!("Skin {id}"), "tilePath": format!("/lol-game-data/assets/{id}.jpg"),
                 "ownership": { "owned": owned, "rental": { "rented": !owned } }, "chromas": chromas })
        };
        let chroma = |id: i64, owned: bool| j!({ "id": id, "name": "Ruby", "colors": ["#D33528", "#D33528"], "ownership": { "owned": owned } });
        let champion = |id: i64, name: &str, skins: Value| j!({ "id": id, "name": name, "skins": skins, "ownership": { "owned": true } });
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
        self.plugin.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn setup(name: &str) -> Setup {
    watching(name, LOOK)
}

/// Looks for League this often. The normal time is longer than any test.
fn watching(name: &str, look: Duration) -> Setup {
    let dir = std::env::temp_dir().join(format!("pugskins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let league = Shared::default();
    league.0.lock().unwrap().closed = look != LOOK;
    let mut plugin = PugSkins::with(Box::new(league.clone()));
    plugin.look = look;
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
        s.league.set(SETTINGS, bad);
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

impl Setup {
    /// Logged in and loaded, with Sion and LeBlanc chosen anew.
    fn ready(name: &str) -> Setup {
        let s = setup(name);
        s.league.login(5);
        s.call("load", j!(null)).unwrap();
        s.choose(5, 7, Some(7000)).unwrap();
        s.choose(5, 14, Some(14014)).unwrap();
        s
    }
    fn save(&self) -> Result<Value, String> {
        self.call("save", j!({ "account": 5, "choices": { "7": 7000, "14": 14014 } }))
    }
    fn settings(&self) -> Value {
        self.league.0.lock().unwrap().pages[SETTINGS].clone()
    }
    fn sent(&self) -> usize {
        self.league.0.lock().unwrap().sent.len()
    }
    fn fake(&self, f: impl FnOnce(&mut Fake)) {
        f(&mut self.league.0.lock().unwrap())
    }
    fn backups(&self) -> Vec<Value> {
        self.call("backups", j!(5)).unwrap().as_array().unwrap().clone()
    }
    fn restore(&self, id: &Value) -> Result<Value, String> {
        self.call("restore", j!({ "account": 5, "backup": id }))
    }
}

#[test]
fn saves_only_what_was_chosen_and_backs_up_first() {
    let s = Setup::ready("save");
    let before = s.settings();
    assert_eq!(s.save(), Ok(j!(2)));
    let mut wanted = before.clone();
    wanted["data"]["skins"]["7"] = j!(7000);
    wanted["data"]["skins"]["14"] = j!(14014);
    assert_eq!(s.settings(), wanted);
    let b = s.backups();
    assert_eq!((b.len(), &b[0]["count"], &b[0]["restore"]), (1, &j!(2), &j!(false)));
    let kept: Backup = s.plugin.core.data().unwrap().load(b[0]["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(kept.settings, before);
    // All there now, so there is nothing more to save.
    assert_eq!(s.call("save", j!({ "account": 5, "choices": {} })), Err("There is nothing to save".into()));
    assert_eq!(s.sent(), 1);
}

#[test]
fn tells_what_was_saved_so_changes_by_league_can_be_seen() {
    let s = Setup::ready("sent");
    assert_eq!(s.call("load", j!(null)).unwrap()["sent"], j!({}));
    s.save().unwrap();
    s.fake(|f| f.pages.get_mut(SETTINGS).unwrap()["data"]["skins"]["7"] = j!(7005));
    let l = s.call("load", j!(null)).unwrap();
    assert_eq!((&l["sent"]["7"], &l["choices"]["7"], &l["saved"]["7"]), (&j!(7000), &j!(7000), &j!(7005)));
}

#[test]
fn never_saves_at_a_bad_moment() {
    let s = Setup::ready("moment");
    for (phase, why) in [("ChampSelect", "champion select"), ("InProgress", "game"), ("Matchmaking", "busy")] {
        s.league.set(PHASE, j!(phase));
        assert!(s.save().unwrap_err().contains(why), "{phase}");
    }
    s.league.set(PHASE, j!("Lobby"));
    // Champion select, another account or other settings while the backup is made.
    s.fake(|f| f.later = Some((1, |f| drop(f.pages.insert(PHASE.into(), j!("ChampSelect"))))));
    assert!(s.save().unwrap_err().contains("champion select"));
    s.league.set(PHASE, j!("None"));
    s.fake(|f| f.later = Some((1, |f| f.pages.get_mut(SETTINGS).unwrap()["data"]["spells"] = j!({ "1": [4, 7] }))));
    assert!(s.save().unwrap_err().contains("changed in the meantime"));
    s.league.set(SUMMONER, j!({ "summonerId": 6 }));
    assert!(s.save().unwrap_err().contains("account changed"));
    s.fake(|f| drop(f.pages.remove(SUMMONER)));
    assert!(s.save().unwrap_err().contains("logged in"));
    s.fake(|f| f.closed = true);
    assert!(s.save().unwrap_err().contains("closed"));
    assert_eq!(s.sent(), 0);
}

#[test]
fn never_saves_what_the_page_did_not_show_or_what_is_not_owned() {
    let s = Setup::ready("shown");
    let save = |c: Value| s.call("save", j!({ "account": 5, "choices": c }));
    assert!(save(j!({ "7": 7000 })).unwrap_err().contains("Something changed"));
    assert!(save(j!({ "7": 7000, "14": 14016 })).unwrap_err().contains("Something changed"));
    // Refunded since it was chosen.
    s.league.set("/lol-champions/v1/inventories/5/champions", j!([{ "id": 7, "name": "LeBlanc", "skins": [{ "id": 7000 }], "ownership": { "owned": true } }]));
    assert!(s.save().unwrap_err().contains("don't own"));
    s.league.login(5);
    s.league.set(SETTINGS, j!({ "data": {} }));
    assert!(s.save().is_err());
    s.league.set(SETTINGS, j!({ "data": { "skins": {} } }));
    assert!(s.save().is_err());
    assert_eq!(s.sent(), 0);
}

#[test]
fn a_failed_save_says_so() {
    let s = Setup::ready("failed");
    let before = s.settings();
    for (how, why) in [(Saving::Forgets, "didn't keep"), (Saving::Refuses, "error 500")] {
        s.fake(|f| f.saving = how);
        let e = s.save().unwrap_err();
        assert!(e.contains(why) && e.contains("as they were"), "{e}");
        assert_eq!(s.settings(), before);
    }
    s.fake(|f| f.saving = Saving::Garbles);
    assert!(s.save().unwrap_err().contains("Use Restore"));
    s.fake(|f| f.saving = Saving::Works);
    let first = s.backups().pop().unwrap();
    s.restore(&first["id"]).unwrap();
    assert_eq!(s.settings(), before);

    let s = Setup::ready("closes");
    s.fake(|f| f.saving = Saving::Closes);
    assert!(s.save().unwrap_err().contains("isn't known"));
    assert_eq!(s.call("load", j!(null)), Err("League is closed".into()));
}

#[test]
fn restore_puts_back_skins_and_leaves_the_rest() {
    let s = Setup::ready("restore");
    s.save().unwrap();
    // Since then: other spells, a skin for a champion that had none, and a choice.
    s.fake(|f| {
        let all = f.pages.get_mut(SETTINGS).unwrap();
        all["data"]["spells"] = j!({ "1": [4, 7] });
        all["data"]["skins"]["22"] = j!(22005);
    });
    s.choose(5, 1, Some(1000)).unwrap();
    let id = s.backups()[0]["id"].clone();
    s.fake(|f| drop(f.pages.insert(PHASE.into(), j!("ChampSelect"))));
    assert!(s.restore(&id).is_err());
    s.fake(|f| drop(f.pages.insert(PHASE.into(), j!("None"))));
    assert_eq!(s.restore(&id), Ok(j!(3)));
    assert_eq!(s.settings()["data"], j!({ "skins": { "1": 1000, "7": 7005, "14": 14015, "22": 22000 }, "spells": { "1": [4, 7] } }));
    // Nothing waits to undo it, and it can be undone itself.
    let l = s.call("load", j!(null)).unwrap();
    assert_eq!((&l["choices"], &l["sent"]), (&j!({ "1": 1000 }), &j!({})));
    let b = s.backups();
    assert_eq!((b.len(), &b[0]["restore"]), (2, &j!(true)));
    s.restore(&b[0]["id"]).unwrap();
    assert_eq!(s.settings()["data"]["skins"]["7"], j!(7000));
    assert!(s.restore(&j!("choices-5")).is_err() && s.restore(&j!("../x")).is_err());
    assert!(s.call("restore", j!({ "account": 6, "backup": id })).is_err());
}

#[test]
fn all_choices_can_be_replaced_at_once() {
    let s = Setup::ready("all");
    let all = |c: Value| s.call("chooseAll", j!({ "account": 5, "choices": c }));
    assert_eq!(all(j!({ "14": 14015 })), Ok(j!({ "14": 14015 })));
    assert!(all(j!({ "14": 14016 })).is_err() && all(j!({ "99": 99000 })).is_err());
    assert_eq!(s.call("load", j!(null)).unwrap()["choices"], j!({ "14": 14015 }));
}

#[test]
fn keeps_the_first_backup_and_the_newest() {
    let s = Setup::ready("tidy");
    let data = s.plugin.core.data().unwrap();
    for n in 0..40 {
        data.save(&format!("backup-5-{}", 1_000_000_000_000i64 + n), &Backup { at: n, changes: Choices::new(), restore: false, settings: j!(null) }).unwrap();
    }
    s.save().unwrap();
    let b = s.backups();
    assert_eq!(b.len(), BACKUPS);
    assert_eq!((&b[0]["count"], &b[BACKUPS - 1]["at"], &b[BACKUPS - 2]["at"]), (&j!(2), &j!(0), &j!(12)));
}

fn until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn each_time_league_opens_only_what_is_new_is_added() {
    let s = watching("library", Duration::from_millis(10));
    let picture = |id: i64| s.dir.join("pictures").join(format!("{id}.jpg"));
    let asked = |path: &str| s.league.0.lock().unwrap().asked.iter().filter(|a| a.as_str() == path).count();
    let tiles = [1000, 7000, 7005, 14000, 14014];
    // Nothing is asked while League is closed, and nothing is made up.
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(s.league.0.lock().unwrap().asked.len(), 0);
    assert_eq!(s.call("stored", j!(null)), Ok(j!(null)));

    // Open, but the login takes a while, and then a game runs.
    s.fake(|f| f.closed = false);
    until("asks who is logged in", || asked(SUMMONER) > 1);
    for id in tiles.iter().chain(&[7006]) {
        s.league.set(&format!("/lol-game-data/assets/{id}.jpg"), j!("jpg"));
    }
    s.league.login(5);
    s.league.set(PHASE, j!("InProgress"));
    until("sees the game", || asked(PHASE) > 2);
    assert!(!s.dir.join("skins-5.json").exists());
    s.league.set(PHASE, j!("None"));
    until("has all pictures", || tiles.iter().all(|id| picture(*id).is_file()));
    assert!(!picture(7006).exists());
    until("is done", || {
        let n = s.league.0.lock().unwrap().asked.len();
        std::thread::sleep(Duration::from_millis(60));
        s.league.0.lock().unwrap().asked.len() == n
    });

    // Closed: all there, and choosing still works.
    s.fake(|f| f.closed = true);
    let all = s.call("stored", j!(null)).unwrap();
    assert_eq!((&all["account"], all["champions"].as_array().unwrap().len()), (&j!(5), 3));
    assert!(s.call("picture", j!("/lol-game-data/assets/7005.jpg")).unwrap().as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    assert_eq!(s.choose(5, 7, Some(7000)), Ok(j!({ "7": 7000 })));
    assert!(s.choose(5, 7, Some(7006)).is_err() && s.choose(6, 7, Some(7000)).is_err());
    std::thread::sleep(Duration::from_millis(50));

    // Opened again with one more skin: only its picture is fetched.
    let path = "/lol-champions/v1/inventories/5/champions";
    s.fake(|f| {
        f.pages.get_mut(path).unwrap()[2]["skins"][2]["ownership"]["owned"] = j!(true);
        f.asked.clear();
        (f.closed, f.opened) = (false, 1);
    });
    until("has the new picture", || picture(7006).is_file());
    assert_eq!(tiles.iter().map(|id| asked(&format!("/lol-game-data/assets/{id}.jpg"))).sum::<usize>(), 0);
    assert_eq!(s.call("stored", j!(5)).unwrap()["champions"][1]["skins"].as_array().unwrap().len(), 3);
    assert_eq!(s.call("stored", j!(5)).unwrap()["choices"], j!({ "7": 7000 }));
}

#[test]
fn what_is_kept_is_not_lost_to_a_half_loaded_league_or_damage() {
    let s = setup("kept");
    s.league.login(5);
    s.call("load", j!(null)).unwrap();
    let file = s.dir.join("skins-5.json");
    let before = (std::fs::read(&file).unwrap(), std::fs::metadata(&file).unwrap().modified().unwrap());
    // Nothing new, so nothing is written.
    std::thread::sleep(Duration::from_millis(20));
    s.call("load", j!(null)).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before.1);
    // League lists everything as not owned for a moment.
    let path = "/lol-champions/v1/inventories/5/champions";
    s.fake(|f| f.pages.get_mut(path).unwrap().as_array_mut().unwrap().iter_mut().for_each(|c| c["ownership"]["owned"] = j!(false)));
    assert!(s.call("load", j!(null)).unwrap_err().contains("hasn't loaded"));
    assert_eq!(std::fs::read(&file).unwrap(), before.0);
    std::fs::write(&file, "{").unwrap();
    assert_eq!(s.call("stored", j!(5)), Ok(j!(null)));
    s.league.login(5);
    s.call("load", j!(null)).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), before.0);
}

#[test]
fn stops_at_once() {
    let s = watching("stops", Duration::from_secs(600));
    let from = Instant::now();
    s.plugin.stop();
    assert!(from.elapsed() < Duration::from_secs(2));
}
