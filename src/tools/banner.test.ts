import { expect, test } from "vitest";
import { blank, giveBanner, giveShield, lay, materials, patterns, readDesign } from "./banner";

test("tints a picture and lays it over another", () => {
  const picture = blank(64, 64);
  picture.data.set([200, 200, 200, 255], (1 * 64 + 1) * 4);
  const on = blank(1, 1);
  lay(on, picture, [1, 1, 1, 1], [0, 0], [255, 0, 51]);
  expect([...on.data]).toEqual([200, 0, 40, 255]);
  // A clear pixel leaves what is there.
  lay(on, picture, [0, 0, 1, 1], [0, 0]);
  expect([...on.data]).toEqual([200, 0, 40, 255]);
});

const design = {
  base: "red",
  layers: [
    { pattern: "creeper", colour: "black" },
    { pattern: "border", colour: "black" },
  ],
};

test("counts what a design takes", () => {
  const need = materials(design);
  expect(need.dyes).toEqual([{ colour: "black", count: 2 }]);
  expect(need.items).toEqual([patterns.creeper.item]);
});

test("writes the commands", () => {
  const list = 'banner_patterns=[{pattern:"minecraft:creeper",color:"black"},{pattern:"minecraft:border",color:"black"}]';
  expect(giveBanner(design)).toBe(`/give @p minecraft:red_banner[${list}]`);
  expect(giveShield(design)).toBe(`/give @p minecraft:shield[base_color="red",${list}]`);
});

test("reads back a kept design, without what it doesn't know", () => {
  expect(readDesign(JSON.stringify(design))).toEqual(design);
  expect(readDesign(JSON.stringify({ base: "mud", layers: [{ pattern: "nope", colour: "red" }] }))).toEqual({ base: "white", layers: [] });
  expect(readDesign(null)).toEqual({ base: "white", layers: [] });
});
