#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod news;
mod plugins;
mod presence;
mod sizes;
mod tracking;
mod update;
mod visible;

use pugplay::{db::Db, win};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

/// The interface's own database connection. The tracker has a separate one.
pub struct Store {
    db: Mutex<Db>,
    pub covers: PathBuf,
    /// Held while covers are being looked up.
    pub finding: Mutex<()>,
}

impl Store {
    pub fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Shows the window, building it if it was closed. Closing destroys it, so
/// only the tracker is left running while you play.
fn show(app: &AppHandle) {
    app.state::<tracking::Tracking>().opened();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let app = app.clone();
    // Building a window inside an event handler deadlocks on Windows.
    std::thread::spawn(move || {
        let r = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .title("PugPlay")
            .inner_size(1240.0, 820.0)
            .min_inner_size(720.0, 520.0)
            .center()
            .theme(Some(tauri::Theme::Dark))
            .background_color(tauri::window::Color(18, 16, 15, 255))
            .build();
        if let Err(e) = r {
            eprintln!("could not open the window: {e}");
        }
    });
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        app.state::<presence::Presence>().stop();
        // Playtime is saved first.
        app.state::<tracking::Tracking>().stop();
        plugins::stop(&app);
        app.exit(0);
    });
}

/// Asks the copy that's already running to quit, as from the tray.
const QUIT: &str = "--quit";

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Getting here means no other copy is running.
    if std::env::args().any(|a| a == QUIT) {
        std::process::exit(0);
    }
    let dir = win::data_dir()?;
    let covers = dir.join("covers");
    std::fs::create_dir_all(&covers)?;
    let file = dir.join("pugplay.db");
    // One copy of the database as it was before this app first touched it.
    let backup = dir.join("pugplay-before-app.db");
    if file.is_file() && !backup.exists() {
        Db::backup(&file, &backup)?;
    }
    let new = !file.exists();
    let db = Db::open(&file)?;
    if new {
        db.set_setting(commands::WELCOME, "1")?;
    }
    app.manage(presence::Presence::start(file.clone(), presence::is_on(&db)));
    app.manage(Store { db: Mutex::new(db), covers, finding: Mutex::new(()) });
    visible::start(app.handle().clone());
    app.manage(sizes::Sizes::start(app.handle().clone(), file.clone()));
    app.manage(news::News::start(app.handle().clone(), file.clone()));
    update::start(file.clone());
    app.manage(tracking::Tracking::start(app.handle().clone(), file));
    plugins::start(app.handle(), &dir);

    // Autostart used to run the command-line tracker.
    if win::autostart_command().is_some_and(|c| c.contains("track --hidden")) {
        let _ = commands::set_autostart(true);
    }

    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("tray")
        .tooltip("PugPlay")
        .menu(&Menu::with_items(app, &[&open, &quit_item])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    if !std::env::args().any(|a| a == "--tray") {
        show(app.handle());
    }
    Ok(())
}

fn main() {
    let context = tauri::generate_context!();
    win::set_name(&context.package_info().name);
    tauri::Builder::default()
        // Opening PugPlay again brings up the copy that's already running.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| if args.iter().any(|a| a == QUIT) { quit(app) } else { show(app) }))
        .plugin(tauri_plugin_dialog::init())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::library,
            commands::play,
            commands::roblox_games,
            commands::delete_roblox_game,
            commands::minecraft_launchers,
            commands::set_minecraft_launcher,
            commands::add_game,
            commands::set_ignored,
            commands::set_favorite,
            commands::groups,
            commands::add_group,
            commands::rename_group,
            commands::delete_group,
            commands::restore_group,
            commands::set_in_group,
            commands::order_groups,
            commands::ignored,
            commands::open_folder,
            commands::set_cover,
            commands::clear_cover,
            commands::find_covers,
            commands::refresh_cover,
            commands::cover_options,
            commands::cover_thumb,
            commands::choose_cover,
            commands::has_key,
            commands::set_key,
            commands::open_key_page,
            commands::autostart,
            commands::set_autostart,
            commands::welcome,
            commands::welcomed,
            news::news,
            news::refresh_news,
            news::want_news,
            news::see_news,
            news::open_news,
            plugins::plugins,
            plugins::turn_plugin,
            plugins::call_plugin,
            presence::discord_roblox,
            presence::set_discord_roblox,
            sizes::refresh_size,
            sizes::choose_folder,
            sizes::storage,
            sizes::open_place,
            tracking::rescan,
            tracking::status,
            update::versions,
            update::open_releases,
            visible::visible,
        ])
        .build(context)
        .expect("PugPlay could not start")
        .run(|_, e| {
            // No code means the last window closed, which only sends us to the tray.
            if let RunEvent::ExitRequested { code: None, api, .. } = e {
                api.prevent_exit();
            }
        });
}
