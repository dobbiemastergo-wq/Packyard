import { mapColours, type Kind, type MapBlock } from "./mapBlocks";

export type Shape = "flat" | "stepped";

/** How bright a map draws a block that is lower than, level with, or higher than the one north of it. */
const shades = [
  { step: -1, by: 180 },
  { step: 0, by: 220 },
  { step: 1, by: 255 },
];

export type Picture = { width: number; height: number; data: ArrayLike<number> };
export type Art = {
  width: number;
  height: number;
  /** For every pixel, by row: the block, and one down, level or one up. -1 where nothing goes. */
  blocks: Int16Array;
  steps: Int8Array;
  /** What it looks like on the map, as RGBA. */
  looks: Uint8ClampedArray<ArrayBuffer>;
};

type Choice = { block: number; step: number; rgb: [number, number, number] };

// Eyes see some channels better than others.
const apart = (r: number, g: number, b: number, to: [number, number, number]) => {
  const red = (r + to[0]) / 2;
  return (2 + red / 256) * (r - to[0]) ** 2 + 4 * (g - to[1]) ** 2 + (2 + (255 - red) / 256) * (b - to[2]) ** 2;
};

/** How much of what one pixel misses its neighbours make up for. */
const passedOn = 0.75;

/** Finds the map colour closest to each pixel. With `smooth`, mixes colours to get closer. */
export function makeArt(picture: Picture, blocks: MapBlock[], shape: Shape, smooth: boolean): Art {
  const { width, height, data } = picture;
  const choices: Choice[] = blocks.flatMap((b, i) =>
    shades
      .filter((s) => shape === "stepped" || s.step === 0)
      .map((s) => ({ block: i, step: s.step, rgb: mapColours[b.colour].map((c) => Math.floor((c * s.by) / 255)) as Choice["rgb"] })),
  );
  const art: Art = {
    width,
    height,
    blocks: new Int16Array(width * height).fill(-1),
    steps: new Int8Array(width * height),
    looks: new Uint8ClampedArray(width * height * 4),
  };
  if (!choices.length) return art;
  const wanted = Float32Array.from(data);
  const seen = new Map<number, Choice>();
  const nearest = (r: number, g: number, b: number) => {
    const key = (r << 16) | (g << 8) | b;
    let found = seen.get(key);
    if (!found) {
      let best = Infinity;
      for (const choice of choices) {
        const far = apart(r, g, b, choice.rgb);
        if (far < best) [best, found] = [far, choice];
      }
      seen.set(key, found!);
    }
    return found!;
  };
  for (let y = 0; y < height; y++) {
    // Every other row goes back, so what is passed on doesn't drift one way.
    const way = smooth && y % 2 ? -1 : 1;
    for (let n = 0; n < width; n++) {
      const x = way > 0 ? n : width - 1 - n;
      const at = y * width + x;
      // See-through parts of the picture stay empty.
      if (data[at * 4 + 3] < 128) continue;
      const want = [0, 1, 2].map((c) => Math.min(255, Math.max(0, Math.round(wanted[at * 4 + c]))));
      const choice = nearest(want[0], want[1], want[2]);
      art.blocks[at] = choice.block;
      art.steps[at] = choice.step;
      art.looks.set([...choice.rgb, 255], at * 4);
      if (!smooth) continue;
      // Floyd and Steinberg: what was missed goes to the pixels still to come. Not all of it,
      // or a colour that no block has trails on below a bright shape.
      for (let c = 0; c < 3; c++) {
        const missed = (want[c] - choice.rgb[c]) * passedOn;
        const next = x + way >= 0 && x + way < width;
        if (next) wanted[(at + way) * 4 + c] += (missed * 7) / 16;
        if (y + 1 === height) continue;
        const below = (at + width) * 4 + c;
        if (x - way >= 0 && x - way < width) wanted[below - way * 4] += (missed * 3) / 16;
        wanted[below] += (missed * 5) / 16;
        if (next) wanted[below + way * 4] += missed / 16;
      }
    }
  }
  return art;
}

export type Placed = {
  size: [number, number, number];
  /** The first is air. */
  palette: string[];
  /** By layer, then row, then column. */
  blocks: number[];
};

/** Under carpets and blocks that would fall. */
export const support = "cobblestone";
/** Higher than this doesn't fit in a world. */
export const tallest = 320;

/**
 * The blocks to place, north at the top of the picture. A row north of the picture gives the
 * first row its shade. Stepped art goes up and down from there, column by column.
 */
export function place(art: Art, blocks: MapBlock[], kind: Kind): Placed {
  const { width, height } = art;
  const long = height + 1;
  const columns = Array.from({ length: width }, (_, x) => {
    const heights = [0];
    for (let y = 0; y < height; y++) heights.push(heights[y] + art.steps[y * width + x]);
    const low = Math.min(...heights);
    return heights.map((h) => h - low);
  });
  const under = (b: MapBlock) => kind === "carpet" || !!b.falls || b.state.endsWith("_concrete_powder");
  const floor = blocks.some(under) ? 1 : 0;
  const high = Math.max(...columns.map((c) => Math.max(...c))) + 1 + floor;
  const palette = ["air", support, ...blocks.map((b) => b.state).filter((s) => s !== support)];
  const size: [number, number, number] = [width, high, long];
  const found = new Array<number>(width * high * long).fill(0);
  const put = (x: number, y: number, z: number, block: number) => (found[(y * long + z) * width + x] = block);
  for (let x = 0; x < width; x++) {
    // Only where the row south of it has a block to shade.
    if (art.blocks[x] >= 0) put(x, columns[x][0] + floor, 0, 1);
    for (let y = 0; y < height; y++) {
      const which = art.blocks[y * width + x];
      if (which < 0) continue;
      const h = columns[x][y + 1] + floor;
      put(x, h, y + 1, palette.indexOf(blocks[which].state));
      if (under(blocks[which])) put(x, h - 1, y + 1, 1);
    }
  }
  return { size, palette, blocks: found };
}

/** How many of each block, the most first. */
export function needed(placed: Placed): [string, number][] {
  const counts = new Array<number>(placed.palette.length).fill(0);
  for (const b of placed.blocks) counts[b]++;
  return placed.palette
    .map((state, i): [string, number] => [state.replace(/\[.*/, ""), counts[i]])
    .filter(([state, count]) => state !== "air" && count)
    .sort((a, b) => b[1] - a[1]);
}
