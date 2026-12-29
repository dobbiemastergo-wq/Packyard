import { expect, test } from "vitest";
import { bestHeight, chance, offMix, splitHeights, type Place, type Spread } from "./ores";

const diamond: Spread = { min: -144, max: 16, plateau: 0, amount: 28 };
const coal: Spread = { min: 0, max: 192, plateau: 0, amount: 340 };
const place: Place = { key: "normal", bottom: -64, lava: -55, ores: { diamond: [diamond], coal: [coal] } };

const sum = (s: Spread) => Array.from({ length: s.max - s.min + 1 }, (_, i) => chance(s, s.min + i)).reduce((a, b) => a + b, 0);

test("spreads all of a vein over its heights", () => {
  for (const s of [diamond, coal, { min: -3, max: 10, plateau: 5, amount: 1 }]) expect(sum(s)).toBeCloseTo(1);
  expect(chance(diamond, -64)).toBeGreaterThan(chance(diamond, -30));
  expect(chance(diamond, 17)).toBe(0);
});

test("stays just above the lava", () => {
  expect(bestHeight(place, [["diamond", 100]], true)?.y).toBe(-53);
  expect(bestHeight(place, [["diamond", 100]], false)!.y).toBeLessThan(-55);
});

test("gets the ores in the mix that is asked for", () => {
  const best = (d: number, c: number) => bestHeight(place, [["diamond", d], ["coal", c]], true)!;
  const [found, burnt] = best(100, 100).parts;
  // As many of the one as of the other, or more of the one that is easy to get.
  expect(burnt.amount).toBeGreaterThanOrEqual(found.amount * 0.9);
  expect(found.amount).toBeGreaterThan(0);
  expect(best(5, 100).parts[1].amount).toBeGreaterThan(burnt.amount);
  expect(bestHeight(place, [["diamond", 100]], true)!.parts[0].amount).toBeCloseTo(0.93, 1);
});

test("says which ores are extra where the mix can't be had", () => {
  const rare: Spread = { min: -40, max: 0, plateau: 40, amount: 10 };
  const common: Spread = { min: -40, max: 0, plateau: 40, amount: 30 };
  const both: Place = { ...place, ores: { diamond: [rare], redstone: [common] } };
  const mix = (d: number, r: number) => offMix(bestHeight(both, [["diamond", d], ["redstone", r]], true)!);
  expect(mix(100, 100)).toEqual({ least: "diamond", extra: ["redstone"] });
  // Three times as much redstone is what there is.
  expect(mix(25, 75)).toBeNull();
});

test("still picks a height when two ores are never found together", () => {
  const high: Spread = { min: 30, max: 50, plateau: 20, amount: 100 };
  const low: Spread = { min: -40, max: -20, plateau: 20, amount: 10 };
  const apart: Place = { ...place, ores: { diamond: [low], coal: [high] } };
  const best = bestHeight(apart, [["diamond", 100], ["coal", 100]], true)!;
  expect(best.y).toBeGreaterThan(20);
  // Both of them, in equal amounts, mostly at the height of the rare one.
  const split = splitHeights(best)!;
  expect(split.amounts[0]).toBeCloseTo(split.amounts[1]);
  expect(split.amounts[0]).toBeGreaterThan(best.parts[0].amount);
  expect(split.heights[0].time).toBeGreaterThan(0.5);
  expect(splitHeights(bestHeight(apart, [["diamond", 100]], true)!)).toBeNull();
});

test("has nothing for an ore that isn't there", () => {
  expect(bestHeight(place, [["emerald", 100]], true)).toBeNull();
  expect(bestHeight(place, [], true)).toBeNull();
});
