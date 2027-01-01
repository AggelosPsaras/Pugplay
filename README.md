<img src="logo/pugplay-pug.svg" alt="" width="128">

# PugPlay

PugPlay is a game launcher and playtime tracker for Windows. It finds the games installed by your different launchers, shows them in one library, and records how long you play each one.

It has a desktop app and a command-line version that share the same data.

## Screenshots

![The library, with recent games in the banner](docs/library.png)

| Game page | Storage |
| --- | --- |
| ![A game's page with its playtime and size](docs/game.png) | ![The Storage page with the games on one drive](docs/storage.png) |

## Features

- One library for games from Steam, Epic Games, Ubisoft Connect, Riot Games, HoYoPlay, Minecraft and Roblox
- Automatic playtime tracking, including from the system tray
- Playtime for each Roblox game, on Roblox's page
- Separate totals for time actually played and time the game was open
- A banner with the running game and a session timer, or your recent games
- Your own groups of games, filled by dragging covers onto them
- Favorites, search, sorting, a launcher filter and adjustable cover size
- Cover art from your Steam files and, optionally, SteamGridDB, or your own pictures
- A News page with the latest patch notes and news for your favorite Steam and Riot games, and a dot on a cover when there is a new patch
- A Storage page with the space each game uses, its folder and the free space on each drive. Click a drive to see only its games
- Optional plugins that come with PugPlay, off until you turn them on

## Supported launchers

| Launcher | What is detected | What Play does |
| --- | --- | --- |
| Steam, Epic Games, Ubisoft Connect, Riot Games | Each installed game | Starts the game through its launcher |
| Minecraft | Java and Bedrock, as one game | Opens the Minecraft launcher you choose |
| Roblox | Roblox as a whole | Opens Roblox |

Minecraft appears when the Minecraft Launcher, Modrinth App, CurseForge or Prism Launcher is installed. Games the scan misses can be added with `pugplay add`.

PugPlay looks for installed games when it starts, when you open its window and after you play, with a check every hour as a backup. It never does so while a game is running.

## Installation

PugPlay is developed and tested on Windows 11, 64-bit. It was tested on a second Windows PC as well.

1. Download the newest installer, whose name ends in `_x64-setup.exe`, from the [releases page](https://github.com/AggelosPsaras/Pugplay/releases), under Assets, and open it. It isn't signed, so Windows may say that it protected your PC. If you trust it, choose **More info**, then **Run anyway**.
2. Follow the steps. PugPlay is installed for you only, in `%LOCALAPPDATA%\Programs\PugPlay`, and needs no administrator rights. If WebView2, which is part of Windows 11, is missing, it is downloaded from Microsoft.
3. On the last page, choose whether you want a desktop shortcut. PugPlay is always in the Start menu.
4. The first time, PugPlay explains itself, asks whether to start with Windows and shows how to get a key for missing covers. You can skip that.

To check that your download is complete and unchanged, compare its SHA-256 with the one on the releases page:

```powershell
Get-FileHash .\PugPlay_*_x64-setup.exe
```

**New version:** from 0.3.0 on, Settings tells you when there is one. Open the newer installer, without uninstalling first. It closes PugPlay, which saves the current session, and keeps your playtime, settings and covers.

**Uninstall:** in Windows Settings, open Apps, then Installed apps, and choose PugPlay. This removes the app and its autostart entry. Your playtime, settings and covers are kept unless you tick **Also delete my playtime, settings and covers**.

The installer contains the desktop app. The command-line version has to be built from source.

## Building from source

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

# Desktop app and its installer
.\installer.ps1
```

`installer.ps1` shows where the installer is, its size and its SHA-256. It also makes sure that no folder names from your PC end up inside. The command-line version is `target\release\pugplay.exe`.

### Update

After changing the code, run this in the project root:

```powershell
.\update.ps1
```

It builds both programs, closes PugPlay, which saves the current session, installs the new version over the old one and starts it. If the build fails, it shows the error and the installed version stays. It installs nothing while a game is running.

### Development

| Task | Command | Folder |
| --- | --- | --- |
| Run the app with live reload | `npx tauri dev` | `app` |
| Test the core | `cargo test` | project root |
| Test the interface | `npm test` | `app` |

## Usage

### Desktop app

Open PugPlay from the Start menu. Click a game to open its page, or right-click it for more options, such as adding it to a group or to Favorites, choosing a cover or ignoring it. Closing the window keeps PugPlay tracking in the system tray. To stop it, choose Quit in the tray menu or run `pugplay-app.exe --quit`.

To make a group, click the + above the covers and type a name. Then drag covers onto it, or use Add to group in a game's right-click menu. A game can be in several groups. Hold Ctrl and click to select several games at once, or press Ctrl+Space on the keyboard. Right-click a group to rename, move or delete it, or drag it to another place. Deleting a group never removes its games, and can be undone. The funnel beside Sort by shows only the launchers you choose.

The News page shows patch notes and news for your favorite Steam and Riot games, newest first, for all of them or one, and only patches if you like. Click an item to open it in your browser. A game's own page has its latest few items. A dot on a favorite's cover means there is a patch you haven't seen, and goes away once you have. Riot games have patch notes only. For Steam games, PugPlay goes by the developer's label and the title, so it can sometimes mistake what is a patch.

The Plugins page lists the optional features that come with PugPlay and turns each one on or off. A plugin that is on has its own page at the top of the window. If one fails, it is switched off and the Plugins page shows why, while the rest of PugPlay goes on.

To download missing cover art, create a free [SteamGridDB](https://www.steamgriddb.com) API key and add it in Settings, which lists the steps. PugPlay also offers this the first time you open it. PugPlay never replaces a cover you chose yourself.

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

## Plugins

A plugin is built into PugPlay and runs code on your PC with the same rights as PugPlay. PugPlay never downloads or installs plugins, and a plugin that is off does nothing.

| Plugin | What it does |
| --- | --- |
| PugSkins | Shows the League of Legends skins and chromas you own, lets you choose a preferred one for each champion, and saves your choices to League as the last used skins. |

Open League and log in once while PugSkins is on. PugSkins then reads your champions, skins and chromas, and the pictures for them, from the League client on your own PC and keeps them in its folder. You can look at them and choose skins while League is closed. Each time you open League, PugSkins checks for changes and adds only what is new. It waits with that while you're in a game.

Choices are kept for each League account, and nothing in League changes until you press Save to League. For that, League has to be open, and you can't be in a queue, in champion select or in a game.

Before every save, PugSkins backs up League's champion select settings. It changes only the skins in the list of changes, and reads them back to check. Restore puts the skins from a backup back. The first backup and the newest 29 are kept for each account. If League has another skin than the one you saved, for example because you picked it in champion select, PugSkins tells you.

Saved skins were tested in the Practice Tool. Whether League also uses them in Arena, with Bravery, hasn't been tested yet.

It uses a part of the League client that Riot doesn't officially support for other programs, so an update of League can break it. It doesn't read or change the game, its files or its memory.

It isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

To add your own, put a folder in `app/plugins`, add it to the list in `app/src-tauri/src/plugins.rs` and build PugPlay. The folder holds:

- `plugin.json` with `id` (the folder's name), `name`, `version`, `description`, `icon`, `entry` and `minPugplay`
- the icon, as SVG or PNG
- the page that `entry` names, a React component in a `.tsx` file
- `mod.rs`, with a type that implements `Plugin` from `src/plugins.rs`: what to do when it starts and stops, and what its page can ask for

A plugin keeps its settings and data in its own folder in `%LOCALAPPDATA%\PugPlay\plugins`. Errors and panics in a plugin are caught, but it runs inside PugPlay, so a crash of the whole program is not.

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

- PugPlay has no account, analytics or telemetry. Your library and playtime stay on your PC, in `%LOCALAPPDATA%\PugPlay`. Uninstalling keeps them unless you ask to delete them.
- It does not read or change game memory, inject code, draw over games or simulate input.
- To recognise games, it reads the names and paths of running programs. For Java programs, it also checks whether the command line belongs to Minecraft. That line can contain a login token, so it is never saved or logged.
- To detect whether you are playing, it checks how long ago the last input was, not what you typed.
- Measuring disk space only lists files and their sizes. It never changes or deletes game files.
- While Roblox is open, PugPlay reads new lines of Roblox's own log to see which game you join or leave. It saves the game's public ID, name and icon, how long you played it and when you last did. Server IDs, IP addresses, private server details and the log itself are never shown, saved or sent. If you ignore Roblox and leave the Discord setting off, its log is not read.
- PugSkins, if you turn it on, asks only the League client on your PC, at 127.0.0.1: once each time you open League, and while its page is open. The password that needs is read from League's lockfile each time, and is never saved, shown or logged. Your champions, skins, their pictures, your choices, the backups and League's number for your account are saved on your PC, and nothing is sent anywhere else.
- PugPlay itself goes online only for these things:
  - **News** for your favorite games, and for a game whose page you open. Steam is sent the game's public app ID, and Riot's websites are asked for their public patch notes page. No account, cookie, playtime or library is sent. This happens at most every four hours per game, or when you press Refresh, and never while a game is running. The latest items are saved on your PC, as the source provides them and without any guarantee. Clicking one opens it in your browser.
  - **Cover art**, if you add a SteamGridDB key. It then sends SteamGridDB your key and the name or Steam app ID of the games it looks up. The key is stored in Windows Credential Manager.
  - **New versions.** About once a day, and never while a game is running, GitHub is asked for the public list of PugPlay's releases. Nothing about you, your PC or your version is sent. If there is a newer one, Settings says so. Nothing is downloaded or installed by itself.
  - **Names and icons of Roblox games** you play. Roblox is sent the game's public ID, without your account or any cookie, and the icon is downloaded from Roblox's image server. This happens about once a week per game, or sooner if something was missing, and is the only time PugPlay goes online by itself while a game is running.
  - **Show my Roblox game on Discord**, which is off unless you turn it on in Settings. Discord, through its app on your PC, is sent the game's name, the address of its icon, the text "Roblox via PugPlay" and the time you joined. Who can see that depends on your Discord settings. There is no Join button.

## Project structure

| Path | Purpose |
| --- | --- |
| `src` | Core library and command-line version, in Rust |
| `app/src-tauri` | Desktop app: window, tray and commands, using Tauri |
| `app/src` | Interface, in React and TypeScript |
| `app/plugins` | Plugins, each in its own folder |
| `app/src-tauri/nsis` | What the installer does and says |
| `logo` | The logo in each size, and the Windows icon |
| `tests`, `app/tests` | Tests |

## License

PugPlay is available under the [MIT License](LICENSE).

## Disclaimer

PugPlay is an independent project. It is not affiliated with, endorsed by or sponsored by Valve, Epic Games, Ubisoft, Riot Games, HoYoverse, Mojang, Microsoft, Roblox, SteamGridDB or any other company mentioned here. All product names, logos and trademarks belong to their respective owners.
