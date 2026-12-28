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
        launchers::{self, Opened},
        matcher, minecraft,
        model::{Detect, Game},
        runner::{self, Note},
        scan,
        schedule::Scanner,
        win,
    };

    type Res<T> = Result<T, Box<dyn std::error::Error>>;

    const HELP: &str = "\
PugPlay - every launcher, one playtime tracker

  pugplay                    List your games, then start tracking
  pugplay scan               List the games it can find
  pugplay track [--hidden]   Track playtime (hidden: no window)
  pugplay stats [days]       Playtime for the last N days (default 7, or 'all')
  pugplay play <name>        Start a game
  pugplay running            Show which games are running
  pugplay add <name> <exe>   Add a game the scan missed
  pugplay ignore <name>      Leave something out ('unignore' to undo)
  pugplay autostart on|off   Track in the background from sign-in";

    pub fn run() -> Res<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let dir = win::data_dir()?;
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
            ["running"] => running(&db),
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
                // Prefer the desktop app, which tracks from the tray, and the installed one most.
                let me = std::env::current_exe()?;
                let app = win::installed_app().unwrap_or_else(|| me.with_file_name(win::APP_EXE));
                if app.is_file() {
                    win::autostart_on(&app, "--tray")?;
                    println!("PugPlay will start in the tray from your next sign-in.");
                } else {
                    win::autostart_on(&me, "track --hidden")?;
                    println!("PugPlay will track in the background from your next sign-in.");
                }
                println!("Run 'autostart on' again if you move PugPlay.");
                Ok(())
            }
            ["autostart", "off"] => {
                win::autostart_off()?;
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

    /// update.ps1 reads this, so keep the wording in step with it.
    fn running(db: &Db) -> Res<()> {
        let games = db.games()?;
        let mut on: Vec<&str> =
            win::processes().iter().filter_map(|p| runner::open_game(p, &games)).map(|g| g.name.as_str()).collect();
        on.sort();
        on.dedup();
        if on.is_empty() {
            println!("No game is running");
        } else {
            println!("Running: {}", on.join(", "));
        }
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
            [g] => {
                match launchers::play(g, minecraft::choose(db.setting(minecraft::SETTING)?.as_deref(), &minecraft::installed()))? {
                    Opened::Game => println!("Starting {}", g.name),
                    Opened::Launcher(l) => println!("Opened {l}. Start {} from there.", g.name),
                    Opened::Choose => println!("Choose a launcher for {} in the PugPlay app first.", g.name),
                }
                Ok(())
            }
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
        // Kept open: the loop ends when the sender goes away.
        let (_keep, cmds) = std::sync::mpsc::channel();
        runner::run(db, &mut Scanner::default(), &cmds, |n| {
            if hidden {
                return;
            }
            match n {
                Note::Started { name, .. } => println!("  started  {name}"),
                Note::Stopped { name, .. } => println!("  stopped  {name}"),
                Note::Open { .. } | Note::Running(_) | Note::Scan(_) => {}
                Note::SaveFailed(e) => eprintln!("  could not save: {e}"),
            }
        });
        Ok(())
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
