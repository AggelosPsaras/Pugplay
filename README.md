<img src="logo/pugplay-pug.svg" alt="" width="128">

# PugPlay

PugPlay is a game launcher and playtime tracker for Windows. It finds the games installed by your different launchers, shows them in one library, and records how long you play each one.

It has a desktop app and a command-line version that share the same data.

## Screenshots

![The library, with recent games in the banner](docs/library.png)

| Game page | Storage |
| --- | --- |
| ![A game's page with its playtime and size](docs/game.png) | ![The Storage page with the biggest games](docs/storage.png) |

## Features

- One library for games from Steam, Epic Games, Ubisoft Connect, Riot Games, HoYoPlay, Minecraft and Roblox
- Automatic playtime tracking, including from the system tray
- Playtime for each Roblox game, on Roblox's page
- Separate totals for time actually played and time the game was open
- A banner with the running game and a session timer, or your recent games
- Your own groups of games, filled by dragging covers onto them
- Favorites, search, sorting, a launcher filter and adjustable cover size
- Cover art from your Steam files and, optionally, SteamGridDB, or your own pictures
- A Storage page with the space each game uses and the free space on each drive

## Supported launchers

| Launcher | What is detected | What Play does |
| --- | --- | --- |
| Steam, Epic Games, Ubisoft Connect, Riot Games | Each installed game | Starts the game through its launcher |
| HoYoPlay | Each installed game | Opens the game's page in HoYoPlay |
| Minecraft | Java and Bedrock, as one game | Opens the Minecraft launcher you choose |
| Roblox | Roblox as a whole | Opens Roblox |
| None | Pokémon TCG Live | Starts the game |

Minecraft appears when the Minecraft Launcher, Modrinth App, CurseForge or Prism Launcher is installed. Games the scan misses can be added with `pugplay add`.

PugPlay looks for installed games when it starts, when you open its window and after you play, with a check every hour as a backup. It never does so while a game is running.

## Installation

There is no ready-made download yet, so PugPlay has to be built from source. It is developed and tested on Windows 11.

### Requirements

- [Rust](https://rustup.rs)
- Visual Studio C++ Build Tools
- [Node.js](https://nodejs.org) 24 or newer
- Microsoft Edge WebView2 Runtime, which is included in Windows 11

### Build

```powershell
git clone https://github.com/AggelosPsaras/Pugplay.git
cd Pugplay

# Command-line version
cargo build --release

# Desktop app
cd app
npm install
npx tauri build --no-bundle
```

Both programs are created in `target\release`: `pugplay-app.exe` is the desktop app and `pugplay.exe` is the command-line version. Keep them in the same folder.

### Update

After changing the code, run this in the project root:

```powershell
.\update.ps1
```

It closes PugPlay, which saves the current session, builds both programs and starts PugPlay again. If the build fails, it shows the error and starts the old version. It does nothing while a game is running.

### Development

| Task | Command | Folder |
| --- | --- | --- |
| Run the app with live reload | `npx tauri dev` | `app` |
| Test the core | `cargo test` | project root |
| Test the interface | `npm test` | `app` |

## Usage

### Desktop app

Open `pugplay-app.exe`. Click a game to open its page, or right-click it for more options, such as adding it to a group or to Favorites, choosing a cover or ignoring it. Closing the window keeps PugPlay tracking in the system tray. To stop it, choose Quit in the tray menu or run `pugplay-app.exe --quit`.

To make a group, click the + above the covers and type a name. Then drag covers onto it, or use Add to group in a game's right-click menu. A game can be in several groups. Hold Ctrl and click to select several games at once, or press Ctrl+Space on the keyboard. Right-click a group to rename, move or delete it, or drag it to another place. Deleting a group never removes its games, and can be undone. The funnel beside Sort by shows only the launchers you choose.

To download missing cover art, create a free [SteamGridDB](https://www.steamgriddb.com) API key and add it under Advanced in Settings. PugPlay never replaces a cover you chose yourself.

### Command line

| Command | What it does |
| --- | --- |
| `pugplay` | List your games, then start tracking |
| `pugplay scan` | List detected games |
| `pugplay track` | Track playtime |
| `pugplay running` | Show which games are running |
| `pugplay stats [days\|all]` | Show playtime, for the last 7 days by default |
| `pugplay play <name>` | Start a game |
| `pugplay add <name> <exe>` | Add a game the scan missed |
| `pugplay ignore <name>` | Leave a game out; `unignore` brings it back |
| `pugplay autostart on\|off` | Start tracking when you sign in to Windows |

Only one copy tracks at a time. If the command-line version is tracking, the app waits and takes over when it stops.

## How tracking works

Every five seconds, PugPlay checks which programs are running and matches them to your installed games.

- **Played** is time with the game in front and recent input. Stretches of 10 minutes or more without input are left out.
- **Open** is all the time the game was running.
- Sessions shorter than a minute are dropped.
- Keyboard, mouse and Xbox-compatible controllers count as input. PlayStation controllers count only through a tool that emulates an Xbox controller, such as Steam Input.
- Playtime that Steam had already recorded is added to a game's total.

Some games have their own rules:

- **League of Legends** counts only during a match, not while the client is open. Each match is its own session. Reconnecting within two minutes continues the same session, without counting the time away.
- **Minecraft** counts only while the game itself is running, not its launcher.
- **Roblox** counts only while its window is in use, not while it waits in the tray. It is one game in the library, and its page lists the time in each Roblox game. Time in the Roblox menu counts only toward the total, as does time from before PugPlay counted games separately. Deleting a game from the list removes its hours, name and icon, but doesn't change the total. If you play it again, it starts from zero.

## Privacy

- PugPlay has no account, analytics or telemetry. Your library and playtime stay on your PC, in `%LOCALAPPDATA%\PugPlay`.
- It does not read or change game memory, inject code, draw over games or simulate input.
- To recognise games, it reads the names and paths of running programs. For Java programs, it also checks whether the command line belongs to Minecraft. That line can contain a login token, so it is never saved or logged.
- To detect whether you are playing, it checks how long ago the last input was, not what you typed.
- Measuring disk space only lists files and their sizes. It never changes or deletes game files.
- While Roblox is open, PugPlay reads new lines of Roblox's own log to see which game you join or leave. It saves the game's public ID, name and icon, how long you played it and when you last did. Server IDs, IP addresses, private server details and the log itself are never shown, saved or sent. If you ignore Roblox and leave the Discord setting off, its log is not read.
- PugPlay itself goes online only for these things:
  - **Cover art**, if you add a SteamGridDB key. It then sends SteamGridDB your key and the name or Steam app ID of the games it looks up. The key is stored in Windows Credential Manager.
  - **Names and icons of Roblox games** you play. Roblox is sent the game's public ID, without your account or any cookie, and the icon is downloaded from Roblox's image server. This happens about once a week per game, or sooner if something was missing, and is the only time PugPlay goes online by itself while a game is running.
  - **Show my Roblox game on Discord**, which is off unless you turn it on in Settings. Discord, through its app on your PC, is sent the game's name, the address of its icon, the text "Roblox via PugPlay" and the time you joined. Who can see that depends on your Discord settings. There is no Join button.

## Project structure

| Path | Purpose |
| --- | --- |
| `src` | Core library and command-line version, in Rust |
| `app/src-tauri` | Desktop app: window, tray and commands, using Tauri |
| `app/src` | Interface, in React and TypeScript |
| `logo` | The logo in each size, and the Windows icon |
| `tests`, `app/tests` | Tests |

## License

PugPlay is available under the [MIT License](LICENSE).

## Disclaimer

PugPlay is an independent project. It is not affiliated with, endorsed by or sponsored by Valve, Epic Games, Ubisoft, Riot Games, HoYoverse, Mojang, Microsoft, Roblox, SteamGridDB or any other company mentioned here. All product names, logos and trademarks belong to their respective owners.
