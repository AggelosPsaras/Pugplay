import assert from "node:assert/strict";
import { test } from "node:test";
import type { Game } from "../src/api.ts";
import { afterSeeing, feed, latest, unreadPatches, type News, type NewsItem } from "../src/news.ts";

const item = (game: string, key: string, date: number, patch = false, seen = true): NewsItem =>
  ({ game, key, date, patch, seen, title: key, source: "Steam", excerpt: "" });
const news = (...items: NewsItem[]): News => ({ items, checks: [], covered: ["a", "b"], refreshing: false, waiting: false });
const game = (id: string) => ({ id }) as Game;
const keys = (i: NewsItem[]) => i.map((n) => n.key).join();

test("the feed is filtered by game and by patches", () => {
  const n = news(item("a", "1", 5), item("b", "2", 4, true), item("a", "3", 3, true), item("c", "4", 2, true));
  assert.equal(keys(feed(n, [game("a"), game("b")], false)), "1,2,3");
  assert.equal(keys(feed(n, [game("a")], false)), "1,3");
  assert.equal(keys(feed(n, [game("a"), game("b")], true)), "2,3");
});

test("only a patch that wasn't seen makes a dot", () => {
  const n = news(item("a", "news", 9, false, false), item("a", "new", 8, true, false), item("a", "mid", 7, true, false), item("b", "b", 6, true));
  assert.deepEqual([...unreadPatches(n)], ["a"]);
  assert.deepEqual([...unreadPatches(null)], []);
  // Seeing the news above it changes nothing, but the newest patch covers older ones.
  assert.equal(unreadPatches(afterSeeing(n, "a", "news")).size, 1);
  assert.equal(unreadPatches(afterSeeing(n, "a", "new")).size, 0);
  assert.equal(unreadPatches(afterSeeing(n, "a", "mid")).size, 1);
});

test("a game's page always has the patch behind its dot", () => {
  const n = news(item("a", "1", 9), item("a", "2", 8), item("a", "3", 7), item("a", "4", 6, true, false));
  assert.equal(keys(latest(n, "a")), "1,2,4");
  assert.equal(keys(latest(afterSeeing(n, "a", "4"), "a")), "1,2,3");
});
