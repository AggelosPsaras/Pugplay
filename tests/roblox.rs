use pugplay::db::Db;
use pugplay::roblox::{allowed, icon_in, icon_file, info_with, logs, name_in, remove_icons, save_icon, Follow, Info, Logs, Visit, FRESH, NO_ICON};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::io::Write;

// Made-up IDs, in the format of real logs.
fn at(s: u32, rest: &str) -> String {
    format!("2026-01-31T20:{:02}:{:02}.861Z,1.234567,c4c0,6 {rest}", s / 60, s % 60)
}
fn joining(s: u32, place: u64) -> String {
    at(s, &format!("[FLog::Output] ! Joining game '11111111-2222-3333-4444-555555555555' place {place} at 203.0.113.7"))
}
fn report(s: u32, place: u64, universe: u64) -> String {
    at(s, &format!("[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:{place}, join_time:0.5, universeid:{universe}, referral_page:RequestFollowUser, sid:11111111-2222-3333-4444-555555555555, clienttime:1.5, userid:99,"))
}
fn gone(s: u32) -> String {
    at(s, "[FLog::Network] Time to disconnect replication data: 0.012")
}
fn follow(lines: &[String]) -> Option<Visit> {
    let mut f = Follow::default();
    lines.iter().for_each(|l| f.line(l));
    f.visit()
}
fn t(s: i64) -> i64 {
    chrono::DateTime::parse_from_rfc3339("2026-01-31T20:00:00Z").unwrap().timestamp() + s
}

#[test]
fn joining_gives_the_game_and_the_time() {
    let want = Visit { place: Some(100), universe: Some(7), since: t(10) };
    assert_eq!(follow(&[joining(10, 100), report(12, 100, 7)]), Some(want));
    assert_eq!(follow(&[joining(10, 100)]), Some(Visit { universe: None, ..want }));
}

#[test]
fn every_way_of_leaving_counts() {
    for end in [
        "[FLog::SingleSurfaceApp] returnToLuaApp: (stage:UGCGame).",
        "[FLog::SingleSurfaceApp] leaveUGCGameInternal",
        "[FLog::SingleSurfaceApp] shutDown: (stage:LuaApp).",
        "[FLog::Network] Time to disconnect replication data: 0.1",
        "[FLog::Network] Client has been disconnected with reason: Disconnected from game, please reconnect",
    ] {
        assert_eq!(follow(&[joining(1, 100), report(1, 100, 7), at(9, end)]), None, "{end}");
    }
}

#[test]
fn teleports_keep_the_time_only_within_a_game() {
    let first = [joining(0, 100), report(0, 100, 7), gone(300)];
    let then = |place, universe, s| follow(&[&first[..], &[joining(s, place), report(s, place, universe)]].concat()).unwrap();
    assert_eq!(then(101, 7, 305), Visit { place: Some(101), universe: Some(7), since: t(0) });
    assert_eq!(then(200, 8, 305), Visit { place: Some(200), universe: Some(8), since: t(305) });
    // Back in the same game after a break is a new visit.
    assert_eq!(then(100, 7, 600).since, t(600));
    // A new join without a leave before it.
    let v = follow(&[joining(0, 100), report(0, 100, 7), joining(50, 200), report(50, 200, 8)]).unwrap();
    assert_eq!((v.universe, v.since), (Some(8), t(50)));
}

#[test]
fn text_a_game_prints_cannot_change_the_result() {
    let v = follow(&[
        joining(0, 100),
        report(0, 100, 7),
        at(5, &format!("[FLog::Output] {}", report(5, 1, 1))),
        at(5, "[FLog::Output] ! Joining game 'x' place 1 at 1"),
        at(6, "[FLog::Output] [FLog::Network] Time to disconnect replication data: 1"),
        "nonsense".into(),
        "".into(),
    ]);
    assert_eq!(v.unwrap().universe, Some(7));
}

