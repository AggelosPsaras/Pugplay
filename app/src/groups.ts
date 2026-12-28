import type { Game } from "./api";

export type Group = { id: number; name: string; games: string[] };
/** What is chosen above the grid. A number is a group. */
export type Tab = "all" | "favorites" | number;

export const savedTab = (saved: string | null): Tab =>
  saved === "favorites" ? saved : saved && /^\d+$/.test(saved) ? Number(saved) : "all";

/** The remembered tab, or All while it isn't there, such as an empty Favorites. */
export function openTab(tab: Tab, groups: Group[], games: Game[]): Tab {
  if (tab === "favorites") return games.some((g) => g.favorite) ? tab : "all";
  return groups.some((g) => g.id === tab) ? tab : "all";
}

/** The games behind a tab. */
export function inTab(tab: Tab, groups: Group[], games: Game[]): Game[] {
  if (tab === "all") return games;
  if (tab === "favorites") return games.filter((g) => g.favorite);
  const ids = new Set(groups.find((g) => g.id === tab)?.games);
  return games.filter((g) => ids.has(g.id));
}

/** Whether a group has all of these games, or only some. */
export function checked(group: Group, ids: string[]): boolean | "mixed" {
  const n = ids.filter((id) => group.games.includes(id)).length;
  return n === ids.length ? true : n ? "mixed" : false;
}

/** Moves one group next to another. */
export function moved(order: number[], id: number, target: number, after: boolean): number[] {
  if (id === target) return order;
  const rest = order.filter((o) => o !== id);
  rest.splice(rest.indexOf(target) + (after ? 1 : 0), 0, id);
  return rest;
}

/**
 * Which groups fit on one line, as places in the list. The rest go under More.
 * The open group always stays in sight. `room` is what All and Favorites leave over.
 */
export function fit(widths: number[], room: number, gap: number, more: number, open: number): number[] {
  const all = widths.map((_, i) => i);
  const width = (some: number[]) => some.reduce((sum, i) => sum + gap + widths[i], 0);
  if (width(all) <= room) return all;
  for (let n = widths.length - 1; n > 0; n--) {
    const some = open < n ? all.slice(0, n) : [...all.slice(0, n - 1), open];
    if (width(some) + gap + more <= room) return some;
  }
  return [];
}
