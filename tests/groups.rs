use pugplay::db::{group_name, Db, Group};
use pugplay::model::{Detect, Game};

fn game(n: &str) -> Game {
    Game::new("Steam", n, n, Detect::Folder(format!("C:\\{n}").into()))
}
fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("steam:{n}")).collect()
}
fn names(db: &Db) -> Vec<String> {
    db.groups().unwrap().into_iter().map(|g| g.name).collect()
}
fn db() -> Db {
    let mut db = Db::memory().unwrap();
    db.save_scan(&[game("a"), game("b"), game("c")]).unwrap();
    db
}

#[test]
fn a_game_can_be_in_several_groups() {
    let mut db = db();
    let one = db.add_group("One", &ids(&["a", "b"])).unwrap();
    let two = db.add_group("Two", &[]).unwrap();
    db.set_in_group(two, &ids(&["b", "c"]), true).unwrap();
    db.set_in_group(two, &ids(&["b"]), true).unwrap(); // already in it
    assert_eq!(
        db.groups().unwrap(),
        [Group { id: one, name: "One".into(), games: ids(&["a", "b"]) }, Group { id: two, name: "Two".into(), games: ids(&["b", "c"]) }]
    );
    db.set_in_group(one, &ids(&["a", "b", "c"]), false).unwrap();
    assert!(db.groups().unwrap()[0].games.is_empty());
    assert_eq!(db.groups().unwrap()[1].games.len(), 2);
}

#[test]
fn a_reinstalled_game_is_still_in_its_groups() {
    let mut db = db();
    db.add_group("One", &ids(&["a"])).unwrap();
    db.save_scan(&[game("b")]).unwrap();
    assert!(db.library().unwrap().iter().all(|e| e.game.id != "steam:a"));
    assert_eq!(db.groups().unwrap()[0].games, ids(&["a"]));
    db.save_scan(&[game("a"), game("b")]).unwrap();
    assert!(db.library().unwrap().iter().any(|e| e.game.id == "steam:a"));
    assert_eq!(db.groups().unwrap()[0].games, ids(&["a"]));
}

#[test]
fn deleting_a_group_keeps_its_games_and_can_be_undone() {
    let mut db = db();
    let made: Vec<i64> = ["One", "Two", "Three"].iter().map(|n| db.add_group(n, &ids(&["a", "b"])).unwrap()).collect();
    db.save_scan(&[game("b"), game("c")]).unwrap(); // "a" isn't installed right now
    let before = db.groups().unwrap();
    db.delete_group(made[1]).unwrap();
    assert_eq!(names(&db), ["One", "Three"]);
    assert_eq!(db.library().unwrap().len(), 2);
    // A new group never gets an old id. It goes last when the other comes back.
    let new = db.add_group("New", &[]).unwrap();
    assert!(!made.contains(&new));
    db.restore_group(&before[1], &made).unwrap();
    assert_eq!(names(&db), ["One", "Two", "Three", "New"]);
    assert_eq!(db.groups().unwrap()[..3], before);
}

#[test]
fn groups_keep_their_order() {
    let mut db = db();
    let id: Vec<i64> = ["One", "Two", "Three"].iter().map(|n| db.add_group(n, &[]).unwrap()).collect();
    db.order_groups(&[id[2], id[0], id[1]]).unwrap();
    assert_eq!(names(&db), ["Three", "One", "Two"]);
    db.rename_group(id[0], "Uno").unwrap();
    db.add_group("Four", &[]).unwrap();
    assert_eq!(names(&db), ["Three", "Uno", "Two", "Four"]);
}

#[test]
fn groups_are_in_backups_and_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("pugplay-groups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (file, copy) = (dir.join("a.db"), dir.join("b.db"));
    let mut db = Db::open(&file).unwrap();
    db.save_scan(&[game("a")]).unwrap();
    db.add_group("One", &ids(&["a"])).unwrap();
    Db::backup(&file, &copy).unwrap(); // while it is in use
    let want = db.groups().unwrap();
    drop(db);
    for f in [&file, &copy] {
        assert_eq!(Db::open(f).unwrap().groups().unwrap(), want);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn names_are_checked() {
    let all = [Group { id: 1, name: "Παιχνίδια".into(), games: vec![] }];
    assert_eq!(group_name("  Co-op   nights ", &all, None).unwrap(), "Co-op nights");
    for bad in ["", "  ", "favorites", "ALL", "παιχνίδια", &"x".repeat(41)] {
        assert!(group_name(bad, &all, None).is_err(), "{bad}");
    }
    // A group may keep its own name, or change only its capitals.
    assert!(group_name("ΠΑΙΧΝΊΔΙΑ", &all, Some(1)).is_ok());
}
