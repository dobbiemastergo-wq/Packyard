import { expect, test } from "vitest";
import { blocks as palette, mainColours, matching } from "./palette";
import { makeArt, needed, place } from "./mapArt";
import { choose, mapBlocks, mapColours } from "./mapBlocks";
import { blockColour } from "./blockColours";
import { amount, blockName, visible } from "./builds";
import { give as banner, patterns } from "./banner";
import { give, summon } from "./commands";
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

test("writes commands the way each version wants them", () => {
  const sword = { target: "@p", item: "Diamond sword", count: 1, name: 'The "one"', enchantments: [{ key: "sharpness", level: 5 }], unbreakable: false };
  expect(give(sword, "new")).toBe('/give @p minecraft:diamond_sword[enchantments={"minecraft:sharpness":5},custom_name="The \\"one\\""] 1');
  expect(give(sword, "mid")).toBe(
    `/give @p minecraft:diamond_sword[enchantments={levels:{"minecraft:sharpness":5}},custom_name='{"text":"The \\\\"one\\\\""}'] 1`,
  );
  expect(give({ ...sword, name: "" }, "old")).toBe('/give @p minecraft:diamond_sword{Enchantments:[{id:"minecraft:sharpness",lvl:5s}]} 1');
  expect(give({ ...sword, item: "no[t" }, "new")).toBeNull();
  expect(summon({ mob: "zombie", name: "", marks: ["NoAI"], baby: true }, "new")).toBe("/summon minecraft:zombie ~ ~ ~ {NoAI:1b,IsBaby:1b}");
  expect(summon({ mob: "cow", name: "", marks: [], baby: false }, "new")).toBe("/summon minecraft:cow ~ ~ ~");
});

test("writes a banner as a command", () => {
  expect(banner("white", [])).toBe("/give @p minecraft:white_banner");
  expect(banner("white", [{ pattern: "cross", colour: "red" }])).toBe(
    '/give @p minecraft:white_banner[banner_patterns=[{pattern:"minecraft:cross",color:"red"}]]',
  );
  expect(Object.keys(patterns)).toHaveLength(32);
});

test("says what to carry", () => {
  expect(amount(5, 64)).toBe("5");
  expect(amount(64 * 27 * 2 + 64 * 3 + 5, 64)).toBe("2 shulker boxes, 3 stacks and 5");
  expect(amount(30, 1)).toBe("1 shulker box and 3");
  expect(blockName("minecraft:oak_stairs")).toBe("Oak stairs");
});

test("draws only the blocks that can be seen", () => {
  const solid = { name: "", size: [3, 3, 3] as [number, number, number], palette: ["air", "stone"], blocks: Array(27).fill(1), materials: [] };
  expect(visible(solid, 3)).toHaveLength(26);
  expect(visible(solid, 1)).toHaveLength(9);
  expect(blockColour("minecraft:red_wool")).not.toBe(blockColour("redstone_block"));
});

test("presets only take what they say", () => {
  const farm = choose("farm", "blocks", new Set());
  expect(farm.every((b) => b.tier === "farm")).toBe(true);
  expect(choose("survival", "blocks", new Set()).length).toBeGreaterThan(farm.length);
  expect(choose("rare", "blocks", new Set()).some((b) => b.state === "diamond_block")).toBe(false);
  expect(choose("rare", "blocks", new Set()).some((b) => b.state === "lapis_block")).toBe(true);
  expect(choose("farm", "carpet", new Set())).toHaveLength(16);
  expect(choose("farm", "carpet", new Set(["white_carpet"]))).toHaveLength(15);
  for (const b of mapBlocks) expect(mapColours[b.colour], b.state).toBeDefined();
});

test("turns a picture into blocks", () => {
  const blocks = choose("farm", "carpet", new Set());
  const white = { width: 1, height: 2, data: [255, 255, 255, 255, 255, 255, 255, 255] };
  const flat = makeArt(white, blocks, "flat", false);
  expect(blocks[flat.blocks[0]].state).toBe("white_carpet");
  const placed = place(flat, blocks, "carpet");
  expect(placed.size).toEqual([1, 2, 3]);
  expect(needed(placed)).toEqual([["cobblestone", 3], ["white_carpet", 2]]);
  // Stepped art can be brighter than flat, by going up to the south.
  const stepped = makeArt(white, blocks, "stepped", false);
  expect([...stepped.steps]).toEqual([1, 1]);
  expect(place(stepped, blocks, "carpet").size).toEqual([1, 4, 3]);
  const clear = makeArt({ width: 1, height: 1, data: [0, 0, 0, 0] }, blocks, "flat", true);
  expect(clear.blocks[0]).toBe(-1);
});

test("finds blocks that look like a colour", () => {
  expect(matching("#e9ecec", "farm", 1)[0].block).toBe("white_wool");
  expect(matching("#62ede4", "survival", 3).some((m) => m.block === "diamond_block")).toBe(false);
  expect(matching("#62ede4", "rare", 1)[0].block).toBe("diamond_block");
  expect(mainColours([255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 9, 9, 9, 0], 5)).toEqual(["#ff0000", "#0000ff"]);
  expect(palette.every(([, colour]) => /^#[0-9a-f]{6}$/.test(colour))).toBe(true);
});

test("stepped art shades on a map as it does in the preview", () => {
  const blocks = choose("survival", "blocks", new Set());
  const width = 8;
  const height = 8;
  const data = Array.from({ length: width * height * 4 }, (_, i) => (i % 4 === 3 ? 255 : (i * 37) % 256));
  const art = makeArt({ width, height, data }, blocks, "stepped", true);
  const placed = place(art, blocks, "blocks");
  const [, high, long] = placed.size;
  const top = (x: number, z: number) => {
    let y = high - 1;
    while (y >= 0 && !placed.blocks[(y * long + z) * width + x]) y--;
    return y;
  };
  // As Minecraft 1.21.1 shades a map that isn't zoomed out.
  for (let x = 0; x < width; x++)
    for (let z = 1; z <= height; z++) {
      const slope = ((top(x, z) - top(x, z - 1)) * 4) / 5 + (((x + z) & 1) - 0.5) * 0.4;
      expect(slope > 0.6 ? 1 : slope < -0.6 ? -1 : 0).toBe(art.steps[(z - 1) * width + x]);
    }
});
