import { expect, it } from "vitest";
import { art } from "./art";
import { icons } from "./gameIcons";
import { structureNames } from "./words";

it("has an icon for every structure, out of the game and without it", () => {
  for (const kind of Object.keys(structureNames)) {
    expect(icons[kind], kind).toBeDefined();
    expect(art[kind], kind).toBeDefined();
  }
});
