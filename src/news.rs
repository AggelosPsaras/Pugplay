//! Patch notes and news, straight from the official sources. Each source is a
//! `Provider`. Whatever they send is untrusted: only plain text and https
//! links leave this file.

use crate::db::Db;
use crate::model::Game;
use serde_json::Value;
use std::time::Duration;

/// How long news is kept before looking again.
pub const EVERY: i64 = 4 * 3600;
/// The same, if there was no connection.
pub const OFFLINE: i64 = 15 * 60;
/// Items kept for each game.
const KEEP: usize = 20;
/// Older patches kept on top of that, as some developers post much else.
const KEEP_PATCHES: usize = 10;
/// How many posts to ask Steam for, to find those patches.
const POSTS: usize = 100;
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Never changes, so an item that was seen stays seen.
    pub key: String,
    pub title: String,
    pub url: String,
    /// Unix time.
    pub date: i64,
    /// Who published it.
    pub source: String,
    pub excerpt: String,
    pub patch: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A game is running, so nothing was asked.
    Held,
    Offline,
    /// It answered with something unexpected.
    Bad(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Held => write!(f, "a game is running"),
            Error::Offline => write!(f, "no connection"),
            Error::Bad(e) => write!(f, "{e}"),
        }
    }
}

/// Fetches an address. Tests use saved answers instead.
pub type Get<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, Error>;

/// Somewhere news comes from. To add one, implement this and list it in `PROVIDERS`.
pub trait Provider: Sync {
    fn covers(&self, game: &Game) -> bool;
    /// The latest news. An error keeps what was saved before.
    fn fetch(&self, game: &Game, get: Get) -> Result<Vec<Item>, Error>;
}

const PROVIDERS: &[&dyn Provider] = &[&Steam, &Riot];

pub fn provider(g: &Game) -> Option<&'static dyn Provider> {
    PROVIDERS.iter().copied().find(|p| p.covers(g))
}

// ---------------------------------------------------------------- Steam

const STEAM: &str = "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/";
/// What the game's own developer posts.
const OFFICIAL: &str = "steam_community_announcements";
/// Press in other languages than the rest of PugPlay.
const NOT_ENGLISH: &str = "PlayGround.ru";

pub struct Steam;

fn app_id(g: &Game) -> Option<u64> {
    g.id.strip_prefix("steam:")?.parse().ok()
}

impl Provider for Steam {
    fn covers(&self, g: &Game) -> bool {
        app_id(g).is_some()
    }

    fn fetch(&self, g: &Game, get: Get) -> Result<Vec<Item>, Error> {
        let Some(app) = app_id(g) else { return Ok(vec![]) };
        let url = format!("{STEAM}?appid={app}&count={POSTS}&maxlength=600");
        let own = steam_items(&get(&format!("{url}&feeds={OFFICIAL}"))?, app)?;
        // The press only fills in for a developer who never posts.
        Ok(newest(if own.is_empty() { steam_items(&get(&url)?, app)? } else { own }))
    }
}

/// The latest items, and the latest patches even if they are older.
pub fn newest(mut all: Vec<Item>) -> Vec<Item> {
    all.sort_by_key(|i| -i.date);
    let (mut n, mut patches) = (0, 0);
    all.retain(|i| {
        n += 1;
        patches += i.patch as usize;
        n <= KEEP || (i.patch && patches <= KEEP_PATCHES)
    });
    all
}

pub fn steam_items(data: &[u8], app: u64) -> Result<Vec<Item>, Error> {
    let v: Value = serde_json::from_slice(data).map_err(|_| Error::Bad("Steam sent something unexpected".into()))?;
    let all = v["appnews"]["newsitems"].as_array().ok_or(Error::Bad("Steam sent something unexpected".into()))?;
    Ok(all
        .iter()
        // Press articles about other games can be mixed in.
        .filter(|i| i["appid"].as_u64() == Some(app))
        .filter_map(|i| {
            let s = |k: &str| i[k].as_str().unwrap_or("");
            let own = s("feedname") == OFFICIAL;
            let title = plain(s("title"), 200);
            let tagged = i["tags"].as_array().is_some_and(|t| t.iter().any(|t| t == "patchnotes"));
            let url = s("url").replace(' ', "%20");
            let good = !s("gid").is_empty() && !title.is_empty() && safe_link(&url) && !s("feedname").starts_with(NOT_ENGLISH);
            good.then(|| Item {
                key: s("gid").into(),
                patch: own && (tagged || is_patch(&title)),
                source: if own { "Steam".into() } else { plain(s("feedlabel"), 40) },
                excerpt: plain(&spaced(s("contents")), 220),
                date: i["date"].as_i64().unwrap_or(0),
                title,
                url,
            })
        })
        .collect())
}

