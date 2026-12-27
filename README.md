# PugPlay

Finds the games installed by every launcher on a Windows PC and tracks playtime across all of them in one place.

## Desktop app

`pugplay-app.exe` shows your library and tracks while it runs. Closing the window leaves it tracking in the system tray; use Quit in the tray menu to stop it. Click a game to open its page, then press Play. The top of the library shows the running game with a session timer, or the last one you played with a Play button; its art also tints the page. It takes turns with your other recent games, unless you click one or turn that off in Settings. Hover over a cover for its details, or right-click it to add it to Favorites. Show names is in Settings. The timer and animations stop while the window is hidden, and animations stay off if Windows has them off. Right-click a game to ignore it, refresh or choose its cover, or open its folder. A cover you choose is never replaced.

Covers, large art and logos come from Steam's files on your PC. For everything else, add a free [SteamGridDB](https://www.steamgriddb.com) API key under Advanced in Settings. It is kept in Windows Credential Manager, and only game names are sent. Pictures are saved in `%LOCALAPPDATA%\PugPlay\covers`.

Only one copy tracks at a time. If the command-line version is tracking, the app waits and takes over when it stops.

## Command line

`pugplay.exe` uses the same database. Run it alone to list your games and start tracking, or use:

| Command | What it does |
| --- | --- |
| `pugplay scan` | List detected games |
| `pugplay track` | Track playtime |
| `pugplay stats [days\|all]` | Show playtime, 7 days by default |
| `pugplay play <name>` | Start a game |
| `pugplay add <name> <exe>` | Add a game the scan missed |
| `pugplay ignore <name>` | Leave a game out (`unignore` to undo) |
| `pugplay autostart on\|off` | Start the app in the tray at sign-in, or the background tracker if the app is not next to `pugplay.exe` |

## Supported launchers

| Launcher | Detection | Direct launch |
| --- | --- | --- |
| Steam, Epic, Ubisoft Connect, Riot | Each game | Yes |
| HoYoPlay | Each game | Opens the game's page in HoYoPlay |
| Minecraft | Java from any launcher, and Bedrock, as one game | Opens the launcher you choose |
| Roblox | Roblox as a whole | Opens Roblox |

Games started through the Paradox Launcher are tracked by the store they were installed from. Add standalone ones with `pugplay add`.

Minecraft appears when the Minecraft Launcher, Modrinth App, CurseForge or Prism Launcher is installed. The first time you open it, PugPlay asks which one to use.

## Disk space

A game shows the size from Steam's or Epic's own records at once, then a count of the files in its folder, which also includes what the game downloaded by itself. Counting runs at low priority, never while a game is running, and only lists folders. It is repeated after an update, weekly, or with Refresh size. Links to other folders are not followed. The Storage page shows the total, free space per drive and the biggest games.

Minecraft's size is the data folders of its installed launchers, including worlds and modpacks.

## How tracking works

Every five seconds PugPlay checks which programs are running and matches them to installed games.

- **Played** is time with the game in front and recent input. Stretches of 10 minutes or more without input are left out.
- **Open** is all the time the game was running.
- Sessions under a minute are dropped.
- League of Legends counts only during a match. While only its client is open, it shows "Client open" and can't be opened again. Each match is a session. If the game closes and opens again within 2 minutes, that is treated as a reconnect and continues the session; the time in between is not counted.
- Keyboard, mouse and Xbox-compatible controllers count as input. PlayStation controllers count only through a tool that emulates an Xbox controller, such as Steam Input.

PugPlay reads program paths. For Java programs it also checks whether the command line is Minecraft's, and keeps only the yes or no, because that line can hold a login token. Time in a Minecraft launcher doesn't count. PugPlay does not read or change game memory. Data stays in `%LOCALAPPDATA%\PugPlay\pugplay.db`.

## Building

Install [Rust](https://rustup.rs), the Visual Studio C++ Build Tools and [Node.js](https://nodejs.org).

- App: in `app`, run `npm install` once, then `npx tauri build --no-bundle`. For development, use `npx tauri dev`.
- Command line: `cargo build --release`
- Tests: `cargo test`, and `npm test` in `app`

Both programs end up in `target/release`.

## Code

| File | Purpose |
| --- | --- |
| `src/scan.rs` | Finds games for each launcher |
| `src/matcher.rs` | Matches running programs to games |
| `src/tracker.rs` | Turns snapshots into sessions |
| `src/runner.rs` | The tracking loop, shared by both programs |
| `src/minecraft.rs` | Recognises Minecraft and its launchers |
| `src/launchers.rs` | Starts games or opens their launcher |
| `src/covers.rs` | Finds cover art, through a `CoverProvider` |
| `src/size.rs` | Works out how much space games use |
| `src/db.rs` | SQLite storage and statistics |
| `src/win.rs` | Windows API calls |
| `app/src-tauri` | The app: window, tray and commands |
| `app/src` | The interface, in React |
