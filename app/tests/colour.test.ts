import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { duration } from "../src/time.ts";
import { contrast, darkLogo, luminance, mainColour, tint, type Rgb } from "../src/colour.ts";

const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
const hex = (name: string) => {
  const n = parseInt(css.match(new RegExp(`--${name}: #([0-9a-f]{6});`))![1], 16);
  return [n >> 16, (n >> 8) & 255, n & 255] as Rgb;
};
const [GOLD, RED] = [hex("gold"), hex("red")];

const fill = (...parts: [Rgb, number, number?][]) =>
  parts.flatMap(([c, n, a = 255]) => Array.from({ length: n }, () => [...c, a]).flat());
const near = (a: Rgb, b: Rgb) => assert.ok(a.every((v, i) => Math.abs(v - b[i]) < 6), `${a} is not ${b}`);

test("text reads well on every colour", () => {
  const steps = [0, 51, 102, 153, 204, 255];
  let worst = 99;
  for (const r of steps) for (const g of steps) for (const b of steps) {
    const t = tint([r, g, b]);
    assert.ok(t.every((v) => v >= 0 && v <= 255));
    for (const text of [[241, 235, 228], [170, 160, 150], GOLD] as Rgb[]) worst = Math.min(worst, contrast(text, t));
    // Small details aren't read, so they need less.
    assert.ok(contrast(RED, t) >= 3);
  }
  assert.ok(worst >= 4.5, `lowest contrast ${worst.toFixed(2)}`);
});

test("text reads well on gold", () => {
  const dark = hex("on-gold");
  for (const button of [GOLD, hex("gold-light")]) assert.ok(contrast(dark, button) >= 7);
  assert.ok(contrast(hex("bg"), GOLD) >= 7);
  for (const behind of ["bg", "raised"]) assert.ok(contrast(GOLD, hex(behind)) >= 7);
});

test("the main colour is the vivid one, not the most common grey", () => {
  near(mainColour(fill([[20, 20, 20], 700], [[240, 220, 20], 300])), [240, 220, 20]);
  near(mainColour(fill([[200, 200, 200], 500])), [200, 200, 200]);
  near(mainColour(fill([[250, 20, 20], 100], [[20, 20, 250], 900, 0])), [250, 20, 20]); // see-through parts don't count
  assert.ok(luminance(mainColour([])) < 0.02);
});

test("the tint keeps the hue", () => {
  const [r, g, b] = tint([240, 220, 20]);
  assert.ok(r > b && g > b);
  const blue = tint([30, 60, 240]);
  assert.ok(blue[2] > blue[0] && blue[2] > blue[1]);
});

test("only a dark logo gets an outline", () => {
  assert.equal(darkLogo(fill([[10, 10, 10], 50], [[255, 255, 255], 500, 0])), true);
  assert.equal(darkLogo(fill([[255, 255, 255], 30], [[10, 10, 10], 70])), true); // a white mark beside black letters
  assert.equal(darkLogo(fill([[255, 255, 255], 50])), false);
  assert.equal(darkLogo(fill([[230, 180, 40], 60], [[10, 10, 10], 40])), false);
});

test("no playtime shows as nothing", () => {
  assert.equal(duration(0), "");
  assert.equal(duration(59), "");
  assert.equal(duration(60), "1 min");
  assert.equal(duration(10_680), "2 h 58 min");
});