/// Steam joins paragraphs without a space: "It is out.Have fun".
fn spaced(s: &str) -> String {
    let mut out = String::new();
    let (mut before, mut last) = (' ', ' ');
    for c in s.chars() {
        if ".!?".contains(last) && before.is_lowercase() && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
        (before, last) = (last, c);
    }
    out
}

// ----------------------------------------------------------------- Riot

/// The patch notes page of each game's own website.
const RIOT: &[(&str, &str)] = &[
    ("riot:league_of_legends.live", "https://www.leagueoflegends.com"),
    ("riot:valorant.live", "https://playvalorant.com"),
    ("riot:teamfighttactics.live", "https://teamfighttactics.leagueoflegends.com"),
];
const PATCHES: &str = "/en-us/news/tags/patch-notes/";

pub struct Riot;

fn riot_site(g: &Game) -> Option<&'static str> {
    RIOT.iter().find(|(id, _)| *id == g.id).map(|(_, site)| *site)
}

impl Provider for Riot {
    fn covers(&self, g: &Game) -> bool {
        riot_site(g).is_some()
    }

    fn fetch(&self, g: &Game, get: Get) -> Result<Vec<Item>, Error> {
        let Some(site) = riot_site(g) else { return Ok(vec![]) };
        riot_items(&get(&format!("{site}{PATCHES}"))?, site)
    }
}

/// Riot has no feed, but its pages carry their articles as data.
pub fn riot_items(page: &[u8], site: &str) -> Result<Vec<Item>, Error> {
    let changed = || Error::Bad("Riot's page has changed".into());
    let text = String::from_utf8_lossy(page);
    let data = text
        .split_once("id=\"__NEXT_DATA__\"")
        .and_then(|(_, t)| t.split_once('>'))
        .and_then(|(_, t)| t.split_once("</script>"))
        .ok_or_else(changed)?
        .0;
    let v: Value = serde_json::from_str(data).map_err(|_| changed())?;
    let mut out = vec![];
    articles(&v, site, &mut out);
    out.sort_by_key(|i| -i.date);
    out.truncate(KEEP);
    // There are always some, so none means they are somewhere else now.
    if out.is_empty() { Err(changed()) } else { Ok(out) }
}

/// Wherever on the page they are, so a small redesign changes nothing.
fn articles(v: &Value, site: &str, out: &mut Vec<Item>) {
    if let Some(i) = article(v, site) {
        if !out.iter().any(|o| o.key == i.key) {
            out.push(i);
        }
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|v| articles(v, site, out)),
        Value::Object(o) => o.values().for_each(|v| articles(v, site, out)),
        _ => {}
    }
}

fn article(v: &Value, site: &str) -> Option<Item> {
    let date = chrono::DateTime::parse_from_rfc3339(v["publishedAt"].as_str()?).ok()?.timestamp();
    let title = plain(v["title"].as_str()?, 200);
    let path = v["action"]["payload"]["url"].as_str()?;
    let url = if path.starts_with('/') { format!("{site}{path}") } else { path.into() };
    if title.is_empty() || !safe_link(&url) {
        return None;
    }
    let excerpt = plain(v["description"]["body"].as_str().unwrap_or(""), 220);
    Some(Item { key: path.into(), title, url, date, source: "Riot Games".into(), excerpt, patch: true })
}

// ------------------------------------------------------------ Untrusted

