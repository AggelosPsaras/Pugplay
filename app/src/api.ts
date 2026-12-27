import { convertFileSrc, invoke } from "@tauri-apps/api/core";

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
  customCover: boolean;
  size: number | null;
  sizeState: "known" | "calculating" | "unknown" | "ask";
};

export const isMinecraft = (g: Game) => g.id === "minecraft:game";

export type Drive = { name: string; label: string; total: number; free: number };

/** `since` is when the session timer counts from, in Unix seconds. */
export type Running = { id: string; since: number };

export type Status = { tracking: boolean; playing: Running[]; client: string[]; error: string | null };
export type Ignored = [id: string, name: string, store: string];

export const api = {
  library: () => invoke<Game[]>("library"),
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
  refreshSize: (id: string) => invoke<void>("refresh_size", { id }),
  chooseFolder: (id: string, folder: string) => invoke<void>("choose_folder", { id, folder }),
  storage: () => invoke<[total: number, drives: Drive[]]>("storage"),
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

export function duration(secs: number): string {
  const m = Math.floor(secs / 60);
  if (m < 1) return "None recorded";
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return h < 10 && m % 60 ? `${h} h ${m % 60} min` : `${h.toLocaleString()} h`;
}

export function ago(unix: number): string {
  if (!unix) return "";
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const then = new Date(unix * 1000);
  const days = Math.round((day(new Date()) - day(then)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 30) return `${days} days ago`;
  return then.toLocaleDateString(undefined, { month: "short", year: "numeric" });
}

/** Text without accents or symbols, so "nino kuni" and "yugioh" find their games. */
export const plain = (s: string) =>
  s.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
