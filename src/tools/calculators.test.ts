import { expect, test } from "vitest";
import { cheapest, clash, enchantments, items, steps } from "./anvil";
import { across, finds } from "./portals";
import { blocksIn, layers, stacks } from "./shapes";

const picture = (layer: boolean[][]) => layer.map((row) => row.map((b) => (b ? "#" : ".")).join(""));

test("draws a circle", () => {
  expect(picture(layers("circle", 5, 5, "outline")[0])).toEqual([".###.", "#...#", "#...#", "#...#", ".###."]);
  expect(blocksIn(layers("circle", 5, 5, "filled")[0])).toBe(21);
  expect(picture(layers("circle", 1, 1, "outline")[0])).toEqual(["#"]);
});

test("domes are open underneath and spheres are closed", () => {
  const dome = layers("dome", 11, 11, "outline");
  expect(dome).toHaveLength(6);
  expect(dome[0][5][5]).toBe(false);
  expect(dome[5][5][5]).toBe(true);
  const sphere = layers("sphere", 11, 11, "outline");
  expect(sphere).toHaveLength(11);
  expect(sphere[0][5][5]).toBe(true);
  expect(sphere[5][5][5]).toBe(false);
});

test("counts in stacks", () => {
  expect(stacks(12)).toBe("12 blocks");
  expect(stacks(64)).toBe("1 stack");
  expect(stacks(133)).toBe("2 stacks and 5");
});

test("links portals", () => {
  expect(across("overworld", { x: 801, y: 70, z: -801 })).toEqual({ x: 100, y: 70, z: -101 });
  expect(across("nether", { x: 100, y: 70, z: -101 })).toEqual({ x: 800, y: 70, z: -808 });
  const over = { x: 800, y: 70, z: 0 };
  expect(finds("overworld", over, { x: 116, y: 30, z: 0 })).toBe(true);
  expect(finds("overworld", over, { x: 117, y: 30, z: 0 })).toBe(false);
  expect(finds("nether", { x: 100, y: 70, z: 0 }, { x: 928, y: 70, z: 0 })).toBe(true);
});

test("every item only takes enchantments there are", () => {
  for (const item of items) for (const key of item.takes) expect(enchantments[key], key).toBeDefined();
  expect(clash("silk_touch", "fortune")).toBe(true);
  expect(clash("loyalty", "channeling")).toBe(false);
});

test("finds the cheapest anvil order", () => {
  // One book: its levels, no penalty.
  expect(cheapest([{ key: "sharpness", level: 5 }])?.total).toBe(5);
  // Dearest first, the second time the item has a penalty of 1: 8 + (3 + 1).
  const two = cheapest([
    { key: "silk_touch", level: 1 },
    { key: "unbreaking", level: 3 },
  ]);
  expect(two?.total).toBe(8);
  const sword = cheapest(
    ["sharpness:5", "looting:3", "unbreaking:3", "mending:1", "fire_aspect:2", "knockback:2", "sweeping_edge:3"].map((w) => ({
      key: w.split(":")[0],
      level: Number(w.split(":")[1]),
    })),
  )!;
  const order = steps(sword.result);
  expect(order).toHaveLength(7);
  expect(order.reduce((sum, s) => sum + s.levels, 0)).toBe(sword.total);
  expect(order.every((s) => s.levels <= 39)).toBe(true);
  expect(sword.result.item).toBe(true);
});
