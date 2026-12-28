import { expect, test } from "vitest";
import { bestHeight, chance, type Place, type Spread } from "./ores";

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

test("weighs each ore against its own best", () => {
  const y = (d: number, c: number) => bestHeight(place, [["diamond", d], ["coal", c]], true)!.y;
  expect(y(100, 5)).toBe(-53);
  expect(y(5, 100)).toBeGreaterThan(40);
  const both = bestHeight(place, [["diamond", 100], ["coal", 100]], true)!;
  for (const p of both.parts) expect(p.part).toBeLessThanOrEqual(1);
});

test("has nothing for an ore that isn't there", () => {
  expect(bestHeight(place, [["emerald", 100]], true)).toBeNull();
  expect(bestHeight(place, [], true)).toBeNull();
});
