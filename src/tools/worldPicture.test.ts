import { expect, it } from "vitest";
import { pictureOf } from "./worldPicture";

it("fits everything that was explored into one picture", () => {
  const near = pictureOf([[-1, 0], [0, 0], [9, 3]]);
  expect(near).toMatchObject({ left: -16, top: 0, width: 176, height: 64, bpp: 1, step: 1 });
  expect(near.tiles).toEqual([[-1, 0], [0, 0], [1, 0]]);
  const far = pictureOf([[0, 0], [9999, 0]]);
  expect(far.bpp).toBe(20);
  expect(far.step).toBe(8);
  expect(far.width).toBeLessThanOrEqual(8192);
});
