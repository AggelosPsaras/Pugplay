//! Looks for news of favorite games now and then, on its own thread, and
//! never while a game is running.

use crate::commands::{game, text, Res};
use crate::sizes::{game_running, now};
use crate::Store;
use pugplay::db::Db;
use pugplay::news::{self, Error};
use pugplay::win;
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// How often to see whether any news is old.
const LOOK: Duration = Duration::from_secs(10 * 60);
/// How often to check whether the game that is in the way has closed.
const WAIT: Duration = Duration::from_secs(30);
/// Starting PugPlay comes first.
const START: Duration = Duration::from_secs(5);

enum Ask {
    /// Favorites changed, so one may have no news yet.
    Look,
    /// This game's page was opened.
    Game(String),
    /// "Refresh" was clicked.
    All,
}

#[derive(Default)]
struct Doing {
    refreshing: AtomicBool,
    /// Due, but a game is running.
    waiting: AtomicBool,
}

pub struct News {
    ask: Mutex<Sender<Ask>>,
    doing: Arc<Doing>,
}

impl News {
    pub fn start(app: AppHandle, file: PathBuf) -> Self {
        let (tx, rx) = channel();
        let doing = Arc::new(Doing::default());
        let shared = doing.clone();
        std::thread::spawn(move || {
            win::background_thread();
            let Ok(db) = Db::open(&file) else { return };
            let (mut all, mut extra) = (false, HashSet::new());
            let mut pause = START;
            loop {
                let mut take = |a| match a {
                    Ask::Look => {}
                    Ask::Game(id) => drop(extra.insert(id)),
                    Ask::All => all = true,
                };
                match rx.recv_timeout(pause) {
                    Ok(a) => take(a),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                // One look is enough for several requests.
                while let Ok(a) = rx.try_recv() {
                    take(a);
                }
                let done = look(&app, &db, &shared, all, &extra);
                if done {
                    all = false;
                    extra.clear();
                }
                pause = if done { LOOK } else { WAIT };
            }
        });
        News { ask: Mutex::new(tx), doing }
    }

    fn send(&self, a: Ask) {
        let _ = self.ask.lock().unwrap_or_else(|e| e.into_inner()).send(a);
    }

    pub fn wake(&self) {
        self.send(Ask::Look);
    }
}

/// False if there is more to look for but a game is running.
fn look(app: &AppHandle, db: &Db, doing: &Doing, all: bool, extra: &HashSet<String>) -> bool {
    let (Ok(games), Ok(favorites), Ok(checks)) = (db.games(), db.favorites(), db.news_checks()) else { return true };
    let due = |id: &str| checks.get(id).is_none_or(|c| c.due(now()));
    let todo: Vec<_> = games
        .into_iter()
        .filter(|g| news::provider(g).is_some())
        .filter(|g| (favorites.contains(&g.id) && (all || due(&g.id))) || (extra.contains(&g.id) && due(&g.id)))
        .collect();
    let tell = || drop(app.emit("news", ()));
    let set = |refreshing, waiting| {
        let was = (doing.refreshing.swap(refreshing, Ordering::Relaxed), doing.waiting.swap(waiting, Ordering::Relaxed));
        if was != (refreshing, waiting) {
            tell();
        }
    };
    if todo.is_empty() {
        set(false, false);
        return true;
    }
    let installed = db.installed().unwrap_or_default();
    // Asked before every request, in case a game starts halfway.
    let get = |url: &str| if game_running(&installed) { Err(Error::Held) } else { news::get(url) };
    let held = game_running(&installed);
    set(!held, held);
    let done = !held && news::refresh(db, &todo, now(), &get, &tell);
    set(false, !done);
    done
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    game: String,
    key: String,
    title: String,
    date: i64,
    source: String,
    excerpt: String,
    patch: bool,
    seen: bool,
}

#[derive(Serialize)]
pub struct NewsCheck {
    game: String,
    /// When its news was last updated, or 0.
    ok: i64,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct AllNews {
    /// Newest first.
    items: Vec<NewsItem>,
    checks: Vec<NewsCheck>,
    /// Games that have a source for news.
    covered: Vec<String>,
    refreshing: bool,
    waiting: bool,
}

#[tauri::command(async)]
pub fn news(s: State<Store>, n: State<News>) -> Res<AllNews> {
    let db = s.db();
    let items = db.news().map_err(text)?.into_iter().map(|(game, i, seen)| NewsItem {
        game, seen, key: i.key, title: i.title, date: i.date, source: i.source, excerpt: i.excerpt, patch: i.patch,
    });
    let checks = db.news_checks().map_err(text)?.into_iter().map(|(game, c)| NewsCheck { game, ok: c.ok, error: c.error });
    let games = db.games().map_err(text)?;
    Ok(AllNews {
        items: items.collect(),
        checks: checks.collect(),
        covered: games.into_iter().filter(|g| news::provider(g).is_some()).map(|g| g.id).collect(),
        refreshing: n.doing.refreshing.load(Ordering::Relaxed),
        waiting: n.doing.waiting.load(Ordering::Relaxed),
    })
}

#[tauri::command(async)]
pub fn refresh_news(n: State<News>) {
    n.send(Ask::All);
}

/// For a game that isn't a favorite, whose news is only looked for when its page opens.
#[tauri::command(async)]
pub fn want_news(s: State<Store>, n: State<News>, id: String) -> Res<()> {
    n.send(Ask::Game(game(&s, &id)?.id));
    Ok(())
}

#[tauri::command(async)]
pub fn see_news(s: State<Store>, game: String, key: String) -> Res<()> {
    s.db().see_news(&game, &key).map_err(text)
}

/// Opens an item in the browser. Its link is the saved one, never one the interface sends.
#[tauri::command(async)]
pub fn open_news(s: State<Store>, game: String, key: String) -> Res<()> {
    let all = s.db().news().map_err(text)?;
    let url = all.into_iter().find(|(g, i, _)| *g == game && i.key == key).map(|(_, i, _)| i.url);
    let url = url.filter(|u| news::safe_link(u)).ok_or("That item is no longer there")?;
    if win::open(&url, "") { Ok(()) } else { Err("Windows couldn't open your browser".into()) }
}
