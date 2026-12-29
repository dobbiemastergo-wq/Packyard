import { describe as group, expect, it } from "vitest";
import { describe, project } from "./items";

group("item pictures", () => {
  it("tells flat items from blocks by their models", () => {
    const models = {
      "item/stick": { parent: "minecraft:item/generated", textures: { layer0: "minecraft:item/stick" } },
      "block/stairs": { parent: "block/block", elements: [], display: { gui: { rotation: [30, 135, 0] } } },
      "create:block/step": { parent: "block/stairs" },
    };
    expect(describe("item/stick", models)).toMatchObject({ shaped: false, layers: ["item/stick"] });
    expect(describe("create:block/step", models)).toMatchObject({ shaped: true, layers: [], turn: [30, 135, 0] });
  });

  it("shows the top, and the north side to the right", () => {
    const turn = [30, 225, 0];
    const top = project([0.5, 1, 0.5], turn);
    const north = project([0.5, 0.5, 0], turn);
    expect(top[1]).toBeLessThan(0);
    expect(top[2]).toBeGreaterThan(0);
    expect(north[0]).toBeGreaterThan(0);
    expect(north[2]).toBeGreaterThan(0);
  });
});
