use pugplay::db::Db;
use pugplay::matcher::{find, Proc};
use pugplay::model::{Detect, Game};
use pugplay::scan;
use pugplay::tracker::{Event, Snapshot, Tracker, IDLE_LIMIT};
use std::fs;
use std::path::PathBuf;

struct Tmp(PathBuf);
impl Tmp {
    fn new(n: &str) -> Self {
        let p = std::env::temp_dir().join(format!("pugplay-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn put(&self, f: &str, t: &str) {
        let p = self.0.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(g: &[Game]) -> Vec<&str> {
    g.iter().map(|g| g.name.as_str()).collect()
}

#[test]
fn steam_reads_games_and_old_playtime() {
    let t = Tmp::new("steam");
    t.put("steamapps/libraryfolders.vdf", r#""libraryfolders" { "0" { "path" "/nowhere" } }"#);
    t.put("steamapps/appmanifest_570.acf", "\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"name\"\t\t\"Dota \\\"2\\\"\"\n\t\"installdir\"\t\t\"dota 2 beta\"\n}");
    t.put("steamapps/appmanifest_228980.acf", r#""AppState" { "appid" "228980" "name" "Redist" "installdir" "x" }"#);
    t.put("steamapps/appmanifest_1.acf", r#""AppState" { "appid" "1"#); // half-written file
    t.put("userdata/5/config/localconfig.vdf", r#""UserLocalConfigStore" { "Software" { "valve" { "Steam" { "Apps" { "570" { "Playtime" "125" "LastPlayed" "1700000000" } } } } } }"#);
    let g = scan::steam(&t.0);
    assert_eq!(names(&g), ["Dota \"2\""]);
    assert_eq!((g[0].prior_minutes, g[0].store_last_played), (125, 1_700_000_000));
    assert_eq!(g[0].launch.as_deref(), Some("steam://rungameid/570"));
}

#[test]
fn epic_skips_dlc_and_engines() {
    let t = Tmp::new("epic");
    let m = |app: &str, main: &str, cat: &str| {
        format!(r#"{{"AppName":"{app}","DisplayName":"{app}","InstallLocation":"C:\\G\\{app}","MainGameAppName":"{main}","AppCategories":["{cat}"],"CatalogNamespace":"n","CatalogItemId":"i"}}"#)
    };
    t.put("a.item", &m("Game", "Game", "games"));
    t.put("b.item", &m("Dlc", "Game", "games"));
    t.put("c.item", &m("UE", "UE", "engines"));
    t.put("d.item", "{broken");
    let g = scan::epic(&t.0);
    assert_eq!(names(&g), ["Game"]);
    assert!(g[0].launch.as_ref().unwrap().contains("apps/n%3Ai%3AGame?"));
}

#[test]
fn riot_and_minecraft() {
    let t = Tmp::new("riot");
    t.put("Riot Games/RiotClientInstalls.json", r#"{"rc_default":"C:/Riot/RiotClientServices.exe"}"#);
    let installed = |id: &str, dir: &str| {
        let full = t.0.join(dir).to_string_lossy().replace('\\', "/");
        t.put(&format!("Riot Games/Metadata/{id}/{id}.product_settings.yaml"), &format!("product_install_full_path: \"{full}\"\nproduct_install_root: \"D:/Riot Games\"\n"));
    };
    for (id, dir) in [("valorant.live", "V/live"), ("teamfighttactics.live", "TFT/Live"), ("teamfighttactics.pbe", "TFT/PBE")] {
        installed(id, dir);
        fs::create_dir_all(t.0.join(dir)).unwrap();
    }
    installed("league_of_legends.pbe", "gone"); // uninstalled, settings left behind
    t.put("Riot Games/Metadata/Riot Client./x.yaml", "");
    let g = scan::riot(&t.0);
    assert_eq!(names(&g), ["Teamfight Tactics", "Teamfight Tactics (PBE)", "VALORANT"]);
    assert_eq!(g[2].launch_args, "--launch-product=valorant --launch-patchline=live");

    t.put("ModrinthApp/profiles/Fabric 1.21/options.txt", "");
    t.put("curseforge/minecraft/Instances/atm/minecraftinstance.json", r#"{"name":"All the Mods"}"#);
    assert_eq!(names(&scan::modrinth(&t.0)), ["Minecraft: Fabric 1.21"]);
    assert_eq!(names(&scan::curseforge(&t.0, &t.0)), ["Minecraft: All the Mods"]);
}

#[test]
fn modrinth_uses_the_names_shown_in_the_app() {
    let t = Tmp::new("modrinth");
    for d in ["Old name", "Shaders", "Shaders (1)", "Unlisted"] {
        t.put(&format!("custom/profiles/{d}/options.txt"), "");
    }
    t.put("ModrinthApp/x", "");
    let c = rusqlite::Connection::open(t.0.join("ModrinthApp/app.db")).unwrap();
    c.execute_batch(
        "CREATE TABLE settings(custom_dir TEXT); CREATE TABLE instances(path TEXT, name TEXT);
         INSERT INTO instances VALUES('Old name','New name'),('Shaders','Shaders'),('Shaders (1)','Shaders');",
    ).unwrap();
    c.execute("INSERT INTO settings VALUES(?1)", [t.0.join("custom").to_string_lossy()]).unwrap();
    drop(c);
    assert_eq!(
        names(&scan::modrinth(&t.0)),
        ["Minecraft: New name", "Minecraft: Shaders", "Minecraft: Shaders (1)", "Minecraft: Unlisted"]
    );
}

fn p(name: &str, path: Option<&str>, cmd: Option<&str>) -> Proc {
    Proc { pid: 1, name: name.into(), path: path.map(Into::into), cmdline: cmd.map(Into::into) }
}

#[test]
fn matching() {
    let f = |k: &str, d: &str| Game::new("S", k, k, Detect::Folder(d.into()));
    let mut games = vec![
        f("Portal", "C:/Games/Portal"),
        f("Portal 2", "C:\\Games\\Portal 2"),
        Game::new("S", "Pack", "Pack", Detect::JavaInstance("C:\\MC\\Pack".into())),
        Game::new("S", "Pack 2", "Pack 2", Detect::JavaInstance("C:\\MC\\Pack 2".into())),
        scan::other_minecraft(),
        scan::hoyo_game("hk4e_global", "C:\\Genshin", None),
    ];
    let hit = |g: &[Game], x: Proc| find(&x, g).map(|g| g.name.clone());
    assert_eq!(hit(&games, p("a.exe", Some(r"c:\games\portal 2\bin\a.exe"), None)).as_deref(), Some("Portal 2"));
    assert_eq!(hit(&games, p("a.exe", Some(r"C:\Games\Portal\a.exe"), None)).as_deref(), Some("Portal"));
    assert_eq!(hit(&games, p("UnityCrashHandler64.exe", Some(r"C:\Games\Portal\UnityCrashHandler64.exe"), None)), None);
    // HoYoPlay sitting in a game's folder isn't the game; tModLoader runs as dotnet.exe.
    assert_eq!(hit(&games, p("HYP.exe", Some(r"C:\Games\Portal\HYP.exe"), None)), None);
    assert_eq!(hit(&games, p("dotnet.exe", Some(r"C:\Games\Portal\dotnet\dotnet.exe"), None)).as_deref(), Some("Portal"));
    let j = |c| p("javaw.exe", Some(r"C:\java\javaw.exe"), Some(c));
    assert_eq!(hit(&games, j(r#"javaw --gameDir "C:\MC\Pack 2" --x"#)).as_deref(), Some("Pack 2"));
    assert_eq!(hit(&games, j(r"javaw --gameDir C:\MC\Pack --x")).as_deref(), Some("Pack"));
    assert_eq!(hit(&games, j(r"javaw --gameDir C:\Other --x")).as_deref(), Some("Minecraft (other)"));
    assert_eq!(hit(&games, j(r"javaw -jar ide.jar")), None);
    // Path hidden by anti-cheat: fall back to the known program name.
    assert_eq!(hit(&games, p("GenshinImpact.exe", None, None)).as_deref(), Some("Genshin Impact"));
    // The same game in two launchers is kept once.
    games.push(f("Copy", "c:\\games\\portal\\"));
    assert_eq!(scan::dedupe(games).len(), 6);
}

/// Runs the tracker every 5 seconds; `idle` and `front` describe each moment.
fn sim(tr: &mut Tracker, from: i64, to: i64, run: bool, front: bool, idle: impl Fn(i64) -> i64) -> Vec<Event> {
    (from..=to).step_by(5).flat_map(|now| {
        tr.tick(&Snapshot {
            now,
            running: run.then(|| "g".to_string()).into_iter().collect(),
            foreground: (run && front).then(|| "g".into()),
            idle_secs: idle(now),
        })
    }).collect()
}
fn sums(ev: &[Event]) -> (i64, i64) {
    ev.iter().fold((0, 0), |(o, a), e| match e {
        Event::Progress { open, active, .. } => (o + open, a + active),
        _ => (o, a),
    })
}
fn ends(ev: &[Event]) -> usize {
    ev.iter().filter(|e| matches!(e, Event::End { .. })).count()
}

#[test]
fn normal_play_counts_fully() {
    let mut t = Tracker::default();
    let mut ev = sim(&mut t, 0, 3600, true, true, |_| 0);
    ev.extend(sim(&mut t, 3605, 3700, false, false, |_| 0));
    assert_eq!(sums(&ev), (3600, 3600));
    assert_eq!(ends(&ev), 1);
}

#[test]
fn walking_away_is_not_played_but_cutscenes_are() {
    let mut t = Tracker::default();
    // Play 10 min, leave for 3 h, play 10 min.
    let ev = sim(&mut t, 0, 12000, true, true, |n| if (600..11400).contains(&n) { n - 600 } else { 0 });
    let (open, active) = sums(&ev);
    assert_eq!(open, 12000);
    assert!((1195..=1215).contains(&active), "{active}");
    // A 9 minute cutscene stays in.
    let mut t = Tracker::default();
    let ev = sim(&mut t, 0, 1800, true, true, |n| if (600..1140).contains(&n) { n - 600 } else { 0 });
    assert_eq!(sums(&ev).1, 1800);
    assert!(IDLE_LIMIT > 540);
}

#[test]
fn background_sleep_and_restart() {
    let mut t = Tracker::default();
    assert_eq!(sums(&sim(&mut t, 0, 600, true, false, |_| 0)), (600, 0)); // alt-tabbed
    let ev = sim(&mut t, 30000, 30600, true, true, |_| 0); // PC slept in between
    assert_eq!(sums(&ev), (600, 600));
    assert_eq!(ends(&ev), 1);
    let ev = sim(&mut t, 30605, 30640, false, false, |_| 0); // game restarts itself
    assert_eq!(ends(&ev), 0);
    assert_eq!(ends(&sim(&mut t, 30645, 30700, true, true, |_| 0)), 0);
}

#[test]
fn lingering_apps_only_count_in_use() {
    let mut t = Tracker::default();
    t.set_foreground_only(["g".to_string()].into());
    assert!(sim(&mut t, 0, 600, true, false, |_| 0).is_empty());
    let mut ev = sim(&mut t, 605, 1205, true, true, |_| 0);
    ev.extend(sim(&mut t, 1210, 9000, true, false, |_| 0));
    assert_eq!(sums(&ev), (600, 600));
    assert_eq!(ends(&ev), 1);
    // Left on screen: the idle stretch must not be added when the session ends.
    let mut t = Tracker::default();
    t.set_foreground_only(["g".to_string()].into());
    let ev = sim(&mut t, 0, 5000, true, true, |n| (n - 600).max(0));
    assert_eq!(ends(&ev), 1);
    assert!(sums(&ev).1 <= 610, "{:?}", sums(&ev));
}

#[test]
fn library_entries_and_old_databases() {
    let t = Tmp::new("db");
    let file = t.0.join("a.db");
    // A database from the first version, with playtime in it.
    let c = rusqlite::Connection::open(&file).unwrap();
    c.execute_batch(
        "CREATE TABLE games(id TEXT PRIMARY KEY, name TEXT NOT NULL, store TEXT NOT NULL, detect_kind TEXT NOT NULL,
           detect_path TEXT NOT NULL, launch TEXT, launch_args TEXT NOT NULL DEFAULT '', exe_names TEXT NOT NULL DEFAULT '',
           foreground_only INTEGER NOT NULL DEFAULT 0, prior_minutes INTEGER NOT NULL DEFAULT 0,
           installed INTEGER NOT NULL DEFAULT 1, ignored INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE sessions(id INTEGER PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id),
           started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL);
         CREATE TABLE session_days(session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           day TEXT NOT NULL, open_secs INTEGER NOT NULL, active_secs INTEGER NOT NULL, PRIMARY KEY(session_id, day));
         INSERT INTO games(id,name,store,detect_kind,detect_path) VALUES('steam:1','One','Steam','folder','C:\\One');
         INSERT INTO sessions VALUES(1,'steam:1',1800000000,1800000900);
         INSERT INTO session_days VALUES(1,'2027-01-15',900,600);",
    ).unwrap();
    drop(c);
    Db::backup(&file, &t.0.join("b.db")).unwrap();
    for f in ["a.db", "b.db"] {
        let db = Db::open(&t.0.join(f)).unwrap();
        let e = &db.library().unwrap()[0];
        assert_eq!((e.active, e.last_played, e.cover.is_none()), (600, 1_800_000_900, true));
    }
    let mut db = Db::open(&file).unwrap();
    let mut g = db.games().unwrap().remove(0);
    g.store_last_played = 1_900_000_000; // played on another PC
    db.save_scan(&[g]).unwrap();
    assert_eq!(db.set_cover("steam:1", Some("x.png"), true).unwrap(), None);
    let e = &db.library().unwrap()[0];
    assert_eq!((e.last_played, e.cover.clone()), (1_900_000_000, Some(("x.png".into(), true))));
    assert_eq!(db.set_cover("steam:1", None, true).unwrap().as_deref(), Some("x.png"));
    db.set_ignored("steam:1", true).unwrap();
    assert!(db.library().unwrap().is_empty());
    assert_eq!(db.ignored().unwrap()[0].1, "One");
}

#[test]
fn database_rules() {
    let mut db = Db::memory().unwrap();
    let mut g = Game::new("Steam", "1", "One", Detect::Folder("C:\\One".into()));
    g.prior_minutes = 50;
    db.save_scan(&[g.clone()]).unwrap();
    let id = g.id.clone();
    let play = |a: i64, b: i64| vec![
        Event::Start { game: id.clone(), at: a },
        Event::Progress { game: id.clone(), at: b, open: b - a, active: b - a },
        Event::End { game: id.clone(), at: b },
    ];
    let t0 = 1_800_000_000;
    db.apply(&play(t0, t0 + 1000)).unwrap();
    db.apply(&play(t0 + 1060, t0 + 2000)).unwrap(); // back within 2 min: same session
    db.apply(&play(t0 + 9000, t0 + 9020)).unwrap(); // 20 s: dropped
    let s = &db.stats("").unwrap()[0];
    assert_eq!((s.sessions, s.active, s.prior_minutes), (1, 1940, 50));
    // Later Steam totals would double-count, so the first is kept.
    g.prior_minutes = 90;
    db.save_scan(&[g]).unwrap();
    assert_eq!(db.stats("").unwrap()[0].prior_minutes, 50);
    // Uninstalling keeps history; ignoring hides it.
    db.save_scan(&[]).unwrap();
    assert!(db.games().unwrap().is_empty());
    assert_eq!(db.stats("").unwrap().len(), 1);
    assert_eq!(db.set_ignored("one", true).unwrap(), 1);
    assert!(db.stats("").unwrap().is_empty());
}
