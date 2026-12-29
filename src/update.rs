//! Finds out whether there is a newer PugPlay on GitHub. It only tells: nothing
//! is downloaded or installed.

use crate::db::Db;
use serde_json::Value;
use std::time::Duration;

const RELEASES: &str = "https://api.github.com/repos/AggelosPsaras/Pugplay/releases?per_page=10";
/// Where people download it. Opened as is, never an address GitHub sent.
pub const PAGE: &str = "https://github.com/AggelosPsaras/Pugplay/releases";

/// How long to wait before asking again.
pub const EVERY: i64 = 24 * 3600;
/// The same, if that failed.
pub const RETRY: i64 = 3600;

/// The newest version seen, and when to ask again.
const FOUND: &str = "update_found";
const NEXT: &str = "update_next";

type Version = (u32, u32, u32);

/// "v1.2.3" or "1.2.3", and nothing else.
pub fn version(s: &str) -> Option<Version> {
    let mut n = s.strip_prefix('v').unwrap_or(s).split('.').map(|n| n.parse().ok().filter(|_| n.bytes().all(|b| b.is_ascii_digit())));
    let v = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(v)
}

/// The newest version in GitHub's answer that has an installer. Early versions
/// are pre-releases, so those count too.
pub fn newest(data: &[u8]) -> Option<Version> {
    let v: Value = serde_json::from_slice(data).ok()?;
    let ready = |r: &&Value| {
        let files = r["assets"].as_array();
        r["draft"] == false && files.is_some_and(|f| f.iter().any(|f| f["name"].as_str().is_some_and(|n| n.ends_with("-setup.exe"))))
    };
    v.as_array()?.iter().filter(ready).filter_map(|r| version(r["tag_name"].as_str()?)).max()
}

/// Sends nothing about this PC or the version it has.
pub fn get() -> Option<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent("PugPlay")
        .build()
        .into();
    let mut r = agent.get(RELEASES).header("Accept", "application/vnd.github+json").call().ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    r.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec().ok()
}

pub fn due(db: &Db, now: i64) -> bool {
    let next: i64 = db.setting(NEXT).ok().flatten().and_then(|t| t.parse().ok()).unwrap_or(0);
    // Too far ahead means the clock was set back.
    now >= next || next > now + EVERY
}

/// Asks, and remembers the answer. If that fails, what was known stays.
pub fn check(db: &Db, now: i64, get: &dyn Fn() -> Option<Vec<u8>>) -> rusqlite::Result<()> {
    let found = get().and_then(|d| newest(&d));
    if let Some((a, b, c)) = found {
        db.set_setting(FOUND, &format!("{a}.{b}.{c}"))?;
    }
    db.set_setting(NEXT, &(now + if found.is_some() { EVERY } else { RETRY }).to_string())
}

/// The version to update to, if there is a newer one than `current`.
pub fn newer(db: &Db, current: &str) -> Option<String> {
    let found = db.setting(FOUND).ok()??;
    (version(&found)? > version(current)?).then_some(found)
}
