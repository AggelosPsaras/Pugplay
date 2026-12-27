//! Cover lookup against a small stand-in for SteamGridDB.

use pugplay::covers::{find_all, Error, SteamGridDb};
use pugplay::db::Db;
use pugplay::model::{Detect, Game};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3];

/// Answers like SteamGridDB and records each request, with whether the key came along.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let (log, b) = (Arc::new(Mutex::new(vec![])), base.clone());
    let seen = log.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty());
            let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or("").to_string();
            let auth = lines.find(|l| l.to_lowercase().starts_with("authorization:")).unwrap_or_default();
            seen.lock().unwrap().push(format!("{path}{}", if auth.is_empty() { "" } else { " +key" }));
            let (code, body): (u16, Vec<u8>) = if path.starts_with("/img/") {
                (200, PNG.to_vec())
            } else if !auth.ends_with("Bearer good") {
                (401, b"{}".to_vec())
            } else if path.starts_with("/search/autocomplete/Minecraft") {
                (200, br#"{"data":[{"id":1,"name":"Minecraft Dungeons"},{"id":2,"name":"Minecraft"}]}"#.to_vec())
            } else if path.starts_with("/search/") {
                (200, br#"{"data":[{"id":9,"name":"Something Else"}]}"#.to_vec())
            } else if path.starts_with("/grids/game/2") {
                (200, format!(r#"{{"data":[{{"url":"https://evil.example/x.png"}},{{"url":"{b}/img/a.png"}}]}}"#).into_bytes())
            } else {
                (404, b"{}".to_vec())
            };
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(&body);
        }
    });
    (base, log)
}

#[test]
fn finds_steam_files_then_asks_online() {
    let t = std::env::temp_dir().join(format!("pugplay-covers-{}", std::process::id()));
    let (covers, cache) = (t.join("covers"), t.join("steam/appcache/librarycache"));
    std::fs::create_dir_all(&covers).unwrap();
    std::fs::create_dir_all(cache.join("1")).unwrap();
    std::fs::create_dir_all(cache.join("2/abc")).unwrap();
    std::fs::write(cache.join("1/library_600x900.jpg"), "old layout").unwrap();
    std::fs::write(cache.join("1/header.jpg"), "h").unwrap();
    std::fs::write(cache.join("2/abc/library_capsule.jpg"), "new layout").unwrap();
    std::fs::write(cache.join("2/abc/library_header.jpg"), "h").unwrap();

    let game = |store: &str, key: &str, name: &str| Game::new(store, key, name, Detect::Folder(format!("C:\\{key}").into()));
    let mut store = Db::memory().unwrap();
    store
        .save_scan(&[
            game("Steam", "1", "One"),
            game("Steam", "2", "Two"),
            game("Modrinth", "p", "Minecraft: My Private Server"),
            game("CurseForge", "q", "Minecraft: Secret Pack"),
            game("Riot", "r", "Unknown Thing®"),
        ])
        .unwrap();
    let db = |f: &mut dyn FnMut(&Db)| f(&store);
    let steam = t.join("steam");
    let run = |online: Option<&SteamGridDb>, now| find_all(&db, &covers, Some(&steam), online, now, &|| {});
    let (base, log) = server();

    // Without a key nothing goes online.
    run(None, 1_800_000_000).unwrap();
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(covers.join("steam-2.jpg")).unwrap(), "new layout");
    assert_eq!(store.art().unwrap()["steam:1"].banner.as_deref(), Some("steam-1-wide.jpg"));

    assert_eq!(run(Some(&SteamGridDb::at(&base, "bad")), 1_800_000_000), Err(Error::BadKey));
    log.lock().unwrap().clear();

    let good = SteamGridDb::at(&base, "good");
    run(Some(&good), 1_800_000_000).unwrap();
    let art = store.art().unwrap();
    assert_eq!(art["modrinth:p"].cover.as_deref(), Some("grid-minecraft.png"));
    assert_eq!(art["curseforge:q"].cover, art["modrinth:p"].cover);
    assert_eq!(art["riot:r"].cover, None, "an unrelated result must not be used");
    let seen = std::mem::take(&mut *log.lock().unwrap());
    let text = seen.join("\n");
    assert!(!text.contains("Private") && !text.contains("Secret"), "{text}");
    assert_eq!(seen.iter().filter(|s| s.contains("autocomplete/Minecraft")).count(), 1, "{text}");
    assert!(seen.iter().filter(|s| s.starts_with("/img/")).all(|s| !s.contains("+key")), "{text}");
    assert!(text.contains("autocomplete/Unknown%20Thing +key"), "{text}");

    // Misses aren't asked about again until later, or after a new key.
    run(Some(&good), 1_800_000_100).unwrap();
    assert!(log.lock().unwrap().is_empty());
    store.retry_art().unwrap();
    run(Some(&good), 1_800_000_200).unwrap();
    assert_eq!(log.lock().unwrap().len(), 1);

    // A custom cover wins, and removing it brings the found one back.
    let cover = || store.library().unwrap().into_iter().find(|e| e.game.id == "steam:1").unwrap().cover.unwrap();
    store.set_cover("steam:1", Some("mine.png"), true).unwrap();
    assert_eq!(cover(), ("mine.png".into(), true));
    store.set_cover("steam:1", None, true).unwrap();
    assert_eq!(cover(), ("steam-1.jpg".into(), false));
    let _ = std::fs::remove_dir_all(&t);
}

#[cfg(windows)]
#[test]
fn key_is_saved_and_removed() {
    use pugplay::win::secret;
    let name = format!("PugPlay test {}", std::process::id());
    assert_eq!(secret::get(&name), None);
    assert!(secret::set(&name, "abc123"));
    assert!(secret::set(&name, "def456"));
    assert_eq!(secret::get(&name).as_deref(), Some("def456"));
    secret::delete(&name);
    assert_eq!(secret::get(&name), None);
}
