import { expect, test } from "vitest";
import type { SpeedRun } from "./api";
import { changes, difference } from "./words";

const run = (over: Partial<SpeedRun>): SpeedRun => ({
  at: 0,
  fps: 100,
  low: 50,
  mods: [],
  added: [],
  removed: [],
  updated: [],
  ...over,
});

test("says what changed", () => {
  expect(changes(run({}))).toBe("Same mods");
  expect(changes(run({ added: ["Sodium"], removed: ["A", "B", "C", "D"] }))).toBe(
    "Added Sodium · Removed 4 mods",
  );
});

test("ignores small differences", () => {
  expect(difference(run({ fps: 104 }), run({}))).toBe("About as fast as before");
  expect(difference(run({ fps: 130 }), run({}))).toBe("30 FPS faster than before");
  expect(difference(run({ fps: 70 }), run({}))).toBe("30 FPS slower than before");
});
