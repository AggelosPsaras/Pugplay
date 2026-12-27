import assert from "node:assert/strict";
import { mock, test } from "node:test";
import type { Game } from "../src/api.ts";
import { byRecent, clock, live, playLabel, shelf, whileVisible } from "../src/now.ts";

const game = (id: string, lastPlayed: number) => ({ id, name: id, lastPlayed }) as Game;
const games = [game("old", 100), game("never", 0), game("new", 300), game("mid", 200)];
const ids = (g: Game[]) => g.map((x) => x.id);
const on = (...list: string[]) => list.map((id) => ({ id, since: 50 }));

test("a running game comes first with Recent", () => {
  assert.deepEqual(ids([...games].sort(byRecent([]))), ["new", "mid", "old", "never"]);
  assert.deepEqual(ids([...games].sort(byRecent(on("never")))), ["never", "new", "mid", "old"]);
  // Several: the one in front, then the others.
  assert.deepEqual(ids([...games].sort(byRecent(on("old", "never")))), ["old", "never", "new", "mid"]);
});

test("the top shows running games, then the last ones played", () => {
  assert.deepEqual(ids(shelf(games, [])), ["new", "mid", "old"]);
  assert.deepEqual(ids(shelf(games, on("never"))), ["never", "new", "mid", "old"]);
  assert.deepEqual(ids(shelf(games, on("old"), 2)), ["old", "new"]); // never listed twice
  assert.deepEqual(shelf([], []), []);
});

test("the start button says what it does", () => {
  const g = (direct: boolean, launcher: string) => ({ direct, launcher }) as Game;
  assert.equal(playLabel(g(true, "Steam"), undefined), "Play");
  assert.equal(playLabel(g(true, "Steam"), undefined, true), "Starting");
  assert.equal(playLabel(g(false, "HoYoPlay"), undefined), "Open HoYoPlay");
  assert.equal(playLabel(g(false, ""), undefined), "Choose a launcher");
  assert.equal(playLabel(g(true, "Steam"), "running"), "Running");
  assert.equal(playLabel(g(true, "Riot"), "client"), "Client open");
});

test("the banner lists running games in order and skips unknown ones", () => {
  assert.deepEqual(live(games, on("mid", "ignored", "old")).map((l) => l.game.id), ["mid", "old"]);
  assert.deepEqual(live(games, []), []);
});

test("the timer reads like a clock", () => {
  assert.equal(clock(100, 100_000), "0:00");
  assert.equal(clock(100, 347_900), "4:07");
  assert.equal(clock(0, 3_729_000), "1:02:09");
  assert.equal(clock(100, 99_000), "0:00"); // clocks can differ by a moment
});

test("the timer only runs while the window is visible", () => {
  mock.timers.enable({ apis: ["setInterval"] });
  let heard = () => {};
  let on = true;
  const page = { visible: () => on, onChange: (f: () => void) => { heard = f; return () => { heard = () => {}; }; } };
  const show = (v: boolean) => { on = v; heard(); };
  let ticks = 0;
  const stop = whileVisible(() => ticks++, page);
  mock.timers.tick(3000);
  assert.equal(ticks, 4);
  show(false);
  mock.timers.tick(60_000);
  assert.equal(ticks, 4);
  show(true); // right again at once
  assert.equal(ticks, 5);
  mock.timers.tick(1000);
  assert.equal(ticks, 6);
  stop();
  mock.timers.tick(5000);
  assert.equal(ticks, 6);
  mock.timers.reset();
});
