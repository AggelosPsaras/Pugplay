import type { Game } from "./api";

/** `date` is in Unix seconds. */
export type NewsItem = {
  game: string;
  key: string;
  title: string;
  date: number;
  source: string;
  excerpt: string;
  patch: boolean;
  seen: boolean;
};

export type News = {
  /** Newest first. */
  items: NewsItem[];
  /** `ok` is when a game's news was last updated, or 0. */
  checks: { game: string; ok: number; error: string | null }[];
  /** Games that have a source for news. */
  covered: string[];
  refreshing: boolean;
  /** News is due, but a game is running. */
  waiting: boolean;
};

/** News of these games, newest first. */
export function feed(news: News, games: Game[], patches: boolean): NewsItem[] {
  const ids = new Set(games.map((g) => g.id));
  return news.items.filter((i) => ids.has(i.game) && (!patches || i.patch));
}

/** Games with a patch that wasn't seen yet. */
export const unreadPatches = (news: News | null) =>
  new Set(news?.items.filter((i) => i.patch && !i.seen).map((i) => i.game));

/** The same rule as `see_news`: a patch that was seen counts for everything older of its game. */
export function afterSeeing(news: News, game: string, key: string): News {
  const it = news.items.find((i) => i.game === game && i.key === key);
  if (!it) return news;
  const now = (i: NewsItem) => i.game === game && (i.key === key || (it.patch && i.date <= it.date));
  return { ...news, items: news.items.map((i) => (!i.seen && now(i) ? { ...i, seen: true } : i)) };
}

/** The latest few of a game. A patch that wasn't seen is always one of them. */
export function latest(news: News, game: string, count = 3): NewsItem[] {
  const all = news.items.filter((i) => i.game === game);
  const top = all.slice(0, count);
  const patch = all.find((i) => i.patch && !i.seen);
  return !patch || top.includes(patch) ? top : [...top.slice(0, count - 1), patch];
}