#[test]
fn the_log_is_read_as_it_grows() {
    let dir = std::env::temp_dir().join(format!("pugplay-roblox-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut log = Logs::default();
    assert!(log.poll(&dir, 0).is_err()); // nothing there
    std::fs::write(dir.join("0.1_x_Player_A_CrashHandler_last.log"), "").unwrap();
    std::fs::write(dir.join("RobloxPlayerInstaller_1.log"), "").unwrap();
    assert!(logs(&dir, 0).is_empty());

    let path = dir.join("0.1_x_Player_A_last.log");
    let mut f = std::fs::File::create(&path).unwrap();
    assert_eq!(log.poll(&dir, 0), Ok(None));
    let r = report(3, 100, 7);
    write!(f, "{}\r\n{}", joining(3, 100), &r[..r.len() - 20]).unwrap();
    assert_eq!(log.poll(&dir, 0).unwrap().unwrap().universe, None); // half a line
    write!(f, "{}\r\n", &r[r.len() - 20..]).unwrap();
    assert_eq!(log.poll(&dir, 0).unwrap().unwrap().universe, Some(7));
    writeln!(f, "{}", gone(9)).unwrap();
    assert_eq!(log.poll(&dir, 0), Ok(None));
    // Left over from before Roblox was started.
    assert!(logs(&dir, i64::MAX / 2).is_empty());
    drop(f);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_needed_addresses_are_allowed() {
    assert!(allowed("https://games.roblox.com/v1/games?universeIds=7"));
    assert!(allowed("https://apis.roblox.com/universes/v1/places/7/universe"));
    for u in [
        "http://games.roblox.com/v1/games?universeIds=7",
        "https://games.roblox.com/v1/games?universeIds=7&x=1",
        "https://games.roblox.com/v1/games?universeIds=",
        "https://games.roblox.com.example.com/v1/games?universeIds=7",
        "https://apis.roblox.com/universes/v1/places/7/../8/universe",
        "https://users.roblox.com/v1/users/1",
    ] {
        assert!(!allowed(u), "{u}");
    }
}

#[test]
fn answers_are_checked() {
    let games = json!({ "data": [{ "id": 7, "name": "  My\n Game " }] });
    assert_eq!(name_in(&games, 7).as_deref(), Some("My Game"));
    assert_eq!(name_in(&games, 8), None);
    assert_eq!(name_in(&json!({ "errors": [] }), 7), None);
    let icon = |u: &str| icon_in(&json!({ "data": [{ "targetId": 7, "imageUrl": u }] }), 7);
    assert!(icon("https://tr.rbxcdn.com/a/512/512/Image/Png/noFilter").is_some());
    assert!(icon("https://example.com/a.png").is_none());
    assert!(icon(&format!("https://tr.rbxcdn.com/{}", "a".repeat(300))).is_none());
}

#[test]
fn a_game_is_looked_up_once_and_then_remembered() {
    let db = Db::memory().unwrap();
    let asked = RefCell::new(vec![]);
    let online = |u: &str| -> Option<Value> {
        assert!(allowed(u), "{u}");
        asked.borrow_mut().push(u.to_string());
        Some(if u.contains("/places/") {
            json!({ "universeId": 7 })
        } else if u.contains("icons") {
            json!({ "data": [{ "targetId": 7, "imageUrl": "https://tr.rbxcdn.com/a" }] })
        } else {
            json!({ "data": [{ "id": 7, "name": "Seven" }] })
        })
    };
    let offline = |_: &str| None;
    let v = Visit { place: Some(100), universe: Some(7), since: 0 };
    let seven = Some(Info { name: "Seven".into(), icon: Some("https://tr.rbxcdn.com/a".into()) });

    assert_eq!(info_with(&db, &v, 1000, &offline), None);
    assert_eq!(info_with(&db, &v, 1000, &online), seven);
    assert_eq!(asked.borrow().len(), 2);
    assert_eq!(info_with(&db, &v, 1000 + FRESH - 1, &online), seven);
    assert_eq!(asked.borrow().len(), 2);
    // Old, but better than nothing.
    assert_eq!(info_with(&db, &v, 1000 + FRESH, &offline), seven);
    info_with(&db, &v, 1000 + FRESH, &online);
    assert_eq!(asked.borrow().len(), 4);
    // Only the place is known.
    assert_eq!(info_with(&db, &Visit { universe: None, ..v }, 1000 + FRESH, &online), seven);
    assert_eq!(asked.borrow().len(), 5);
}

#[test]
fn a_second_copy_that_only_passes_the_game_on_changes_nothing() {
    let dir = std::env::temp_dir().join(format!("pugplay-roblox-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let write = |n: &str, lines: &[String]| {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(n)).unwrap();
        lines.iter().for_each(|l| writeln!(f, "{l}").unwrap());
    };
    let mut log = Logs::default();
    write("0.1_x_Player_A_last.log", &[at(0, "[FLog::Output] started")]);
    assert_eq!(log.poll(&dir, 0), Ok(None));
    std::thread::sleep(std::time::Duration::from_millis(1100)); // so it is newer
    write("0.1_x_Player_B_last.log", &[at(5, "[FLog::Output] started")]);
    write("0.1_x_Player_A_last.log", &[joining(5, 100), report(5, 100, 7)]);
    assert_eq!(log.poll(&dir, 0).unwrap().unwrap().universe, Some(7));
    // Teleported to another place of the game, in the same log.
    write("0.1_x_Player_A_last.log", &[gone(47), joining(47, 101), report(47, 101, 7)]);
    assert_eq!(log.poll(&dir, 0), Ok(Some(Visit { place: Some(101), universe: Some(7), since: t(5) })));
    write("0.1_x_Player_A_last.log", &[gone(90)]);
    assert_eq!(log.poll(&dir, 0), Ok(None));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_missing_icon_is_asked_for_again_but_not_at_once() {
    let db = Db::memory().unwrap();
    let asked = RefCell::new(0);
    let no_icon = |u: &str| -> Option<Value> {
        *asked.borrow_mut() += 1;
        Some(if u.contains("icons") { json!({ "data": [] }) } else { json!({ "data": [{ "id": 7, "name": "Seven" }] }) })
    };
    let v = Visit { place: None, universe: Some(7), since: 0 };
    for at in [1000, 1000 + NO_ICON - 1] {
        assert_eq!(info_with(&db, &v, at, &no_icon).unwrap().name, "Seven");
        assert_eq!(*asked.borrow(), 2);
    }
    info_with(&db, &v, 1000 + NO_ICON, &no_icon);
    assert_eq!(*asked.borrow(), 4);
}

#[test]
fn icons_are_saved_once_replaced_and_removed() {
    let dir = std::env::temp_dir().join(format!("pugplay-roblox-icons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let asked = RefCell::new(0);
    let png = |_: &str| {
        *asked.borrow_mut() += 1;
        Some(b"\x89PNG....".to_vec())
    };
    let (a, b) = ("https://tr.rbxcdn.com/a", "https://tr.rbxcdn.com/b");
    save_icon(&dir, 7, a, &png);
    save_icon(&dir, 7, a, &png);
    save_icon(&dir, 77, a, &png);
    assert_eq!(*asked.borrow(), 2);
    // Only pictures, and only from Roblox. The old one stays until there is a new one.
    save_icon(&dir, 7, "https://example.com/a", &png);
    save_icon(&dir, 7, b, &|_| Some(b"<html>".to_vec()));
    assert!(icon_file(&dir, 7, a).is_file() && !icon_file(&dir, 7, b).exists());
    assert_eq!(*asked.borrow(), 2);
    save_icon(&dir, 7, b, &png);
    assert!(!icon_file(&dir, 7, a).exists() && icon_file(&dir, 7, b).is_file());
    remove_icons(&dir, 7, None);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1); // the other game's
    std::fs::remove_dir_all(&dir).unwrap();
}
