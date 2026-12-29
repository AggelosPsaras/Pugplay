use pugplay::db::Db;
use pugplay::model::{Detect, Game};
use pugplay::news::{self, allowed, is_patch, newest, plain, riot_items, safe_link, steam_items, Error, Item, EVERY};
use std::cell::RefCell;

const DOTA: &[u8] = include_bytes!("news/steam-dota.json");
const BITBURNER: &[u8] = include_bytes!("news/steam-bitburner.json");
const PRESS: &[u8] = include_bytes!("news/steam-press.json");
const LOL: &[u8] = include_bytes!("news/riot-lol.html");
const VAL: &[u8] = include_bytes!("news/riot-val.html");
const TFT: &[u8] = include_bytes!("news/riot-tft.html");
const NOW: i64 = 1_798_500_000;

fn game(store: &str, key: &str) -> Game {
    Game::new(store, key, key, Detect::Folder(format!("C:\\{key}").into()))
}

fn item(key: &str, date: i64, patch: bool) -> Item {
    Item { key: key.into(), title: key.into(), url: "https://example.com/".into(), date, source: "Steam".into(), excerpt: "".into(), patch }
}

fn unseen(db: &Db) -> Vec<String> {
    db.news().unwrap().into_iter().filter(|n| !n.2).map(|n| n.1.key).collect()
}

#[test]
fn steam_posts_become_plain_items() {
    let all = steam_items(DOTA, 570).unwrap();
    assert_eq!(all[0].title, "NEW HERO: BEX & BOGG");
    assert_eq!(all[0].source, "Steam");
    assert!(all[0].excerpt.starts_with("Her whole life, everyone's told Bex"), "{}", all[0].excerpt);
    assert!(all.iter().all(|i| safe_link(&i.url) && !i.excerpt.contains(['[', '{', '<'])));

    let all = steam_items(BITBURNER, 1812820).unwrap();
    let titles: Vec<_> = all.iter().map(|i| (i.title.as_str(), i.patch)).collect();
    assert_eq!(titles[0], ("Version 3.0.2 Release", true));
    // Without Steam's label.
    assert_eq!(titles[3], ("Major Update: 3.0.0", true));
}

#[test]
fn older_patches_are_kept_among_many_posts() {
    let mut all: Vec<_> = (0..100).map(|n| item(&n.to_string(), 1000 - n, false)).collect();
    for n in (50..80).chain([5]) {
        all[n].patch = true;
    }
    let kept = newest(all);
    assert_eq!(kept.len(), 20 + 9);
    assert_eq!(kept.iter().filter(|i| i.patch).count(), 10);
    assert_eq!(kept.last().unwrap().key, "58");
}

#[test]
fn joined_paragraphs_get_a_space() {
    let post = br#"{"appnews":{"newsitems":[{"gid":"1","appid":1,"title":"T","url":"https://a.com/","contents":"It is out!Have fun with 1.0.Bye. U.S.A"}]}}"#;
    assert_eq!(steam_items(post, 1).unwrap()[0].excerpt, "It is out! Have fun with 1.0.Bye. U.S.A");
}

#[test]
fn press_is_english_about_this_game_and_never_a_patch() {
    let all = steam_items(PRESS, 4150720).unwrap();
    let press: Vec<_> = all.iter().filter(|i| i.source != "Steam").collect();
    assert!(!press.is_empty());
    assert!(press.iter().all(|i| !i.patch && !i.source.starts_with("PlayGround") && safe_link(&i.url)));
    assert!(all.iter().all(|i| !i.title.contains("Top Sellers")));
}

