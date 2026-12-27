//! Cover lookup against a small stand-in for SteamGridDB.

use pugplay::covers::{query, same_game, CoverProvider, Error, Finder, Shape, SteamGridDb};
use pugplay::db::Db;
use pugplay::model::{Detect, Game};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 1];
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
            } else if ["/grids/game/2", "/heroes/game/2", "/logos/game/2"].iter().any(|p| path.starts_with(p)) {
                (200, format!(r#"{{"data":[{{"url":"https://evil.example/x.png"}},{{"url":"{b}/img/a.png","thumb":"{b}/img/a-small.png"}},{{"url":"{b}/img/b.png"}}]}}"#).into_bytes())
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
    std::fs::write(cache.join("1/library_600x900.jpg"), JPG).unwrap();
    std::fs::write(cache.join("1/header.jpg"), JPG).unwrap();
    std::fs::write(cache.join("2/abc/library_capsule.jpg"), JPG).unwrap();
    std::fs::write(cache.join("2/abc/library_header.jpg"), JPG).unwrap();

    for f in ["1/library_hero.jpg", "1/logo.png", "2/abc/library_hero.jpg", "2/abc/logo.png"] {
        std::fs::write(cache.join(f), if f.ends_with("png") { PNG } else { JPG }).unwrap();
    }

    let game = |store: &str, key: &str, name: &str| Game::new(store, key, name, Detect::Folder(format!("C:\\{key}").into()));
    let mut store = Db::memory().unwrap();
    store
        .save_scan(&[
            game("Steam", "1", "One"),
            game("Steam", "2", "Two"),
            game("Minecraft", "game", "Minecraft"),
            game("Riot", "r", "Unknown Thing®"),
        ])
        .unwrap();
    let db = |f: &mut dyn FnMut(&Db)| f(&store);
    let steam = t.join("steam");
    let finder = |online: Option<&'static SteamGridDb>, now| Finder {
        db: &db,
        dir: &covers,
        steam: Some(&steam),
        online: online.map(|o| o as &dyn CoverProvider),
        now,
    };
    let run = |online, now| finder(online, now).find_all(&|| {});
    let at = |key: &str, base: &str| -> &'static SteamGridDb { Box::leak(Box::new(SteamGridDb::at(base, key))) };
    let (base, log) = server();

    // Without a key nothing goes online.
    run(None, 1_800_000_000).unwrap();
    assert!(log.lock().unwrap().is_empty());
    let saved = |f: &Option<String>| std::fs::read(covers.join(f.as_ref().unwrap())).unwrap();
    for id in ["steam:1", "steam:2"] {
        let a = &store.art().unwrap()[id];
        assert_eq!((saved(&a.cover), saved(&a.banner)), (JPG.to_vec(), JPG.to_vec()));
        let h = &store.heroes().unwrap()[id];
        assert_eq!((saved(&h.art), saved(&h.logo)), (JPG.to_vec(), PNG.to_vec()));
    }

    // Steam's large art is found even if the cover site can't be used.
    store.set_hero("steam:1", &Default::default()).unwrap();
    assert_eq!(run(Some(at("bad", &base)), 1_800_000_000), Err(Error::BadKey));
    assert_eq!(saved(&store.heroes().unwrap()["steam:1"].art), JPG);
    log.lock().unwrap().clear();

    let good = at("good", &base);
    run(Some(good), 1_800_000_000).unwrap();
    let art = store.art().unwrap();
    assert_eq!(saved(&art["minecraft:game"].cover), PNG);
    assert_eq!(art["riot:r"].cover, None, "an unrelated result must not be used");
    let heroes = store.heroes().unwrap();
    assert_eq!((saved(&heroes["minecraft:game"].art), saved(&heroes["minecraft:game"].logo)), (PNG.to_vec(), PNG.to_vec()));
    assert_eq!((&heroes["riot:r"].art, &heroes["riot:r"].logo), (&None, &None));
    let seen = std::mem::take(&mut *log.lock().unwrap());
    let text = seen.join("\n");
    let pictures = |s: &&String| ["/grids/", "/heroes/", "/logos/"].iter().any(|p| s.starts_with(p));
    assert_eq!(seen.iter().filter(pictures).count(), 4, "{text}");
    assert!(seen.iter().filter(pictures).all(|s| s.contains("nsfw=false&humor=false")), "{text}");
    assert_eq!(seen.iter().filter(|s| s.contains("autocomplete/Minecraft")).count(), 1, "{text}");
    assert!(seen.iter().filter(|s| s.starts_with("/img/")).all(|s| !s.contains("+key")), "{text}");
    assert!(text.contains("autocomplete/Unknown%20Thing +key"), "{text}");

    // Misses aren't asked about again until later, or after a new key.
    run(Some(good), 1_800_000_100).unwrap();
    assert!(log.lock().unwrap().is_empty());
    store.retry_art().unwrap();
    run(Some(at("good", &base)), 1_800_000_200).unwrap();
    assert_eq!(log.lock().unwrap().len(), 1);

    // Choosing: safe addresses only, with a thumbnail for each.
    let games = store.games().unwrap();
    let find = |id: &str| games.iter().find(|g| g.id == id).unwrap();
    let options = good.options(&query(find("minecraft:game")), Shape::Cover).unwrap();
    assert_eq!(options.len(), 2);
    assert!(options[0].thumb.ends_with("a-small.png") && options[1].thumb.ends_with("b.png"));
    assert!(good.download("https://evil.example/x.png").is_err());

    // Neither a scan nor a refresh may touch a custom cover, and removing it brings the found one back.
    let cover = |id: &str| store.library().unwrap().into_iter().find(|e| e.game.id == id).unwrap().cover;
    let before = cover("steam:1").unwrap();
    std::fs::write(covers.join("custom-mine.png"), "mine").unwrap();
    store.set_cover("steam:1", Some("custom-mine.png"), true).unwrap();
    run(Some(good), 1_900_000_000).unwrap();
    assert!(finder(Some(good), 1_900_000_001).refresh(find("steam:1")).unwrap());
    assert_eq!(cover("steam:1"), Some(("custom-mine.png".into(), true)));
    assert_eq!(std::fs::read_to_string(covers.join("custom-mine.png")).unwrap(), "mine");
    assert_eq!(saved(&store.heroes().unwrap()["steam:1"].art), JPG, "a refresh keeps the large art");
    store.set_cover("steam:1", None, true).unwrap();
    let after = cover("steam:1").unwrap();
    assert!(!after.1 && covers.join(&after.0).is_file());
    assert!(after != before && !covers.join(&before.0).exists(), "the replaced picture is cleaned up");

    // A wrong picture goes when there is no good match, but not when the site is down.
    let wrong = |s: &Db| s.set_art("riot:r", &pugplay::db::Art { cover: Some(after.0.clone()), ..Default::default() }).unwrap();
    wrong(&store);
    assert!(finder(Some(at("good", "http://127.0.0.1:1")), 1).refresh(find("riot:r")).is_err());
    assert!(cover("riot:r").is_some());
    assert!(!finder(Some(good), 1_900_000_002).refresh(find("riot:r")).unwrap());
    assert_eq!(cover("riot:r"), None);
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

#[test]
fn only_good_matches() {
    for (a, b) in [("TFT: Teamfight Tactics", "Teamfight Tactics"), ("Valorant", "VALORANT"), ("Pokémon TCG Live", "pokémon tcg live")] {
        assert!(same_game(a, b), "{a} / {b}");
    }
    for (a, b) in [("Portal 2", "Portal"), ("Minecraft Dungeons", "Minecraft"), ("Something", "Else"), ("It", "It Takes Two"), ("", "x")] {
        assert!(!same_game(a, b), "{a} / {b}");
    }
}
