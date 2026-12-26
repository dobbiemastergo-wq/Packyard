import { expect, test } from "vitest";
import { place } from "./OnlyArea";

test("reads a place the way the game shows it", () => {
  expect(place("120")).toBe(120);
  expect(place(" -20.5 ")).toBe(-21);
  expect(place("-3,2")).toBe(-4);
  for (const wrong of ["", "x", "1 2", "40000000", "1e3"]) expect(place(wrong)).toBeNull();
});
