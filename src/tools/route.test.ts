import { expect, it } from "vitest";
import { lengthOf, planRoute } from "./route";

const start = { x: 0, z: 0 };
const at = (x: number, z = 0, count = 1) => ({ x, z, count });

it("goes along a line in order, and no further than needed", () => {
  const route = planRoute(start, [at(300), at(100), at(200), at(900)], 3);
  expect(route.map((s) => s.x)).toEqual([100, 200, 300]);
});

it("prefers a bunch of places to one that is nearer but on its own", () => {
  const route = planRoute(start, [at(-100), at(150), at(160), at(170)], 3);
  expect(route.map((s) => s.x)).toEqual([150, 160, 170]);
});

it("counts what a place holds, and takes what there is when that is too little", () => {
  expect(planRoute(start, [at(100), at(120, 0, 3)], 3).map((s) => s.x)).toEqual([120]);
  expect(planRoute(start, [at(100), at(200), at(50, 0, 0)], 9)).toHaveLength(2);
  expect(planRoute(start, [], 2)).toEqual([]);
});

it("is shorter than always walking to the nearest", () => {
  const places = [at(10), at(-12), at(22), at(-30), at(34), at(-50)];
  expect(lengthOf(start, planRoute(start, places, 6))).toBeCloseTo(118);
});

it("counts the way home when asked to", () => {
  // Further out on the one side, but two close by on either side make a longer trip home.
  const places = [at(100), at(-110), at(230)];
  expect(planRoute(start, places, 2).map((s) => s.x)).toEqual([100, 230]);
  const home = planRoute(start, places, 2, true);
  expect(home.map((s) => s.x).sort((a, b) => a - b)).toEqual([-110, 100]);
  expect(lengthOf(start, home, true)).toBeCloseTo(420);
});
