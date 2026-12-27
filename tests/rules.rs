use pugplay::db::Db;
use pugplay::matcher::{find, league_open, Proc, LEAGUE};
use pugplay::minecraft::{self, Launcher};
use pugplay::model::{Detect, Game};
use pugplay::runner::arrange;
use pugplay::scan;
use pugplay::tracker::{Event, Snapshot, Tracker, IDLE_LIMIT};
use std::fs;
use std::path::{Path, PathBuf};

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
fn riot_skips_uninstalled() {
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
}

fn p(name: &str, path: Option<&str>, cmd: Option<&str>) -> Proc {
    Proc { pid: 1, name: name.into(), path: path.map(Into::into), minecraft: cmd.is_some_and(minecraft::is_game) }
}

#[test]
fn matching() {
    let f = |k: &str, d: &str| Game::new("S", k, k, Detect::Folder(d.into()));
    let mut games = vec![
        f("Portal", "C:/Games/Portal"),
        f("Portal 2", "C:\\Games\\Portal 2"),
        scan::minecraft(Path::new("C:\\Data")),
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
    // Every launcher's way of starting the game, wherever its Java lives.
    for cmd in [
        r#"javaw -cp x net.minecraft.client.main.Main --gameDir "C:\MC\Pack 2" --accessToken abc"#,
        r"javaw -cp x cpw.mods.bootstraplauncher.BootstrapLauncher --gameDir C:\curseforge\Instances\a",
        r"javaw -cp C:\M\theseus.jar com.modrinth.theseus.MinecraftLaunch net.minecraft.client.main.Main",
        r"javaw -Djava.library.path=natives -cp C:/P/NewLaunch.jar org.prismlauncher.EntryPoint",
    ] {
        assert_eq!(hit(&games, j(cmd)).as_deref(), Some("Minecraft"), "{cmd}");
    }
    // Servers, installers and Java checks aren't the game.
    for cmd in ["javaw -jar ide.jar", "java -jar server.jar nogui", "java -cp x net.minecraft.server.Main",
        "java -cp theseus.jar com.modrinth.theseus.JavaInfo", "java -jar forge-1.20.1-installer.jar"] {
        assert_eq!(hit(&games, j(cmd)), None, "{cmd}");
    }
    assert_eq!(hit(&games, p("Minecraft.Windows.exe", Some(r"C:\XboxGames\Minecraft for Windows\Content\Minecraft.Windows.exe"), None)).as_deref(), Some("Minecraft"));
    // Launchers on their own don't count.
    for exe in ["Modrinth App.exe", "CurseForge.exe", "MinecraftLauncher.exe", "Minecraft.exe", "prismlauncher.exe"] {
        assert_eq!(hit(&games, p(exe, Some(&format!(r"C:\L\{exe}")), None)), None, "{exe}");
    }
    // Path hidden by anti-cheat: fall back to the known program name.
    assert_eq!(hit(&games, p("GenshinImpact.exe", None, None)).as_deref(), Some("Genshin Impact"));
    // The same game in two launchers is kept once.
    games.push(f("Copy", "c:\\games\\portal\\"));
    assert_eq!(scan::dedupe(games).len(), 4);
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

#[test]
fn choosing_a_minecraft_launcher() {
    let l = |k: &str| Launcher { key: k.into(), name: k.into(), target: k.into(), args: String::new() };
    let key = |saved, all: &[Launcher]| minecraft::choose(saved, all).map(|l| l.key);
    let two = [l("official"), l("modrinth")];
    assert_eq!(key(None, &two), None); // has to ask
    assert_eq!(key(Some("modrinth"), &two).as_deref(), Some("modrinth"));
    assert_eq!(key(Some("prism"), &two), None); // uninstalled: ask again
    assert_eq!(key(None, &two[..1]).as_deref(), Some("official")); // only one: no need to ask
    assert_eq!(key(None, &[]), None);
    let t = Tmp::new("launcher");
    t.put("My Launcher.exe", "");
    let exe = format!("exe:{}", t.0.join("My Launcher.exe").display());
    assert_eq!(minecraft::choose(Some(&exe), &two).unwrap().name, "My Launcher");
    fs::remove_file(t.0.join("My Launcher.exe")).unwrap();
    assert_eq!(key(Some(&exe), &two), None);
}

#[test]
fn old_minecraft_entries_become_one() {
    let t = Tmp::new("merge");
    let file = t.0.join("pugplay.db");
    drop(Db::open(&file).unwrap());
    let c = rusqlite::Connection::open(&file).unwrap();
    let noon = 1_800_000_000 / 86400 * 86400 + 43200; // same local day for hours around it in most time zones
    let day = pugplay::db::local_day(noon);
    let mut n = 0;
    let mut session = |game: &str, from: i64, to: i64, active: i64| {
        n += 1;
        c.execute("INSERT INTO sessions VALUES(?1, ?2, ?3, ?4)", rusqlite::params![n, game, noon + from, noon + to]).unwrap();
        c.execute("INSERT INTO session_days VALUES(?1, ?2, ?3, ?4)", rusqlite::params![n, day, to - from, active]).unwrap();
    };
    for (id, store) in [("modrinth:A", "Modrinth"), ("curseforge:B", "CurseForge"), ("minecraft:other", "Minecraft"), ("steam:1", "Steam")] {
        c.execute("INSERT INTO games(id,name,store,detect_kind,detect_path) VALUES(?1,?1,?2,'java','x')", [id, store]).unwrap();
    }
    session("modrinth:A", 0, 1000, 800);
    session("curseforge:B", 500, 1500, 900); // overlaps the first by 500 s
    session("minecraft:other", 1500, 1600, 100); // starts just as it ends: separate
    session("modrinth:A", 3000, 3600, 300);
    session("steam:1", 0, 1000, 1000); // another game is left alone
    c.execute("INSERT INTO covers VALUES('curseforge:B', 'custom-b.png', 1)", []).unwrap();
    drop(c);

    let mut db = Db::open(&file).unwrap();
    let stats = db.stats("").unwrap();
    let mc = stats.iter().find(|s| s.name == "Minecraft").unwrap();
    // Union of the overlap is 1500 s open; played is capped to that.
    assert_eq!((mc.sessions, mc.open, mc.active), (3, 1500 + 100 + 600, 1500 + 100 + 300));
    assert_eq!(stats.len(), 2);
    assert_eq!(stats.iter().find(|s| s.name == "steam:1").unwrap().active, 1000);

    // The backup still has everything as it was, and opening again changes nothing.
    let copy = rusqlite::Connection::open(t.0.join("pugplay-before-minecraft-1.db")).unwrap();
    assert_eq!(copy.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get::<_, i64>(0)).unwrap(), 5);
    drop(Db::open(&file).unwrap());
    assert!(!t.0.join("pugplay-before-minecraft-2.db").exists());

    db.save_scan(&[scan::minecraft(&t.0)]).unwrap();
    let lib = db.library().unwrap();
    assert_eq!(lib.len(), 1);
    assert_eq!((lib[0].game.id.as_str(), lib[0].active), (minecraft::ID, 1900));
    assert_eq!(lib[0].cover, Some(("custom-b.png".into(), true)));
    assert_eq!(lib[0].last_played, noon + 3600);

    // Overlap across midnight: neither day may hold more time than passed on it.
    let c = rusqlite::Connection::open(&file).unwrap();
    let start = noon + 86400 * 10;
    let next = pugplay::db::local_day(start + 86400);
    c.execute("INSERT INTO games(id,name,store,detect_kind,detect_path) VALUES('modrinth:A','A','Modrinth','java','x')", []).unwrap();
    for id in [100, 101] {
        c.execute("INSERT INTO sessions VALUES(?1, 'modrinth:A', ?2, ?3)", [id, start, start + 86400]).unwrap();
        for d in [pugplay::db::local_day(start), next.clone()] {
            c.execute("INSERT INTO session_days VALUES(?1, ?2, 86400, 86400)", rusqlite::params![id, d]).unwrap();
        }
    }
    db.merge_minecraft().unwrap();
    let days = db.days(&pugplay::db::local_day(start)).unwrap();
    assert_eq!((days.len(), days.iter().map(|d| d.1).sum::<i64>()), (2, 86400));
}

#[test]
fn only_league_matches_count() {
    let game = |key: &str, dir: &str| Game::new("Riot", key, key, Detect::Folder(dir.into()));
    let mut lol = game("league_of_legends.live", r"C:\Riot Games\League of Legends");
    // Old databases still list the client as a name for the game.
    lol.exe_names = vec!["league of legends.exe".into(), "leagueclientux.exe".into()];
    assert_eq!(lol.id, LEAGUE);
    let games = [lol, game("valorant.live", r"C:\Riot Games\VALORANT\live"), game("other", r"C:\Riot Games\Other")];
    let hit = |name: &str, path: Option<&str>| find(&p(name, path, None), &games).map(|g| g.id.clone());
    // Every program seen running in a real game, with its real path.
    let dir = r"C:\Riot Games\League of Legends";
    assert_eq!(hit("League of Legends.exe", Some(&format!(r"{dir}\Game\League of Legends.exe"))).as_deref(), Some(LEAGUE));
    assert_eq!(hit("League of Legends.exe", None).as_deref(), Some(LEAGUE)); // path hidden
    for exe in ["LeagueClient.exe", "LeagueClientUx.exe", "LeagueClientUxRender.exe", "LeagueCrashHandler64.exe", r"Game\LeagueCrashHandler64.exe"] {
        let name = exe.rsplit('\\').next().unwrap();
        assert_eq!(hit(name, Some(&format!(r"{dir}\{exe}"))), None, "{exe}");
        assert_eq!(hit(name, None), None, "{exe}");
    }
    for exe in ["RiotClientServices.exe", "RiotClientCrashHandler.exe", r"RiotClientElectron\Riot Client.exe"] {
        let name = exe.rsplit('\\').next().unwrap();
        assert_eq!(hit(name, Some(&format!(r"C:\Riot Games\Riot Client\{exe}"))), None, "{exe}");
    }
    // The same name somewhere else isn't the game, and other games still match by folder.
    assert_eq!(hit("League of Legends.exe", Some(r"C:\Other\League of Legends.exe")), None);
    assert_eq!(hit("LeagueClient.exe", Some(r"C:\Riot Games\Other\LeagueClient.exe")).as_deref(), Some("riot:other"));
}

#[test]
fn league_matches_are_sessions() {
    // Runs matches given as (from, to) and returns (sessions, open, active) as saved.
    let play = |matches: &[(i64, i64)]| {
        let t0 = 1_800_000_000;
        let mut db = Db::memory().unwrap();
        db.save_scan(&[Game::new("Riot", "league_of_legends.live", "LoL", Detect::Folder("C:\\LoL".into()))]).unwrap();
        let mut t = Tracker::default();
        t.set_matches([LEAGUE.to_string()].into());
        for now in (0..=matches.last().unwrap().1 + 300).step_by(5) {
            let on = matches.iter().any(|m| (m.0..=m.1).contains(&now));
            let ev = t.tick(&Snapshot {
                now: t0 + now,
                running: on.then(|| LEAGUE.to_string()).into_iter().collect(),
                foreground: on.then(|| LEAGUE.to_string()),
                idle_secs: 0,
            });
            db.apply(&ev).unwrap();
        }
        db.stats("").unwrap().first().map_or((0, 0, 0), |s| (s.sessions, s.open, s.active))
    };
    assert_eq!(play(&[(0, 1800)]), (1, 1800, 1800));
    // Reconnected after 30 s, 90 s and exactly 2 min: one match, without the time away.
    for gap in [30, 90, 120] {
        assert_eq!(play(&[(0, 600), (600 + gap, 1200 + gap)]), (1, 1200, 1200), "{gap}");
    }
    // Longer than that: two matches.
    for gap in [125, 180, 600] {
        assert_eq!(play(&[(0, 600), (600 + gap, 1200 + gap)]), (2, 1200, 1200), "{gap}");
    }
    // A crash in the first minute doesn't lose that time.
    assert_eq!(play(&[(0, 40), (130, 730)]), (1, 640, 640));
    // The logged practice games: 196 s, a reconnect 2 s later, a new game after 24 s.
    let (sessions, open, _) = play(&[(0, 196), (198, 220), (244, 314)]);
    assert_eq!(sessions, 1);
    assert!((275..=290).contains(&open), "{open}");
}

#[test]
fn other_games_keep_their_timing() {
    let mut t = Tracker::default();
    t.set_matches([LEAGUE.to_string()].into());
    let mut ev = sim(&mut t, 0, 600, true, true, |_| 0);
    ev.extend(sim(&mut t, 605, 640, false, false, |_| 0));
    ev.extend(sim(&mut t, 645, 1200, true, true, |_| 0));
    assert_eq!((ends(&ev), sums(&ev).0), (0, 1200)); // a restart still counts as open
    assert_eq!(ends(&sim(&mut t, 1205, 1265, false, false, |_| 0)), 1); // and still ends after a minute
}

#[test]
fn league_client_shows_as_running_but_is_not_played() {
    let dir = r"C:\Riot Games\League of Legends";
    let games = [Game::new("Riot", "league_of_legends.live", "LoL", Detect::Folder(dir.into()))];
    let open = |exe: &str, dir: &str| league_open(&p(exe, Some(&format!(r"{dir}\{exe}")), None), &games);
    for exe in ["LeagueClient.exe", "LeagueClientUx.exe"] {
        assert!(open(exe, dir), "{exe}");
        assert!(find(&p(exe, Some(&format!(r"{dir}\{exe}")), None), &games).is_none(), "{exe}");
    }
    assert!(open("League of Legends.exe", &format!(r"{dir}\Game")));
    assert!(!open("LeagueCrashHandler64.exe", dir)); // may outlive the client
    assert!(!open("RiotClientServices.exe", r"C:\Riot Games\Riot Client"));
    assert!(!open("LeagueClient.exe", r"C:\Other"));
    assert!(!league_open(&p("LeagueClient.exe", None, None), &[])); // ignored or uninstalled
}

#[test]
fn running_games_are_ordered_by_what_is_in_front() {
    let mut order = vec![];
    let mut now = |on: &[&str], front: Option<&str>| {
        arrange(&mut order, &on.iter().map(|s| s.to_string()).collect(), front);
        order.join(" ")
    };
    assert_eq!(now(&["a"], Some("a")), "a");
    assert_eq!(now(&["a", "b"], None), "b a"); // just started
    assert_eq!(now(&["a", "b"], Some("a")), "a b");
    assert_eq!(now(&["a", "b"], None), "a b"); // looking at PugPlay
    assert_eq!(now(&["b"], None), "b");
    assert_eq!(now(&[], None), "");
}

#[test]
fn session_timer_continues_after_a_restart() {
    let mut db = Db::memory().unwrap();
    let g = Game::new("Steam", "1", "One", Detect::Folder("C:\\One".into()));
    db.save_scan(&[g.clone()]).unwrap();
    let t0 = 1_800_000_000;
    let at = |a: i64, b: i64| [Event::Start { game: g.id.clone(), at: a }, Event::Progress { game: g.id.clone(), at: b, open: b - a, active: 0 }];
    assert_eq!(db.session_open(&g.id, t0).unwrap(), 0);
    db.apply(&at(t0, t0 + 600)).unwrap();
    assert_eq!(db.session_open(&g.id, t0 + 600).unwrap(), 600);
    // PugPlay restarts: the same session carries on, without the time in between.
    db.apply(&at(t0 + 700, t0 + 800)).unwrap();
    assert_eq!(db.session_open(&g.id, t0 + 800).unwrap(), 700);
    // Much later is a new session.
    assert_eq!(db.session_open(&g.id, t0 + 5000).unwrap(), 0);
}

#[test]
fn favorites_are_kept() {
    let mut db = Db::memory().unwrap();
    let game = |n: &str| Game::new("Steam", n, n, Detect::Folder(format!("C:\\{n}").into()));
    db.save_scan(&[game("a"), game("b")]).unwrap();
    let favorites = |db: &Db| db.library().unwrap().into_iter().filter(|e| e.favorite).map(|e| e.game.name).collect::<Vec<_>>();
    assert!(favorites(&db).is_empty());
    db.set_favorite("steam:a", true).unwrap();
    db.set_favorite("steam:a", true).unwrap();
    assert_eq!(favorites(&db), ["a"]);
    // Uninstalled and installed again, it is still a favorite.
    db.save_scan(&[game("b")]).unwrap();
    assert!(favorites(&db).is_empty());
    db.save_scan(&[game("a"), game("b")]).unwrap();
    assert_eq!(favorites(&db), ["a"]);
    db.set_favorite("steam:a", false).unwrap();
    assert!(favorites(&db).is_empty());
}

#[test]
fn pokemon_tcg_live_is_found_in_or_beside_its_listed_folder() {
    let t = Tmp::new("pokemon");
    let title = "Pokémon Trading Card Game Live";
    assert!(scan::pokemon(title, &t.0, "1").is_none()); // uninstalled
    t.put(&format!("{title}/Pokemon TCG Live.exe"), "");
    let own = t.0.join(title);
    for listed in [&t.0, &own] {
        let g = scan::pokemon(title, listed, "1.33.0.0").unwrap();
        assert_eq!((g.id.as_str(), g.name.as_str()), ("pokemon:tcglive", "Pokémon TCG Live"));
        assert_eq!(g.detect, Detect::Folder(own.clone()));
        assert_eq!(g.launch.as_deref(), Some(&*own.join("Pokemon TCG Live.exe").to_string_lossy()));
        let p = |name: &str| Proc { pid: 1, name: name.into(), path: Some(own.join(name).to_string_lossy().into()), minecraft: false };
        let games = [g];
        assert!(find(&p("Pokemon TCG Live.exe"), &games).is_some());
        assert!(find(&p("UnityCrashHandler64.exe"), &games).is_none());
    }
    assert!(scan::pokemon("Something else", &t.0, "1").is_none());
    assert!(scan::pokemon(title, Path::new(""), "1").is_none());
}
