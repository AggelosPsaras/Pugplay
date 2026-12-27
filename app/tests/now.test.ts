import assert from "node:assert/strict";
import { mock, test } from "node:test";
import type { Game } from "../src/api.ts";
import { byRecent, clock, live, toContinue, whileVisible } from "../src/now.ts";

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

test("a running game isn't repeated in Continue playing", () => {
  assert.deepEqual(ids(toContinue(games, [], 5)), ["new", "mid", "old"]);
  assert.deepEqual(ids(toContinue(games, on("new"), 2)), ["mid", "old"]);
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
