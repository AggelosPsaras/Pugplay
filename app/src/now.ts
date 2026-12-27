import type { Game, Running } from "./api";

export type State = "running" | "client" | undefined;
export type Live = { game: Game; since: number };

/** Running games, the one in front first. Ignored ones aren't in the library. */
export function live(games: Game[], playing: Running[]): Live[] {
  return playing.flatMap(({ id, since }) => {
    const game = games.find((g) => g.id === id);
    return game ? [{ game, since }] : [];
  });
}

/** Most recent first. A running game counts as played right now. */
export function byRecent(playing: Running[]) {
  const place = new Map(playing.map((p, i) => [p.id, i]));
  const at = (g: Game) => place.get(g.id) ?? Infinity;
  return (a: Game, b: Game) =>
    (at(a) === at(b) ? 0 : at(a) - at(b)) || b.lastPlayed - a.lastPlayed || a.name.localeCompare(b.name);
}

/** What the top of the library offers: running games, then the last ones played. */
export function shelf(games: Game[], playing: Running[], count = 5): Game[] {
  const on = new Set(playing.map((p) => p.id));
  return games.filter((g) => g.lastPlayed > 0 || on.has(g.id)).sort(byRecent(playing)).slice(0, count);
}

/** What the button that starts a game says. */
export function playLabel(g: Game, state: State, starting = false): string {
  if (state) return state === "running" ? "Running" : "Client open";
  if (g.direct) return starting ? "Starting" : "Play";
  return g.launcher ? `Open ${g.launcher}` : "Choose a launcher";
}

/** Session length such as 4:07 or 1:02:09. `since` is in Unix seconds, `now` in milliseconds. */
export function clock(since: number, now: number): string {
  const s = Math.max(0, Math.floor(now / 1000 - since));
  const two = (n: number) => String(n).padStart(2, "0");
  const [h, m] = [Math.floor(s / 3600), Math.floor(s / 60) % 60];
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

export type Window = { visible: () => boolean; onChange: (f: () => void) => () => void };

/** Calls `tick` now and every second, but only while the window can be seen. */
export function whileVisible(tick: () => void, win: Window): () => void {
  let timer: ReturnType<typeof setInterval> | undefined;
  const update = () => {
    clearInterval(timer);
    if (!win.visible()) return;
    tick();
    timer = setInterval(tick, 1000);
  };
  update();
  const off = win.onChange(update);
  return () => {
    clearInterval(timer);
    off();
  };
}
