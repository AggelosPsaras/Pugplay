import assert from "node:assert/strict";
import { test } from "node:test";
import type { Game } from "../src/api.ts";
import { checked, fit, inTab, moved, openTab, savedTab } from "../src/groups.ts";

const game = (id: string, favorite = false) => ({ id, favorite }) as Game;
const games = [game("a", true), game("b"), game("c")];
const groups = [{ id: 1, name: "One", games: ["a", "gone", "c"] }, { id: 2, name: "Two", games: [] }];
const ids = (g: Game[]) => g.map((x) => x.id).join("");

test("a tab shows its games", () => {
  assert.equal(ids(inTab("all", groups, games)), "abc");
  assert.equal(ids(inTab("favorites", groups, games)), "a");
  assert.equal(ids(inTab(1, groups, games)), "ac"); // "gone" isn't installed
  assert.equal(ids(inTab(2, groups, games)), "");
});

test("the last tab is remembered, or All if it's gone", () => {
  for (const t of ["all", "favorites", 1, 2] as const) assert.equal(openTab(savedTab(String(t)), groups, games), t);
  assert.equal(savedTab(null), "all");
  assert.equal(savedTab("junk"), "all");
  assert.equal(openTab(3, groups, games), "all");
  assert.equal(openTab("favorites", groups, [game("b")]), "all"); // hidden while empty
});

test("checkmarks for one game and for several", () => {
  assert.equal(checked(groups[0], ["a"]), true);
  assert.equal(checked(groups[0], ["b"]), false);
  assert.equal(checked(groups[0], ["a", "c"]), true);
  assert.equal(checked(groups[0], ["a", "b"]), "mixed");
});

test("a group can be dropped on either side of another", () => {
  assert.deepEqual(moved([1, 2, 3], 1, 3, true), [2, 3, 1]);
  assert.deepEqual(moved([1, 2, 3], 1, 3, false), [2, 1, 3]);
  assert.deepEqual(moved([1, 2, 3], 3, 1, false), [3, 1, 2]);
  assert.deepEqual(moved([1, 2, 3], 2, 2, true), [1, 2, 3]);
});

test("groups that don't fit go under More", () => {
  const w = [50, 50, 50, 50];
  assert.deepEqual(fit([], 0, 10, 40, -1), []);
  assert.deepEqual(fit(w, 240, 10, 40, -1), [0, 1, 2, 3]); // exactly
  assert.deepEqual(fit(w, 239, 10, 40, -1), [0, 1, 2]);
  assert.deepEqual(fit(w, 170, 10, 40, -1), [0, 1]);
  assert.deepEqual(fit(w, 170, 10, 40, 3), [0, 3]); // the open one stays
  assert.deepEqual(fit(w, 110, 10, 40, 3), [3]);
  assert.deepEqual(fit(w, 60, 10, 40, 3), []); // More alone
});

test("the row is never wider than its room", () => {
  const w = [90, 40, 200, 65, 120, 30, 75];
  for (let room = 60; room < 800; room += 7) for (let open = -1; open < w.length; open++) {
    const some = fit(w, room, 18, 40, open);
    const wide = some.reduce((s, i) => s + 18 + w[i], 0) + (some.length < w.length ? 58 : 0);
    assert.ok(wide <= room, `${wide} in ${room}`);
  }
});
