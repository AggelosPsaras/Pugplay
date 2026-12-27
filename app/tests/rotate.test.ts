import assert from "node:assert/strict";
import { test } from "node:test";
import { FADE, meant, nextAfter, rotation, type Rotation } from "../src/rotate.ts";

const free: Rotation = {
  on: true, games: 5, stopped: false, running: false, windowVisible: true, bannerVisible: true,
  hovered: false, focused: false, pressed: false, busy: false,
};
const with_ = (r: Partial<Rotation>) => rotation({ ...free, ...r });

test("the banner rotates only when nothing speaks against it", () => {
  assert.equal(rotation(free), "going");
  for (const r of [{ hovered: true }, { focused: true }, { pressed: true }, { busy: true }, { windowVisible: false }, { bannerVisible: false }]) {
    assert.equal(with_(r), "paused", JSON.stringify(r));
  }
  for (const r of [{ on: false }, { stopped: true }, { running: true }, { games: 1 }, { games: 0 }]) {
    assert.equal(with_(r), "off", JSON.stringify(r));
    assert.equal(with_({ ...r, hovered: true }), "off", JSON.stringify(r));
  }
});

test("it goes round all games in order", () => {
  const ids = ["a", "b", "c"];
  assert.deepEqual([nextAfter(ids, "a"), nextAfter(ids, "b"), nextAfter(ids, "c")], ["b", "c", "a"]);
  assert.equal(nextAfter(ids, "gone"), "a");
});

test("a press is for the game that was showing", () => {
  assert.equal(meant("new", undefined, 0), "new");
  assert.equal(meant("new", "old", 0), "old"); // the change has only just begun
  assert.equal(meant("new", "old", FADE / 2 - 1), "old");
  assert.equal(meant("new", "old", FADE / 2), "new");
});
