import assert from "node:assert/strict";
import { test } from "node:test";
import { onDrive } from "../src/drives.ts";

test("a game is on the drive of its folder", () => {
  assert.ok(onDrive(["C:\\Games\\One"], "C:"));
  assert.ok(onDrive(["c:\\Games\\One"], "C:"));
  assert.ok(!onDrive(["D:\\Games\\C:\\One"], "C:"));
  assert.ok(!onDrive(["\\\\server\\games"], "C:"));
});

test("a game with folders on two drives is on both", () => {
  const f = ["C:\\Minecraft", "D:\\Modpacks"];
  assert.ok(onDrive(f, "C:") && onDrive(f, "D:") && !onDrive(f, "E:"));
});

test("a game whose folder isn't known is on no drive", () => {
  assert.ok(!onDrive(undefined, "C:"));
  assert.ok(!onDrive([], "C:"));
});