/// Whether a link may be opened: https, to a plain host name.
pub fn safe_link(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && url.len() <= 1000
        && url.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>\\^`{|}".contains(&b))
}

/// Text alone, without HTML, Steam's own markup, pictures or addresses.
pub fn plain(s: &str, max: usize) -> String {
    // Once more after decoding, as "&lt;b&gt;" would come out as a tag.
    let s = strip(&decode(&strip(s)));
    let words = s.split_whitespace().filter(|w| {
        !w.trim_start_matches('(').starts_with("http") && !w.starts_with("{STEAM_CLAN") && !w.bytes().all(|b| b == b'#')
    });
    let mut out = String::new();
    for w in words {
        let w: String = w.chars().filter(|c| !c.is_control()).collect();
        if out.chars().count() + w.chars().count() + 1 > max {
            return format!("{}...", out.trim_end_matches(['.', ',', ' ', ':', '-']));
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&w);
    }
    out
}

fn strip(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['<', '[']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let close = if rest.starts_with('<') { '>' } else { ']' };
        let inside = &rest[1..];
        let name: String = inside.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        let tag = match close {
            '>' => inside.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)),
            // "[PC] Update" isn't markup.
            _ => BBCODE.contains(&name.as_str()) || inside.starts_with("/*") || inside.starts_with("*]"),
        };
        if !tag {
            out.push_str(&rest[..1]);
            rest = inside;
            continue;
        }
        // A tag that never ends was cut off.
        let mut after = rest.find(close).map_or("", |i| &rest[i + 1..]);
        // What is between these is not text.
        if !inside.starts_with('/') && ["script", "style", "img", "previewyoutube"].contains(&name.as_str()) && !(close == '>' && name == "img") {
            let end = if close == '>' { format!("</{name}") } else { format!("[/{name}") };
            // ASCII only, so positions stay the same.
            if let Some(i) = after.to_ascii_lowercase().find(&end) {
                after = after[i..].find(close).map_or("", |j| &after[i + j + 1..]);
            } else if close == '>' {
                after = "";
            }
        }
        out.push(' ');
        rest = after;
    }
    out + rest
}

const BBCODE: &[&str] = &[
    "b", "i", "u", "s", "p", "h1", "h2", "h3", "h4", "h5", "url", "img", "list", "olist", "quote", "code", "table", "tr", "td", "th",
    "hr", "spoiler", "strike", "noparse", "previewyoutube", "video", "carousel", "expand", "dynamiclink", "color", "c", "emoticon",
];

fn decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let found = end.and_then(|e| {
            let c = match &rest[1..e] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                n => {
                    let n = n.strip_prefix('#')?;
                    let code = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                    char::from_u32(code?)?
                }
            };
            Some((c, e + 1))
        });
        let (c, n) = found.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[n..];
    }
    out + rest
}

/// Goes by the title, as many developers leave out Steam's own label for patches.
pub fn is_patch(title: &str) -> bool {
    let t = title.to_lowercase();
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric() && c != '.').map(|w| w.trim_matches('.')).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if has(&["preview", "trailer", "teaser", "teasers", "upcoming", "timeline", "cinematic", "faq", "program", "livestream", "stream"]) {
        return false;
    }
    if has(&["patch", "patches", "patchnotes", "hotfix", "hotfixes", "changelog", "bugfix", "bugfixes"])
        || ["release notes", "update notes", "bug fixes"].iter().any(|p| t.contains(p))
    {
        return true;
    }
    // "Dota 2 Update - 12/7/2026"
    let dated = t.split_whitespace().any(|w| w.split('/').count() == 3 && w.split('/').all(|n| n.parse::<u32>().is_ok()));
    if dated && has(&["update"]) {
        return true;
    }
    // "Version 3.0.2 Release", but not "1.0 Loading Screens".
    let version = words.iter().any(|w| {
        let w = w.strip_prefix('v').unwrap_or(w);
        w.contains('.') && w.starts_with(|c: char| c.is_ascii_digit()) && w.split('.').take(2).all(|n| n.parse::<u32>().is_ok())
    });
    version && has(&["version", "update", "release", "released", "out", "launches", "live", "available"])
}

// ----------------------------------------------------------- Looking

/// The only addresses PugPlay asks for news. No account, key, cookie or redirect.
pub fn allowed(url: &str) -> bool {
    url.strip_prefix(STEAM).is_some_and(|q| q.starts_with("?appid="))
        || RIOT.iter().any(|(_, site)| url.strip_prefix(site) == Some(PATCHES))
}

pub fn get(url: &str) -> Result<Vec<u8>, Error> {
    if !allowed(url) {
        return Err(Error::Bad("that isn't a news source".into()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let mut r = agent.get(url).call().map_err(|_| Error::Offline)?;
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|_| Error::Offline),
        s => Err(Error::Bad(format!("error {s}"))),
    }
}

/// How looking for one game's news went.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Check {
    /// When it last worked, or 0.
    pub ok: i64,
    /// When to look again.
    pub next: i64,
    /// Set if the last time failed.
    pub error: Option<String>,
}

impl Check {
    pub fn due(&self, now: i64) -> bool {
        // Too far ahead means the clock was set back.
        now >= self.next || self.next > now + EVERY
    }
}

/// Looks for news of these games, each on its own, so one that fails leaves
/// the rest alone. False if a game that is running stopped it.
pub fn refresh(db: &Db, games: &[Game], now: i64, get: Get, changed: &dyn Fn()) -> bool {
    for g in games {
        let Some(p) = provider(g) else { continue };
        let saved = match p.fetch(g, get) {
            Err(Error::Held) => return false,
            Ok(items) => db.save_news(&g.id, &items, now),
            Err(e) => db.news_failed(&g.id, &e.to_string(), now + if e == Error::Offline { OFFLINE } else { EVERY }),
        };
        if let Err(e) = saved {
            eprintln!("could not save news: {e}");
        }
        changed();
    }
    true
}
