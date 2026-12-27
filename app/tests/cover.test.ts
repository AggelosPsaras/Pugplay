import assert from "node:assert/strict";
import { test } from "node:test";
import { coverSize } from "../src/cover.ts";

test("a saved cover size becomes the nearest choice", () => {
  assert.equal(coverSize(null), 160);
  assert.equal(coverSize("junk"), 160);
  for (const w of [120, 160, 220]) assert.equal(coverSize(String(w)), w);
  // From when it was a slider.
  assert.deepEqual(["110", "180", "270"].map(coverSize), [120, 160, 220]);
});
