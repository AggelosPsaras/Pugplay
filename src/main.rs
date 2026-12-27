#[cfg(not(windows))]
fn main() {
    eprintln!("PugPlay only runs on Windows.");
}

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        eprintln!("Error: {e}");
        // Opened by double-click: keep the window up so the message can be read.
        if std::env::args().len() == 1 {
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod app {
    use pugplay::{
        db::{local_day, Db},
        matcher,
        model::{Detect, Game},
        scan,
        tracker::{Event, Snapshot, Tracker},
        win,
    };
    use std::collections::{HashMap, HashSet};
    use std::time::Duration;

    type Res<T> = Result<T, Box<dyn std::error::Error>>;
    const TICK: Duration = Duration::from_secs(5);
    const RESCAN_TICKS: u32 = 60; // every 5 minutes

    const HELP: &str = "\
PugPlay - every launcher, one playtime tracker

  pugplay                    List your games, then start tracking
  pugplay scan               List the games it can find
  pugplay track [--hidden]   Track playtime (hidden: no window)
  pugplay stats [days]       Playtime for the last N days (default 7, or 'all')
  pugplay play <name>        Start a game
  pugplay add <name> <exe>   Add a game the scan missed
  pugplay ignore <name>      Leave something out ('unignore' to undo)
  pugplay autostart on|off   Track in the background from sign-in";

    pub fn run() -> Res<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA")?).join("PugPlay");
        std::fs::create_dir_all(&dir)?;
        let mut db = Db::open(&dir.join("pugplay.db"))?;
        match a.as_slice() {
            [] => {
                list(&mut db)?;
                track(&mut db, false)
            }
            ["scan"] => list(&mut db),
            ["track"] => track(&mut db, false),
            ["track", "--hidden"] => track(&mut db, true),
            ["stats"] => stats(&db, Some(7)),
            ["stats", "all"] => stats(&db, None),
            ["stats", n] => stats(&db, Some(n.parse().map_err(|_| "days must be a number or 'all'")?)),
            ["add", name, exe] => {
                let p = std::path::absolute(exe)?;
                if !p.is_file() {
                    return Err(format!("no file at {}", p.display()).into());
                }
                let mut g = Game::new("Manual", &matcher::norm(&p.to_string_lossy()), name, Detect::Exe(p.clone()));
                g.launch = Some(p.to_string_lossy().into_owned());
                db.add(&g)?;
                println!("Added {name}");
                Ok(())
            }
            ["ignore", rest @ ..] if !rest.is_empty() => ignore(&db, &rest.join(" "), true),
            ["unignore", rest @ ..] if !rest.is_empty() => ignore(&db, &rest.join(" "), false),
            ["play", rest @ ..] if !rest.is_empty() => play(&mut db, &rest.join(" ")),
            ["autostart", "on"] => {
                win::autostart(true)?;
                println!("PugPlay will track in the background from your next sign-in.");
                println!("Run 'autostart on' again if you move pugplay.exe.");
                Ok(())
            }
            ["autostart", "off"] => {
                win::autostart(false)?;
                println!("Autostart is off.");
                Ok(())
            }
            _ => {
                println!("{HELP}");
                Ok(())
            }
        }
    }

    fn list(db: &mut Db) -> Res<()> {
        db.save_scan(&scan::scan_all())?;
        let games = db.games()?;
        let mut store = "";
        for g in &games {
            if g.store != store {
                store = &g.store;
                println!("\n{store}");
            }
            println!("  {}", g.name);
        }
        println!("\n{} games found", games.len());
        Ok(())
    }

    fn ignore(db: &Db, name: &str, on: bool) -> Res<()> {
        if db.set_ignored(name, on)? == 0 {
            return Err(format!("no game called '{name}'").into());
        }
        println!("{} {name}", if on { "Ignoring" } else { "No longer ignoring" });
        Ok(())
    }

    fn play(db: &mut Db, query: &str) -> Res<()> {
        db.save_scan(&scan::scan_all())?;
        let q = query.to_lowercase();
        let games = db.games()?;
        let exact: Vec<&Game> = games.iter().filter(|g| g.name.to_lowercase() == q).collect();
        let hits = if exact.is_empty() {
            games.iter().filter(|g| g.name.to_lowercase().contains(&q)).collect()
        } else {
            exact
        };
        match hits.as_slice() {
            [] => Err(format!("no game matches '{query}'").into()),
            [g] => match &g.launch {
                Some(t) if win::open(t, &g.launch_args) => {
                    println!("Starting {}", g.name);
                    Ok(())
                }
                Some(_) => Err(format!("Windows couldn't start {}", g.name).into()),
                None => Err(format!("{} has to be started from {} for now", g.name, g.store).into()),
            },
            many => {
                println!("Several games match:");
                many.iter().for_each(|g| println!("  {} ({})", g.name, g.store));
                Ok(())
            }
        }
    }

    fn track(db: &mut Db, hidden: bool) -> Res<()> {
        if !win::single_instance() {
            return Err("PugPlay is already tracking".into());
        }
        if hidden {
            win::hide_console();
        } else {
            println!("\nTracking. Keep this window open while you play; Ctrl+C stops it.");
        }
        let mut idle = win::Idle::default();
        let mut tracker = Tracker::default();
        let mut games = vec![];
        let mut names: HashMap<String, String> = HashMap::new();
        let mut n = 0u32;
        loop {
            if n % RESCAN_TICKS == 0 {
                // If the database is busy, carry on with the list we have.
                if let Ok(g) = db.save_scan(&scan::scan_all()).and_then(|_| db.games()) {
                    games = g;
                }
                names.extend(games.iter().map(|g| (g.id.clone(), g.name.clone())));
                tracker.set_foreground_only(
                    games.iter().filter(|g| g.foreground_only).map(|g| g.id.clone()).collect(),
                );
            }
            n = n.wrapping_add(1);

            let front = win::foreground_pid();
            let (mut running, mut foreground) = (HashSet::new(), None);
            for p in win::processes() {
                if let Some(g) = matcher::find(&p, &games) {
                    if p.pid == front {
                        foreground = Some(g.id.clone());
                    }
                    running.insert(g.id.clone());
                }
            }
            let now = chrono::Utc::now().timestamp();
            let events = tracker.tick(&Snapshot { now, running, foreground, idle_secs: idle.secs() });
            if !hidden {
                for e in &events {
                    match e {
                        Event::Start { game, .. } => println!("  started  {}", names[game]),
                        Event::End { game, .. } => println!("  stopped  {}", names[game]),
                        _ => {}
                    }
                }
            }
            // The database can be briefly locked; missing one update isn't worth stopping for.
            if let Err(e) = db.apply(&events) {
                if !hidden {
                    eprintln!("  could not save: {e}");
                }
            }
            std::thread::sleep(TICK);
        }
    }

    fn dur(secs: i64) -> String {
        format!("{}h {:02}m", secs / 3600, secs % 3600 / 60)
    }

    fn stats(db: &Db, days: Option<i64>) -> Res<()> {
        let now = chrono::Utc::now().timestamp();
        let since = days.map_or(String::new(), |d| local_day(now - (d.clamp(1, 36500) - 1) * 86400));
        let rows = db.stats(&since)?;
        if rows.is_empty() {
            println!("Nothing tracked in this period yet.");
            return Ok(());
        }
        println!("\n{:<34} {:<12} {:>9} {:>9} {:>9}", "Game", "Launcher", "Played", "Open", "Sessions");
        for r in &rows {
            let name: String = r.name.chars().take(33).collect();
            println!("{:<34} {:<12} {:>9} {:>9} {:>9}", name, r.store, dur(r.active), dur(r.open), r.sessions);
            if days.is_none() && r.prior_minutes > 0 {
                println!("  plus {} on Steam before tracking", dur(r.prior_minutes * 60));
            }
        }
        println!("\nTotal played: {}\n", dur(rows.iter().map(|r| r.active).sum()));
        let per_day = db.days(&since)?;
        let max = per_day.iter().map(|d| d.1).max().unwrap_or(1).max(1);
        for (d, s) in per_day.iter().rev().take(14).rev() {
            println!("{d}  {:<30} {}", "#".repeat((s * 30 / max) as usize), dur(*s));
        }
        Ok(())
    }
}
