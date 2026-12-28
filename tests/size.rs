use pugplay::db::Db;
use pugplay::minecraft;
use pugplay::model::{Detect, Game};
use pugplay::size::{due, measure, separate, shown, total, Count, Place, Places, Shown, Stopped};
use std::fs;
use std::path::PathBuf;

struct Tmp(PathBuf);
impl Tmp {
    fn new(n: &str) -> Self {
        let p = std::env::temp_dir().join(format!("pugplay-size-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn put(&self, f: &str, bytes: usize) -> PathBuf {
        let p = self.0.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![b'x'; bytes]).unwrap();
        p
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn count(dirs: &[PathBuf]) -> Option<i64> {
    measure(dirs, &mut || false).unwrap()
}

#[test]
fn adds_up_files_and_changes_nothing() {
    let t = Tmp::new("sum");
    let a = t.put("game/a.bin", 1000);
    t.put("game/deep/er/b.bin", 234);
    let before = fs::metadata(&a).unwrap().modified().unwrap();
    let game = t.0.join("game");
    assert_eq!(count(&[game.clone()]), Some(1234));
    // The same folder twice, and one inside another, count once.
    assert_eq!(count(&[game.join("deep"), game.clone(), game.clone()]), Some(1234));
    assert_eq!(fs::metadata(&a).unwrap().modified().unwrap(), before);
    assert_eq!(fs::read(&a).unwrap().len(), 1000);
    // Nothing found is unknown, never 0.
    fs::create_dir(t.0.join("empty")).unwrap();
    assert_eq!(count(&[t.0.join("empty")]), None);
    assert_eq!(count(&[t.0.join("missing")]), None);
    // A game starting stops the count.
    assert_eq!(measure(&[game], &mut || true), Err(Stopped));
}

#[cfg(windows)]
#[test]
fn does_not_follow_junctions() {
    let t = Tmp::new("links");
    t.put("game/a.bin", 100);
    t.put("elsewhere/big.bin", 9999);
    let link = |from: &str, to: &str| {
        let out = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(t.0.join(from))
            .arg(t.0.join(to))
            .output()
            .unwrap();
        assert!(out.status.success());
    };
    link("game\\link", "elsewhere");
    link("game\\loop", "game"); // would never end if followed
    assert_eq!(count(&[t.0.join("game")]), Some(100));
    link("whole", "elsewhere");
    assert_eq!(count(&[t.0.join("whole")]), None);
    // Remove the links themselves first, so cleaning up can't reach through them.
    for l in ["game\\link", "game\\loop", "whole"] {
        fs::remove_dir(t.0.join(l)).unwrap();
    }
    assert!(t.0.join("elsewhere/big.bin").is_file());
}

#[test]
fn what_is_shown_and_when_to_count() {
    let mut g = Game::new("Steam", "1", "One", Detect::Folder("C:\\One".into()));
    let here = Place::Folders(vec!["C:\\One".into()]);
    let c = |bytes, version: &str, at| Count { bytes, version: version.into(), at };
    g.version = "5".into();
    assert_eq!(shown(&g, None, &here), Shown::Calculating);
    assert_eq!(shown(&g, Some(&c(None, "5", 0)), &here), Shown::Unknown);
    assert_eq!(shown(&g, Some(&c(Some(0), "5", 0)), &here), Shown::Unknown);
    assert_eq!(shown(&g, Some(&c(Some(70), "4", 0)), &here), Shown::Known(70)); // until recounted
    assert_eq!(shown(&g, None, &Place::Ask), Shown::Ask);
    // The store's figure first, then the count, then the store's again after an update.
    g.store_size = 50;
    assert_eq!(shown(&g, None, &here), Shown::Known(50));
    assert_eq!(shown(&g, Some(&c(Some(70), "5", 0)), &here), Shown::Known(70));
    assert_eq!(shown(&g, Some(&c(Some(70), "4", 0)), &here), Shown::Known(50));
    assert_eq!(shown(&g, Some(&c(None, "5", 0)), &here), Shown::Known(50));

    let week = 7 * 86400;
    assert!(due(&g, None, &here, 0));
    assert!(!due(&g, Some(&c(Some(70), "5", 1000)), &here, 1000 + week - 1));
    assert!(due(&g, Some(&c(Some(70), "5", 1000)), &here, 1000 + week));
    assert!(due(&g, Some(&c(Some(70), "4", 1000)), &here, 1001));
    assert!(!due(&g, None, &Place::Ask, 0));
}

#[test]
fn manual_games_in_shared_folders_ask() {
    let manual = |exe: &str| Game::new("Manual", exe, exe, Detect::Exe(exe.into()));
    let mut places = Places {
        shared: ["C:\\Users\\Me\\Desktop", "C:\\Users\\Me\\Downloads", "C:\\Program Files", "C:\\Windows"].map(PathBuf::from).to_vec(),
        ..Default::default()
    };
    for exe in ["C:\\Users\\Me\\Desktop\\g.exe", "c:\\users\\me\\DOWNLOADS\\g.exe", "D:\\g.exe", "C:\\Users\\Me\\g.exe",
        "C:\\Program Files\\g.exe", "D:\\Games\\g.exe", "C:\\Program Files\\bin\\g.exe"] {
        assert_eq!(places.of(&manual(exe)), Place::Ask, "{exe}");
    }
    let folder = |exe: &str, places: &Places| match places.of(&manual(exe)) {
        Place::Folders(f) => f[0].to_string_lossy().into_owned(),
        Place::Ask => "ask".into(),
    };
    assert_eq!(folder("C:\\Users\\Me\\Desktop\\Game\\g.exe", &places), "C:\\Users\\Me\\Desktop\\Game");
    assert_eq!(folder("D:\\Games\\Cool\\bin\\x64\\g.exe", &places), "D:\\Games\\Cool");
    // A folder that holds another game is shared too.
    places.games = vec![manual("E:\\Stuff\\one.exe"), Game::new("Steam", "1", "S", Detect::Folder("E:\\Lib\\S".into()))];
    assert_eq!(folder("E:\\Stuff\\two.exe", &places), "ask");
    assert_eq!(folder("E:\\Stuff\\one.exe", &places), "E:\\Stuff");
    assert_eq!(folder("E:\\Lib\\x.exe", &places), "ask");
    places.chosen.insert("manual:D:\\g.exe".into(), "D:\\Real".into());
    assert_eq!(folder("D:\\g.exe", &places), "D:\\Real");
}

#[test]
fn minecraft_folders_count_once() {
    let t = Tmp::new("mc");
    let (home, data) = (t.0.join("home"), t.0.join("data"));
    t.put("data/.minecraft/saves/w.dat", 10);
    t.put("data/ModrinthApp/profiles/p.jar", 20);
    t.put("home/curseforge/minecraft/Instances/i.jar", 40);
    t.put("data/PrismLauncher/instances/x.jar", 80);
    let c = rusqlite::Connection::open(data.join("ModrinthApp/app.db")).unwrap();
    c.execute_batch("CREATE TABLE settings(custom_dir TEXT)").unwrap();
    // The usual case: the "custom" folder is the normal one.
    c.execute("INSERT INTO settings VALUES(?1)", [data.join("ModrinthApp").to_string_lossy()]).unwrap();
    drop(c);
    let db_size = fs::metadata(data.join("ModrinthApp/app.db")).unwrap().len() as i64;
    let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let f = minecraft::folders_for(&keys(&["official", "modrinth", "curseforge"]), &home, &data);
    assert_eq!(f.len(), 3);
    assert_eq!(count(&f), Some(70 + db_size)); // Prism isn't installed, so its leftovers don't count
    // CurseForge set to use a folder inside another launcher's.
    fs::create_dir_all(data.join("CurseForge")).unwrap();
    let inner = serde_json::json!({ "minecraftRoot": data.join(".minecraft/saves") }).to_string();
    fs::write(data.join("CurseForge/storage.json"), serde_json::json!({ "minecraft-settings": inner }).to_string()).unwrap();
    let f = minecraft::folders_for(&keys(&["official", "curseforge"]), &home, &data);
    assert_eq!(count(&f), Some(50));
}

#[test]
fn totals_do_not_overlap() {
    let g = |p: &[&str], b| (p.iter().map(PathBuf::from).collect::<Vec<_>>(), b);
    assert_eq!(total(vec![g(&["D:\\A\\inner"], 5), g(&["D:\\A"], 100), g(&["d:/a/"], 100), g(&["D:\\AB"], 7)]), 107);
    assert_eq!(total(vec![g(&["C:\\x", "C:\\y"], 30), g(&["C:\\x"], 10)]), 30);
    assert_eq!(separate(["D:\\A\\b", "D:\\a", "D:\\Ab"].map(PathBuf::from).to_vec()).len(), 2);
}

#[test]
fn sizes_are_saved() {
    let mut db = Db::memory().unwrap();
    let mut g = Game::new("Steam", "1", "One", Detect::Folder("C:\\One".into()));
    (g.store_size, g.version) = (123, "9".into());
    db.save_scan(&[g.clone()]).unwrap();
    let back = &db.games().unwrap()[0];
    assert_eq!((back.store_size, back.version.as_str()), (123, "9"));
    let c = Count { bytes: None, version: "9".into(), at: 5 };
    db.set_count(&g.id, Some(&c)).unwrap();
    assert_eq!(db.counts().unwrap()[&g.id], c);
    db.set_count(&g.id, None).unwrap();
    assert!(db.counts().unwrap().is_empty());
    db.set_folder(&g.id, "D:\\X".as_ref()).unwrap();
    assert_eq!(db.folders().unwrap()[&g.id], PathBuf::from("D:\\X"));
}

#[test]
fn folders_are_written_as_windows_does() {
    let t = Tmp::new("tidy");
    t.put("Some Game/Bin/a.exe", 1);
    let dir = t.0.join("Some Game");
    let messy = dir.to_string_lossy().to_lowercase().replace('\\', "/");
    let tidy = pugplay::size::tidy(messy.as_ref());
    assert!(tidy.ends_with("\\Some Game"), "{tidy}");
    assert!(!tidy.contains('/') && !tidy.starts_with(r"\\?\"), "{tidy}");
    // Gone, but still readable
    assert_eq!(pugplay::size::tidy("c:/gone/Game".as_ref()), r"C:\gone\Game");
}
