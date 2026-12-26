import { expect, test } from "vitest";
import { spotsOf } from "./layout";
import { capes, draw, readyMade } from "./readyMade";

test("every ready-made skin covers the whole body, and each is different", () => {
  for (const arms of ["classic", "slim"] as const) {
    const all = readyMade.map((skin) => draw(skin, arms));
    for (const pixels of all) {
      for (const spot of spotsOf(arms)) {
        if (spot?.part.layer === "base") expect(pixels[spot.index * 4 + 3]).toBe(255);
      }
    }
    expect(new Set(all.map(String)).size).toBe(readyMade.length);
  }
  expect(new Set(capes.map((c) => String(c.pixels()))).size).toBe(capes.length);
});
