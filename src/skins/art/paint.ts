// Paints a ready-made skin from small drawings of each side of the body.
//
// A drawing is rows of letters, and each letter is a colour from the skin's
// legend: a material and how light it is. Darker shades lean towards blue and
// lighter ones towards yellow, and clothes get some folds and grain on top.

import type { Arms } from "../api";
import { type FaceName, type Layer, type PartName, type Spot, spotsOf } from "../layout";
import { blank, type Colour, fromHex, type Pixels } from "../pixels";

export interface Material {
  colour: string;
  /** How strong the grain is: 0 for smooth things like eyes, 1 for cloth. */
  grain?: number;
  /** How far the hue leans in shade and light. Skin and yellows need less. */
  lean?: number;
}

/** A material's name, and how many shades lighter (or darker) than itself. */
export type Ink = readonly [material: string, shade?: number];

/** Rows of letters, split by spaces. A dot leaves the pixel see-through. */
export interface Drawing {
  front?: string;
  back?: string;
  /** The outer side of an arm or leg, and both sides of the head and body. Its last column is the front. */
  side?: string;
  /** The inner side of an arm or leg, if it differs. Its first column is the front. */
  inside?: string;
  top?: string;
  bottom?: string;
}

export interface Art {
  materials: Record<string, Material>;
  inks: Record<string, Ink>;
  head: Drawing;
  body: Drawing;
  arm: Drawing;
  leg: Drawing;
  /** Only where the left arm or leg differs from the right one. */
  leftArm?: Drawing;
  leftLeg?: Drawing;
  /** The layer over each part: hair, hoods, hats, collars, cuffs, boots. */
  over: {
    head?: Drawing;
    body?: Drawing;
    arm?: Drawing;
    leg?: Drawing;
    leftArm?: Drawing;
    leftLeg?: Drawing;
  };
}

function hsl([r, g, b]: Colour): [number, number, number] {
  const [x, y, z] = [r / 255, g / 255, b / 255];
  const [high, low] = [Math.max(x, y, z), Math.min(x, y, z)];
  const light = (high + low) / 2;
  const span = high - low;
  if (!span) return [0, 0, light];
  const saturation = span / (1 - Math.abs(2 * light - 1));
  const sixth =
    high === x ? ((y - z) / span + 6) % 6 : high === y ? (z - x) / span + 2 : (x - y) / span + 4;
  return [sixth * 60, saturation, light];
}

function rgb(hue: number, saturation: number, light: number): Colour {
  const span = (1 - Math.abs(2 * light - 1)) * saturation;
  const channel = (n: number) => {
    const k = (n + hue / 30) % 12;
    return Math.round((light - (span / 2) * Math.max(-1, Math.min(k - 3, 9 - k, 1))) * 255);
  };
  return [channel(0), channel(8), channel(4)];
}

/** Turns a hue some degrees towards another, by the short way round. */
const towards = (hue: number, target: number, most: number) => {
  const gap = ((target - hue + 540) % 360) - 180;
  return (hue + Math.sign(gap) * Math.min(Math.abs(gap), most) + 360) % 360;
};

export function shade(colour: string, steps: number, lean = 7): Colour {
  const [hue, saturation, light] = hsl(fromHex(colour));
  const darker = steps < 0;
  const amount = Math.abs(steps);
  // Greys have no hue of their own, so they pick up a little of the light's.
  const grey = saturation < 0.08;
  const turned = grey ? (darker ? 230 : 45) : towards(hue, darker ? 250 : 55, amount * lean);
  const strength = grey ? saturation + amount * 0.025 : saturation + (darker ? 0.04 : -0.01) * amount;
  const bright = darker ? light * (1 - 0.13) ** amount : light + (1 - light) * (1 - 0.87 ** amount);
  return rgb(turned, Math.max(0, Math.min(1, strength)), Math.max(0, Math.min(1, bright)));
}

/** The same small unevenness every time for the same place. */
function noise(x: number, y: number) {
  const n = Math.imul(x * 374761393 + y * 668265263, 1274126177);
  return (((n ^ (n >>> 13)) >>> 0) % 1000) / 1000 - 0.5;
}

const leftOf: Partial<Record<PartName, PartName>> = { leftArm: "rightArm", leftLeg: "rightLeg" };

/** The letter a drawing has for one pixel. */
function letter(art: Art, spot: Spot, layer: Layer, arms: Arms): string {
  const { name } = spot.part;
  const from = layer === "base" ? art : art.over;
  const limb = name.endsWith("Arm") ? "arm" : name.endsWith("Leg") ? "leg" : (name as "head" | "body");
  const own = name === "leftArm" || name === "leftLeg" ? from[name] : undefined;
  const drawing = own ?? from[limb];
  if (!drawing) return ".";
  const mirrored = !own && name in leftOf;

  let face: FaceName = spot.face.name;
  let { column } = spot;
  let key: keyof Drawing;
  if (face === "right" || face === "left") {
    // Which of the two sides is away from the body.
    const outer = name.startsWith("left") ? "left" : "right";
    const isLimb = name.endsWith("Arm") || name.endsWith("Leg");
    key = isLimb && face !== outer && drawing.inside ? "inside" : "side";
    // Sides are drawn with the front last, insides with the front first.
    const frontLast = face === "right";
    const wantLast = key === "side";
    if (frontLast !== wantLast) column = spot.face.w - 1 - column;
  } else {
    key = face;
    if (mirrored) column = spot.face.w - 1 - column;
  }
  const rows = drawing[key]?.split(" ");
  const row = rows?.[spot.row];
  if (!row) return ".";
  // Slim arms leave out the second column of a four wide drawing.
  if (arms === "slim" && name.endsWith("Arm") && spot.face.w === 3 && row.length === 4) {
    return column === 0 ? row[0] : row[column + 1];
  }
  return row[column] ?? ".";
}

export function paint(art: Art, arms: Arms): Pixels {
  const pixels = blank();
  for (const spot of spotsOf(arms)) {
    if (!spot) continue;
    const { part, face, column, row, index } = spot;
    const mark = letter(art, spot, part.layer, arms);
    if (mark === ".") continue;
    const ink = art.inks[mark];
    if (!ink) throw new Error(`No colour for "${mark}" on ${part.name} ${face.name}`);
    const material = art.materials[ink[0]];
    const grain = material.grain ?? 1;
    const upright = face.name !== "top" && face.name !== "bottom";
    let steps = ink[1] ?? 0;
    // Light falls from above, and the edges of each box turn away from it.
    if (upright && part.name !== "head") {
      steps += (0.35 - (0.7 * row) / (face.h - 1)) * grain;
      if (column === 0 || column === face.w - 1) steps -= 0.25 * grain;
    }
    if (face.name === "top") steps += 0.25 * grain;
    if (face.name === "bottom") steps -= 0.7 * grain;
    steps += noise(index % 64, Math.floor(index / 64)) * 0.55 * grain;
    pixels.set([...shade(material.colour, steps, material.lean), 255], index * 4);
  }
  return pixels;
}
