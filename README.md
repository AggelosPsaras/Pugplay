# PugPlay

Finds the games installed by every launcher on a Windows PC and tracks playtime across all of them in one place.

## Usage

Run `pugplay.exe` to list your games and start tracking. From a terminal:

| Command | What it does |
| --- | --- |
| `pugplay scan` | List detected games |
| `pugplay track` | Track playtime |
| `pugplay stats [days\|all]` | Show playtime, 7 days by default |
| `pugplay play <name>` | Start a game |
| `pugplay add <name> <exe>` | Add a game the scan missed |
| `pugplay ignore <name>` | Leave a game out (`unignore` to undo) |
| `pugplay autostart on\|off` | Track in the background from sign-in |

## Supported launchers

| Launcher | Detection | Direct launch |
| --- | --- | --- |
| Steam, Epic, Ubisoft Connect, Riot | Each game | Yes |
| HoYoPlay | Each game | Opens the game's page in HoYoPlay |
| Modrinth, CurseForge | Each Minecraft instance | No |
| Roblox | Roblox as a whole | Opens Roblox |
| Google Play Games | All games together | Opens Google Play Games |

Games started through the Paradox Launcher are tracked by the store they were installed from. Add standalone ones with `pugplay add`.

## How tracking works

Every five seconds PugPlay checks which programs are running and matches them to installed games.

- **Played** is time with the game in front and recent input. Stretches of 10 minutes or more without input are left out.
- **Open** is all the time the game was running.
- Sessions under a minute are dropped.
- Keyboard, mouse and Xbox-compatible controllers count as input. PlayStation controllers count only through a tool that emulates an Xbox controller, such as Steam Input.

PugPlay reads program paths, plus the command line of Java programs to tell Minecraft instances apart. It does not read or change game memory. Data stays in `%LOCALAPPDATA%\PugPlay\pugplay.db`.

## Building

Install [Rust](https://rustup.rs), then run `cargo build --release`. Run the tests with `cargo test`.

## Code

| File | Purpose |
| --- | --- |
| `src/scan.rs` | Finds games for each launcher |
| `src/matcher.rs` | Matches running programs to games |
| `src/tracker.rs` | Turns snapshots into sessions |
| `src/db.rs` | SQLite storage and statistics |
| `src/win.rs` | Windows API calls |
