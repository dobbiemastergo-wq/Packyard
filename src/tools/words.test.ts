import { expect, test } from "vitest";
import { edgesOf } from "./SeedMapCanvas";
import { biomeColour, biomeName, scaleFor, wayTo } from "./words";

test("says which way something is", () => {
  expect(wayTo([100, -100], [0, 0])).toBe("141 blocks north-east");
  expect(wayTo([0, 50], [0, 0])).toBe("50 blocks south");
  expect(wayTo([-10, 0], [0, 0])).toBe("10 blocks west");
  expect(wayTo([5, 5], [5, 5])).toBe("right here");
});

test("names and colours biomes", () => {
  expect(biomeName("cherry_grove")).toBe("Cherry grove");
  expect(biomeColour("cherry_grove")).toBe("#f0aac8");
  expect(biomeColour("desert_hills")).toMatch(/^#[0-9a-f]{6}$/);
});

test("asks for smaller cells when zoomed in", () => {
  expect([0.5, 4, 8, 40, 256].map(scaleFor)).toEqual([4, 4, 16, 64, 256]);
});

test("draws a line around chunks, not between them", () => {
  expect(edgesOf([[0, 0]])).toHaveLength(4);
  // Two chunks side by side still have four sides, the long ones in one piece.
  expect(edgesOf([[1, 0], [0, 0]])).toEqual([
    [[0, 0], true, 2],
    [[0, 1], true, 2],
    [[0, 0], false, 1],
    [[2, 0], false, 1],
  ]);
});