#[test]
fn press_is_only_asked_for_without_official_posts() {
    let asked = RefCell::new(vec![]);
    let run = |official: &'static [u8], id: &str| {
        asked.borrow_mut().clear();
        let get = |url: &str| {
            assert!(allowed(url), "{url}");
            asked.borrow_mut().push(url.to_string());
            Ok(if url.contains("&feeds=") { official.to_vec() } else { PRESS.to_vec() })
        };
        let g = game("Steam", id);
        (news::provider(&g).unwrap().fetch(&g, &get).unwrap(), asked.borrow().len())
    };
    let (own, n) = run(DOTA, "570");
    assert!(n == 1 && own.iter().all(|i| i.source == "Steam"));
    let (press, n) = run(br#"{"appnews":{"appid":4150720,"newsitems":[],"count":0}}"#, "4150720");
    assert!(n == 2 && !press.is_empty());
}

#[test]
fn riot_pages_become_patches() {
    let first = |page, site| riot_items(page, site).unwrap().remove(0);
    let lol = first(LOL, "https://www.leagueoflegends.com");
    assert_eq!(lol.title, "League of Legends Patch 26.24 Notes");
    assert_eq!(lol.url, "https://www.leagueoflegends.com/en-us/news/game-updates/league-of-legends-patch-26-24-notes");
    assert_eq!((lol.date, lol.excerpt.as_str(), lol.patch), (1_796_756_400, "Welcome to the last patch of 2026!", true));
    assert_eq!(first(VAL, "https://playvalorant.com").title, "VALORANT Patch Notes 13.11");
    assert_eq!(first(TFT, "https://teamfighttactics.leagueoflegends.com").title, "Teamfight Tactics patch 19.2");
}

#[test]
fn unexpected_answers_are_errors() {
    for bad in [&b""[..], b"<html>", b"{}", b"[]"] {
        assert!(steam_items(bad, 570).is_err());
        assert!(riot_items(bad, "https://playvalorant.com").is_err());
    }
    let empty = br#"<script id="__NEXT_DATA__" type="application/json">{"props":{}}</script>"#;
    assert!(riot_items(empty, "https://playvalorant.com").is_err());
}

#[test]
fn each_game_has_the_right_source() {
    let has = |s, k| news::provider(&game(s, k)).is_some();
    assert!(has("Steam", "570") && has("Riot", "valorant.live") && has("Riot", "league_of_legends.live") && has("Riot", "teamfighttactics.live"));
    assert!(!has("Riot", "valorant.pbe") && !has("Epic", "570") && !has("Steam", "570&x=1"));
}

#[test]
fn text_loses_markup_and_scripts() {
    for (from, to) in [
        ("<p>Hello <b>you</b></p><script>alert(1)</script> there", "Hello you there"),
        ("&lt;script&gt;alert(1)&lt;/script&gt;Fine &amp; good &#39;x&#x27;", "Fine & good 'x'"),
        ("[h1]Big[/h1][img]{STEAM_CLAN_IMAGE}/1/a.png[/img][url=https://a.b]link[/url] [PC] 1 < 2", "Big link [PC] 1 < 2"),
        ("cut <a href=\"https://exa", "cut"),
        ("<SCRIPT>never closed", ""),
        ("## New https://a.b/c.png stuff &bogus; é[", "New stuff &bogus; é["),
    ] {
        assert_eq!(plain(from, 200), to, "{from}");
    }
    assert_eq!(plain("one two three four", 12), "one two...");
}

#[test]
fn only_https_links_open() {
    assert!(safe_link("https://playvalorant.com/en-us/news/"));
    for bad in [
        "http://a.com/", "javascript:alert(1)", "file:///C:/x.exe", "steam://run/1", "https://", "https:///x", "https://a.com@evil.com/",
        "https://a.com/ b", "https://a.com/\"", "https://a.com\\b", "HTTPS//a.com", "C:\\x.exe", "https://localhost/",
    ] {
        assert!(!safe_link(bad), "{bad}");
    }
}

#[test]
fn only_news_sources_are_asked() {
    for bad in ["https://example.com/", "http://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=1", "https://api.steampowered.com/ISteamUser/", "https://playvalorant.com.evil.com/en-us/news/tags/patch-notes/"] {
        assert!(!allowed(bad) && news::get(bad).is_err(), "{bad}");
    }
}

