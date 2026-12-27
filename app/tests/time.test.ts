import assert from "node:assert/strict";
import { test } from "node:test";
import { scanText } from "../src/time.ts";

test("settings say when the last scan ran", () => {
  const now = Date.now();
  const after = (secs: number) => scanText(Math.floor(now / 1000) - secs, now);
  assert.equal(scanText(null, now), "Not scanned yet");
  assert.equal(after(0), "Last scan: just now");
  assert.equal(after(-90), "Last scan: just now"); // the clock was set back
  assert.equal(after(5 * 60 + 5), "Last scan: 5 min ago");
  assert.equal(after(3 * 3600 + 5), "Last scan: 3 h ago");
  assert.equal(after(3 * 86400), "Last scan: 3 days ago");
});
