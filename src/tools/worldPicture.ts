import type { Point } from "./api";

/** The most pixels a picture is wide or high. */
const LARGEST = 8192;
/** Cells on each side of a tile, as the app's core cuts them. */
const CELLS = 128;

/** What a picture of all these chunks is made of. */
export function pictureOf(chunks: Point[]) {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const [x, z] of chunks) {
    left = Math.min(left, x * 16);
    top = Math.min(top, z * 16);
    right = Math.max(right, x * 16 + 16);
    bottom = Math.max(bottom, z * 16 + 16);
  }
  /** Blocks in a pixel. */
  const bpp = Math.max(1, Math.ceil(Math.max(right - left, bottom - top) / LARGEST));
  const step = Math.min(bpp, 8);
  const span = CELLS * step;
  /** Only the tiles that something of the world is on. */
  const tiles = new Map<string, Point>();
  for (const [x, z] of chunks) {
    const tile: Point = [Math.floor((x * 16) / span), Math.floor((z * 16) / span)];
    tiles.set(tile.join(), tile);
  }
  return {
    left,
    top,
    width: Math.ceil((right - left) / bpp),
    height: Math.ceil((bottom - top) / bpp),
    bpp,
    step,
    span,
    tiles: [...tiles.values()],
  };
}
