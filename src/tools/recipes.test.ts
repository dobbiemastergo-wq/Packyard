import { describe, expect, it } from "vitest";
import { matching, stationName } from "./recipes";

const item = (name: string, from = "Minecraft", craftable = true) => ({ id: name.toLowerCase().replace(/ /g, "_"), name, from, craftable });

describe("finding a recipe", () => {
  it("puts the closest names first, and finds by mod", () => {
    const items = [item("Chain"), item("Iron Chain"), item("Chainmail Boots", "Minecraft", false), item("Cogwheel", "Create")];
    expect(matching(items, "chain").map((i) => i.name)).toEqual(["Chain", "Chainmail Boots", "Iron Chain"]);
    expect(matching(items, "create cog").map((i) => i.name)).toEqual(["Cogwheel"]);
    expect(matching(items, "  ")).toHaveLength(4);
  });

  it("names what a recipe is made with", () => {
    expect(stationName("smelting")).toBe("Furnace");
    expect(stationName("create:mixing")).toBe("Create: mixing");
  });
});
