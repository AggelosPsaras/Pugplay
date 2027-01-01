import assert from "node:assert/strict";
import { test } from "node:test";
import { chromaName, current, differs, discarded, filtered, find, hasSkins, noneChosen, overwritten, pending, randomized, reset, skinName, type Champion } from "../plugins/pugskins/grid.ts";

const skin = (id: number, chromas: number[] = []) => ({ id, name: `${id}`, tile: "", chromas: chromas.map((id) => ({ id, name: `${id}`, colors: [] })) });
const annie: Champion = { id: 1, name: "Annie", skins: [skin(1000)] };
const leblanc: Champion = { id: 7, name: "LeBlanc", skins: [skin(7000), skin(7005, [7006])] };
const sion: Champion = { id: 14, name: "Sion", skins: [skin(14000), skin(14014)] };
const all = [annie, leblanc, sion];
const plain = (s: string) => s.toLowerCase();
const names = (...a: [Parameters<typeof filtered>[1], string, object, object]) => filtered(all, ...a, plain).map((c) => c.name);

test("a choice here comes before League's", () => {
  assert.equal(current(leblanc, {}, {}), undefined);
  assert.equal(current(leblanc, {}, { 7: 7005 }), 7005);
  assert.equal(current(leblanc, { 7: 7000 }, { 7: 7005 }), 7000);
});

test("no skin chosen leaves out champions with nothing to choose", () => {
  assert.equal(hasSkins(annie), false);
  assert.equal(noneChosen(annie, {}, {}), false);
  assert.equal(noneChosen(leblanc, {}, {}), true);
  assert.equal(noneChosen(leblanc, {}, { 7: 7000 }), true);
  assert.equal(noneChosen(leblanc, {}, { 7: 7006 }), false);
  assert.equal(noneChosen(leblanc, { 7: 7000 }, {}), false);
});

test("differs only if League would show something else", () => {
  assert.equal(differs(leblanc, {}, { 7: 7005 }), false);
  assert.equal(differs(leblanc, { 7: 7005 }, { 7: 7005 }), false);
  assert.equal(differs(leblanc, { 7: 7000 }, {}), false);
  assert.equal(differs(leblanc, { 7: 7006 }, { 7: 7005 }), true);
});

test("finds skins and chromas, and nothing for one that isn't owned", () => {
  assert.equal(find(leblanc, 7005)?.skin.id, 7005);
  assert.equal(find(leblanc, 7006)?.skin.id, 7005);
  assert.equal(find(leblanc, 7006)?.chroma?.id, 7006);
  assert.equal(find(leblanc, 7009), undefined);
  assert.equal(find(leblanc, undefined), undefined);
});

test("a chroma's name doesn't repeat its skin's", () => {
  const named = (name: string) => chromaName({ ...skin(1), name: "Porcelain Amumu" }, { id: 2, name, colors: [] });
  assert.deepEqual(["Porcelain Amumu (Ruby)", "Ruby", "Porcelain Amumu"].map(named), ["Ruby", "Ruby", "Porcelain Amumu"]);
});

test("only what differs is pending, and discarding goes back to League's", () => {
  const [choices, saved] = [{ 1: 1000, 7: 7006, 14: 14014 }, { 7: 7005, 14: 14014 }];
  assert.deepEqual(pending(all, choices, saved), { 7: 7006 });
  const left = discarded(all, choices, saved);
  assert.deepEqual(left, { 1: 1000, 14: 14014 });
  assert.deepEqual(pending(all, left, saved), {});
});

test("overwritten is only what was saved from here and not chosen anew", () => {
  assert.equal(overwritten(leblanc, { 7: 7005 }, { 7: 7000 }, { 7: 7005 }), true);
  assert.equal(overwritten(leblanc, { 7: 7005 }, { 7: 7000 }, {}), false);
  assert.equal(overwritten(leblanc, { 7: 7006 }, { 7: 7000 }, { 7: 7005 }), false);
  assert.equal(overwritten(leblanc, { 7: 7005 }, { 7: 7005 }, { 7: 7005 }), false);
});

test("random skins are always owned, and never the default if there is another", () => {
  for (const r of [0, 0.3, 0.6, 0.999]) {
    const got = randomized(all, { 1: 1000 }, () => r);
    assert.equal(got[1], 1000);
    for (const c of [leblanc, sion]) assert.ok(find(c, got[c.id]) && !isNaN(got[c.id]) && got[c.id] !== c.skins[0].id);
  }
  assert.equal(randomized(all, {}, () => 0.999)[7], 7006);
});

test("reset chooses the default only where another skin is set", () => {
  assert.deepEqual(reset(all, { 14: 14014 }, { 7: 7009 }), { 7: 7000, 14: 14000 });
  assert.deepEqual(reset(all, {}, { 1: 1000, 7: 7000 }), {});
});

test("names say what will be seen", () => {
  assert.deepEqual([undefined, 7000, 7005, 7009].map((id) => skinName(leblanc, id)), ["Default", "Default", "7005", "A skin you don't own"]);
});

test("search and filters go together", () => {
  assert.deepEqual(names("all", "", {}, {}), ["Annie", "LeBlanc", "Sion"]);
  assert.deepEqual(names("skins", "", {}, {}), ["LeBlanc", "Sion"]);
  assert.deepEqual(names("none", "", {}, { 7: 7005 }), ["Sion"]);
  assert.deepEqual(names("skins", "LEB", {}, {}), ["LeBlanc"]);
});