#[test]
fn titles_tell_patches_from_news() {
    for t in ["Version 3.4 \"The Finality of the Day\" Update Announcement", "Terraria 1.4.5.7 - Out Now for PC!", "Hotfix 2", "Dota 2 Update - 12/7/2026", "v2.8.0 Release: 5 March 2025", "Patch Notes"] {
        assert!(is_patch(t), "{t}");
    }
    for t in ["1.0 Loading Screens", "Version 3.5 Special Program", "Seasonal Winter Microtransactions 2026", "Patchwork quilt", "Patch 2.1 Preview", "Upcoming Plans for Patch 0.2.1", "Path of Exile 2: 1.0 Full Release FAQ", "The Fall of Innocence - 1.0 Release Cinematic", "Path of Exile 2 Full Release - What We Are Working On"] {
        assert!(!is_patch(t), "{t}");
    }
}

#[test]
fn only_new_items_are_unseen() {
    let db = Db::memory().unwrap();
    db.add(&game("Steam", "1")).unwrap();
    db.save_news("steam:1", &[item("old", 10, true)], NOW).unwrap();
    assert!(unseen(&db).is_empty());
    let all = [item("news", 40, false), item("new", 30, true), item("mid", 20, true), item("old", 10, true)];
    db.save_news("steam:1", &all, NOW).unwrap();
    assert_eq!(unseen(&db), ["news", "new", "mid"]);
    // News says nothing about the patches below it, but a patch does.
    db.see_news("steam:1", "news").unwrap();
    assert_eq!(unseen(&db), ["new", "mid"]);
    db.see_news("steam:1", "new").unwrap();
    db.save_news("steam:1", &all, NOW).unwrap();
    assert!(unseen(&db).is_empty());
}

#[test]
fn one_source_failing_leaves_the_rest() {
    let db = Db::memory().unwrap();
    let games = [game("Riot", "valorant.live"), game("Steam", "570")];
    games.iter().for_each(|g| db.add(g).unwrap());
    let good = |url: &str| Ok(if url.contains("steam") { DOTA.to_vec() } else { VAL.to_vec() });
    assert!(news::refresh(&db, &games, NOW, &good, &|| {}));
    let count = db.news().unwrap().len();

    let later = NOW + EVERY;
    let riot_down = |url: &str| if url.contains("steam") { Ok(DOTA.to_vec()) } else { Err(Error::Bad("error 500".into())) };
    assert!(news::refresh(&db, &games, later, &riot_down, &|| {}));
    assert_eq!(db.news().unwrap().len(), count);
    let checks = db.news_checks().unwrap();
    let (riot, steam) = (&checks["riot:valorant.live"], &checks["steam:570"]);
    assert_eq!((riot.ok, riot.error.as_deref()), (NOW, Some("error 500")));
    assert_eq!((steam.ok, steam.error.as_deref()), (later, None));
}

#[test]
fn looks_every_few_hours_and_not_while_playing() {
    let db = Db::memory().unwrap();
    let g = game("Steam", "570");
    db.add(&g).unwrap();
    let games = [g];
    assert!(!news::refresh(&db, &games, NOW, &|_| Err(Error::Held), &|| {}));
    assert!(db.news_checks().unwrap().is_empty());
    assert!(news::refresh(&db, &games, NOW, &|_| Ok(DOTA.to_vec()), &|| {}));
    let c = db.news_checks().unwrap().remove("steam:570").unwrap();
    assert!(!c.due(NOW + EVERY - 1) && c.due(NOW + EVERY) && c.due(NOW - 10));
    // Without a connection it tries again sooner.
    news::refresh(&db, &games, NOW, &|_| Err(Error::Offline), &|| {});
    assert!(db.news_checks().unwrap()["steam:570"].due(NOW + news::OFFLINE));
}
