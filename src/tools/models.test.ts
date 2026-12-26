import { expect, test } from "vitest";
import { pick, shapeOf, type Models } from "./models";

const face = (texture: string, cullface?: string) => ({ texture, cullface });
const all: Models = {
  textures: {},
  states: {
    slab: { variants: { "type=bottom": { model: "minecraft:block/slab" }, "type=top": { model: "block/slab", x: 180 } } },
    step: { variants: { "facing=east": { model: "block/slab" }, "facing=south": { model: "block/slab", y: 90 } } },
  },
  models: {
    "block/base": {
      elements: [{ from: [0, 0, 0], to: [16, 8, 16], faces: { up: face("#top"), north: face("#top", "north") } }],
    },
    "block/slab": { parent: "minecraft:block/base", textures: { top: "#wood", wood: "minecraft:block/oak_planks" } },
  },
};

test("picks the models of a block's state", () => {
  const fence = {
    multipart: [{ apply: { model: "post" } }, { when: { north: "true" }, apply: [{ model: "side" }] }],
  };
  expect(pick(fence, { north: "false" })).toEqual([{ model: "post" }]);
  expect(pick(fence, { north: "true" })).toEqual([{ model: "post" }, { model: "side" }]);
});

test("builds a block from its model, turned as the state says", () => {
  const bottom = shapeOf("slab[type=bottom]", all)!;
  expect(bottom.full).toBe(false);
  expect(bottom.faces[0].texture).toBe("block/oak_planks");
  expect(bottom.faces[0].corners.map((c) => c[1])).toEqual([0.5, 0.5, 0.5, 0.5]);
  const top = shapeOf("slab[type=top]", all)!;
  expect(top.faces[0].side).toBe("down");
  expect(top.faces[1].cull).toBe("south");
  expect(shapeOf("step[facing=south]", all)!.faces[1].side).toBe("east");
  expect(shapeOf("unknown", all)).toBeUndefined();
});

test("draws chests and beds, which the game has no model of", () => {
  const none: Models = { textures: {}, models: {}, states: { chest: { variants: { "": { model: "x" } } } } };
  const chest = shapeOf("chest[facing=east]", none)!;
  const front = chest.faces.find((f) => f.texture === "entity/chest/normal@42,33,14,10")!;
  expect(front.side).toBe("east");
});
