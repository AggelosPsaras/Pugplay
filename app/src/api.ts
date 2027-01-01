import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Folders } from "./drives";
import type { Group } from "./groups";
import type { News } from "./news";
import type { Plugin } from "./plugins";

export type Game = {
  id: string;
  name: string;
  store: string;
  played: number;
  lastPlayed: number;
  direct: boolean;
  launcher: string;
  hasFolder: boolean;
  cover: string | null;
  banner: string | null;
  hero: string | null;
  logo: string | null;
  customCover: boolean;
  favorite: boolean;
  size: number | null;
  sizeState: "known" | "calculating" | "unknown" | "ask";
};

export const isMinecraft = (g: Game) => g.id === "minecraft:game";

export const isRoblox = (g: Game) => g.id === "roblox:player";

/** One game inside Roblox. `name` is null until it could be looked up. */
export type RobloxGame = { id: number; name: string | null; icon: string | null; played: number; lastPlayed: number };

/** `used` is by games. */
export type Drive = { name: string; label: string; total: number; free: number; used: number };

/** `since` is when the session timer counts from, in Unix seconds. */
export type Running = { id: string; since: number };

export type Status = { tracking: boolean; playing: Running[]; client: string[]; error: string | null } & Scan;
/** `lastScan` is in Unix seconds. `scanWaiting` means one is due, but a game is running. */
export type Scan = { scanning: boolean; scanWaiting: boolean; lastScan: number | null };
export type Ignored = [id: string, name: string, store: string];

export const api = {
  library: () => invoke<Game[]>("library"),
  robloxGames: () => invoke<RobloxGame[]>("roblox_games"),
  deleteRobloxGame: (id: number) => invoke<void>("delete_roblox_game", { id }),
  rescan: () => invoke<void>("rescan"),
  play: (id: string) => invoke<{ launcher: string | null; choose: boolean }>("play", { id }),
  minecraftLaunchers: () => invoke<[installed: [key: string, name: string][], current: string | null]>("minecraft_launchers"),
  setMinecraftLauncher: (key: string) => invoke<string>("set_minecraft_launcher", { key }),
  addGame: (name: string, exe: string) => invoke<[id: string, askFolder: boolean]>("add_game", { name, exe }),
  setIgnored: (id: string, ignored: boolean) => invoke<void>("set_ignored", { id, ignored }),
  ignored: () => invoke<Ignored[]>("ignored"),
  openFolder: (id: string) => invoke<void>("open_folder", { id }),
  setCover: (id: string, file: string) => invoke<void>("set_cover", { id, file }),
  clearCover: (id: string) => invoke<void>("clear_cover", { id }),
  setFavorite: (id: string, on: boolean) => invoke<void>("set_favorite", { id, on }),
  news: () => invoke<News>("news"),
  /** Runs in the background; "news" tells when something changed. */
  refreshNews: () => invoke<void>("refresh_news"),
  wantNews: (id: string) => invoke<void>("want_news", { id }),
  seeNews: (game: string, key: string) => invoke<void>("see_news", { game, key }),
  openNews: (game: string, key: string) => invoke<void>("open_news", { game, key }),
  groups: () => invoke<Group[]>("groups"),
  addGroup: (name: string, games: string[]) => invoke<number>("add_group", { name, games }),
  renameGroup: (id: number, name: string) => invoke<void>("rename_group", { id, name }),
  deleteGroup: (id: number) => invoke<void>("delete_group", { id }),
  /** `order` is the whole row, with this group in its old place. */
  restoreGroup: (group: Group, order: number[]) => invoke<void>("restore_group", { group, order }),
  setInGroup: (id: number, games: string[], on: boolean) => invoke<void>("set_in_group", { id, games, on }),
  orderGroups: (order: number[]) => invoke<void>("order_groups", { order }),
  refreshSize: (id: string) => invoke<void>("refresh_size", { id }),
  chooseFolder: (id: string, folder: string) => invoke<void>("choose_folder", { id, folder }),
  storage: () => invoke<[total: number, drives: Drive[], folders: Folders]>("storage"),
  /** Opens one of the folders `storage` gave for a game. */
  openPlace: (id: string, folder: string) => invoke<void>("open_place", { id, folder }),
  findCovers: (quiet: boolean) => invoke<void>("find_covers", { quiet }),
  refreshCover: (id: string) => invoke<boolean>("refresh_cover", { id }),
  coverOptions: (id: string) => invoke<[url: string, thumb: string][] | null>("cover_options", { id }),
  coverThumb: (url: string) => invoke<ArrayBuffer>("cover_thumb", { url }),
  chooseCover: (id: string, url: string) => invoke<void>("choose_cover", { id, url }),
  hasKey: () => invoke<boolean>("has_key"),
  setKey: (key: string) => invoke<void>("set_key", { key }),
  openKeyPage: () => invoke<void>("open_key_page"),
  autostart: () => invoke<boolean>("autostart"),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  welcome: () => invoke<boolean>("welcome"),
  welcomed: () => invoke<void>("welcomed"),
  discordRoblox: () => invoke<boolean>("discord_roblox"),
  setDiscordRoblox: (on: boolean) => invoke<void>("set_discord_roblox", { on }),
  versions: () => invoke<[current: string, newer: string | null]>("versions"),
  openReleases: () => invoke<void>("open_releases"),
  plugins: () => invoke<Plugin[]>("plugins"),
  turnPlugin: (id: string, on: boolean) => invoke<void>("turn_plugin", { id, on }),
  /** Asks the part of a plugin that runs outside its page. */
  callPlugin: <T>(id: string, name: string, args: unknown) => invoke<T>("call_plugin", { id, name, args }),
  visible: () => invoke<boolean>("visible"),
  status: () => invoke<Status>("status"),
};

export const coverUrl = (file: string) => convertFileSrc(file);

/** Three digits, cut off and not rounded, so it reads the same as in Windows. */
export function bytes(n: number): string {
  const units = ["bytes", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  const digits = i === 0 || n >= 100 ? 0 : n >= 10 ? 1 : 2;
  return `${(Math.floor(n * 10 ** digits) / 10 ** digits).toFixed(digits)} ${units[i]}`;
}

export const sizeText = (g: Game) =>
  g.size !== null ? bytes(g.size) : g.sizeState === "calculating" ? "Calculating..." : "Unknown";

export { ago, duration } from "./time";

/** Text without accents or symbols, so "nino kuni" and "yugioh" find their games. */
export const plain = (s: string) =>
  s.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
