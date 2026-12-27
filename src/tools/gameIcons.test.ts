import { expect, it } from "vitest";
import { art } from "./art";
import { icons } from "./gameIcons";
import { shownUpTo, structureNames, zoomGroups } from "./words";

it("has an icon for every structure, out of the game and without it", () => {
  for (const kind of Object.keys(structureNames)) {
    expect(icons[kind], kind).toBeDefined();
    expect(art[kind], kind).toBeDefined();
  }
});

it("puts every structure in one zoom group, the further apart ones further out", () => {
  expect(zoomGroups.flatMap(([, kinds]) => kinds).sort()).toEqual(Object.keys(structureNames).sort());
  expect(shownUpTo("stronghold")).toBeGreaterThan(shownUpTo("village"));
  expect(shownUpTo("village")).toBeGreaterThan(shownUpTo("mineshaft"));
});
