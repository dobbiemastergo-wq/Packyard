import type { Arms } from "./api";
import { type Face, layout, mirrored, near, SIZE, type Spot, spotsOf } from "./layout";

/** A 64×64 image: red, green, blue and alpha for each pixel. */
export type Pixels = Uint8ClampedArray<ArrayBuffer>;
export type Colour = readonly [number, number, number];

export const blank = (): Pixels => new Uint8ClampedArray(SIZE * SIZE * 4);

export const toHex = (colour: Colour) =>
  `#${colour.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
export const fromHex = (hex: string): Colour => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];

export const colourAt = (pixels: Pixels, index: number): Colour | null =>
  pixels[index * 4 + 3]
    ? [pixels[index * 4], pixels[index * 4 + 1], pixels[index * 4 + 2]]
    : null;

function set(pixels: Pixels, index: number, colour: Colour | null) {
  pixels.set(colour ? [...colour, 255] : [0, 0, 0, 0], index * 4);
}

/**
 * Turns an imported image into a complete 64×64 skin, by the same rules as the
 * game: old 64×32 skins get a left arm and leg, and the body has no holes.
 */
export function complete(image: Uint8ClampedArray, width: number, height: number, arms?: Arms) {
  if (width !== SIZE || (height !== SIZE && height !== SIZE / 2)) {
    throw new Error("A skin has to be 64 by 64 pixels, or 64 by 32 for an old one");
  }
  const pixels = blank();
  pixels.set(image);
  if (height === SIZE / 2) upgrade(pixels);
  const shape = arms ?? (height === SIZE ? guessArms(pixels) : "classic");
  for (const spot of spotsOf(shape)) {
    if (spot?.part.layer === "base") pixels[spot.index * 4 + 3] = 255;
  }
  return { pixels, arms: shape };
}

/** Whether two skins look the same. Saving an image again can change it a tiny bit. */
export function sameLook(a: Pixels, b: Pixels) {
  for (let i = 0; i < a.length; i += 4) {
    const [seen, other] = [a[i + 3], b[i + 3]];
    if (Math.abs(seen - other) > 2) return false;
    for (let c = i; c < i + 3; c++) {
      if (Math.abs(a[c] * seen - b[c] * other) > 2 * 255) return false;
    }
  }
  return true;
}

/** Slim skins leave the last two columns of the right arm's strip empty. */
function guessArms(pixels: Pixels): Arms {
  return stripIsEmpty(pixels) ? "slim" : "classic";
}

function stripIsEmpty(pixels: Pixels) {
  for (let y = 20; y < 32; y++) {
    for (let x = 54; x < 56; x++) {
      if (pixels[(y * SIZE + x) * 4 + 3]) return false;
    }
  }
  return true;
}

function upgrade(pixels: Pixels) {
  for (const spot of spotsOf("classic")) {
    const { name, layer } = spot?.part ?? {};
    if (spot && layer === "base" && (name === "leftArm" || name === "leftLeg")) {
      const from = mirrored("classic", spot).index * 4;
      pixels.copyWithin(spot.index * 4, from, from + 4);
    }
  }
  // Some old skins have a solid block where the hat goes. The game hides it.
  const hat = spotsOf("classic").filter(
    (s) => s?.part.name === "head" && s.part.layer === "outer",
  ) as Spot[];
  if (hat.every((s) => pixels[s.index * 4 + 3] >= 128)) {
    for (const spot of hat) set(pixels, spot.index, null);
  }
}

/**
 * Changes which arms a skin is drawn for. Going to slim keeps every pixel, as
 * the game does. Going to classic widens arms that were drawn slim, since they
 * would have a gap otherwise.
 */
export function withArms(pixels: Pixels, arms: Arms): Pixels {
  const result = pixels.slice();
  if (arms === "slim" || !stripIsEmpty(pixels)) return result;
  const slim = layout("slim");
  layout("classic").forEach((part, i) => {
    if (part.name !== "rightArm" && part.name !== "leftArm") return;
    part.faces.forEach((face, j) => widen(pixels, slim[i].faces[j], result, face));
  });
  return result;
}

function widen(from: Pixels, source: Face, to: Pixels, target: Face) {
  for (let row = 0; row < target.h; row++) {
    for (let column = 0; column < target.w; column++) {
      // Repeats the middle column when the face became one wider.
      const across = source.w < target.w && column > 1 ? column - 1 : column;
      const start = ((source.y + row) * SIZE + source.x + across) * 4;
      to.set(
        from.subarray(start, start + 4),
        ((target.y + row) * SIZE + target.x + column) * 4,
      );
    }
  }
}

export type Tool = "draw" | "erase" | "fill" | "pick" | "lighten" | "darken";

export interface Brush {
  tool: Tool;
  colour: Colour;
  /** 1, 2 or 3. */
  size: number;
  mirror: boolean;
}

/** What each brush size reaches: one pixel, a plus, or a 3×3 square. */
const reach = [0, 1, Math.SQRT2];

/**
 * Applies a brush to one place, and returns whether anything changed. `done`
 * holds the pixels this stroke already changed, so that shading a pixel twice
 * in one stroke doesn't count double.
 */
export function apply(
  pixels: Pixels,
  arms: Arms,
  index: number,
  brush: Brush,
  done: Set<number>,
): boolean {
  const spot = spotsOf(arms)[index];
  if (!spot || brush.tool === "pick") return false;
  // The game has no see-through body, so only the outer layer can be erased.
  if (brush.tool === "erase" && spot.part.layer === "base") return false;

  const starts = brush.mirror ? [spot, mirrored(arms, spot)] : [spot];
  const targets = starts.flatMap((s) =>
    brush.tool === "fill" ? sameColour(pixels, arms, s) : near(arms, s, reach[brush.size - 1]),
  );
  let changed = false;
  for (const { index: at } of targets) {
    if (done.has(at)) continue;
    done.add(at);
    const before = colourAt(pixels, at);
    const after = paint(brush, before);
    if (String(before) === String(after)) continue;
    set(pixels, at, after);
    changed = true;
  }
  return changed;
}

function paint({ tool, colour }: Brush, before: Colour | null): Colour | null {
  switch (tool) {
    case "erase":
      return null;
    case "lighten":
    case "darken": {
      const towards = tool === "lighten" ? 255 : 0;
      const [r, g, b] = before ?? [];
      if (r === undefined || g === undefined || b === undefined) return null;
      const shade = (c: number) => Math.round(c + (towards - c) * 0.1);
      return [shade(r), shade(g), shade(b)];
    }
    default:
      return colour;
  }
}

/** Every pixel of the same colour connected to this one, around the whole box. */
function sameColour(pixels: Pixels, arms: Arms, start: Spot): Spot[] {
  const colour = String(colourAt(pixels, start.index));
  const found = new Map([[start.index, start]]);
  for (const spot of found.values()) {
    for (const next of near(arms, spot, 1)) {
      if (!found.has(next.index) && String(colourAt(pixels, next.index)) === colour) {
        found.set(next.index, next);
      }
    }
  }
  return [...found.values()];
}

/** The skin's most used colours, for the palette. */
export function coloursOf(pixels: Pixels, arms: Arms, most: number): Colour[] {
  const counts = new Map<string, { colour: Colour; count: number }>();
  for (const spot of spotsOf(arms)) {
    const colour = spot && colourAt(pixels, spot.index);
    if (!colour) continue;
    const entry = counts.get(toHex(colour)) ?? { colour, count: 0 };
    entry.count++;
    counts.set(toHex(colour), entry);
  }
  return [...counts.values()]
    .sort((a, b) => b.count - a.count)
    .slice(0, most)
    .map((e) => e.colour);
}

export interface Look {
  skin: string;
  hair: string;
  eyes: string;
  top: string;
  bottom: string;
  shoes: string;
}

/** A simple person in the chosen colours, to start painting from. */
export function person(look: Look, arms: Arms): Pixels {
  const pixels = blank();
  const colours = Object.fromEntries(
    Object.entries(look).map(([key, hex]) => [key, fromHex(hex)]),
  ) as unknown as Record<keyof Look, Colour>;
  for (const spot of spotsOf(arms)) {
    if (spot?.part.layer === "base") set(pixels, spot.index, personAt(spot, colours));
  }
  return pixels;
}

function personAt({ part, face, column, row }: Spot, look: Record<keyof Look, Colour>): Colour {
  const side = face.name !== "top" && face.name !== "bottom";
  switch (part.name) {
    case "head":
      if (face.name === "top" || face.name === "back") return look.hair;
      if (face.name === "bottom") return look.skin;
      if (face.name !== "front") {
        // Hair comes down further towards the back of the head.
        const fromBack = face.name === "right" ? column : 7 - column;
        return row < (fromBack < 4 ? 6 : 3) ? look.hair : look.skin;
      }
      if (row < 2 || (row === 2 && (column === 0 || column === 7))) return look.hair;
      if (row === 4 && (column === 1 || column === 6)) return [255, 255, 255];
      if (row === 4 && (column === 2 || column === 5)) return look.eyes;
      if (row === 6 && (column === 3 || column === 4)) return darker(look.skin);
      return look.skin;
    case "body":
      if (face.name === "front" && row === 0 && column > 2 && column < 5) return look.skin;
      return (side && row > 10) || face.name === "bottom" ? look.bottom : look.top;
    case "rightArm":
    case "leftArm":
      return (side && row > 3) || face.name === "bottom" ? look.skin : look.top;
    default:
      return (side && row > 9) || face.name === "bottom" ? look.shoes : look.bottom;
  }
}

const darker = (colour: Colour) => colour.map((c) => Math.round(c * 0.75)) as unknown as Colour;
