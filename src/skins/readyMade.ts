// Skins and capes that come with Packyard. They are drawn here, so there is
// nothing to download and no one else's work in them.

import type { Arms } from "./api";
import { SIZE, type Spot, spotsOf } from "./layout";
import { blank, type Colour, fromHex, type Look, person, type Pixels } from "./pixels";

/** A colour for this pixel, or nothing to leave it as it is. */
type Detail = (spot: Spot) => string | undefined;

export interface ReadyMade {
  name: string;
  look: Look;
  detail?: Detail;
}

const front = ({ face, part }: Spot, name: Spot["part"]["name"]) =>
  part.name === name && face.name === "front";

export const readyMade: ReadyMade[] = [
  {
    name: "Explorer",
    look: { skin: "#e8b48c", hair: "#5b3a29", eyes: "#3f6b3a", top: "#b59a6a", bottom: "#5a4632", shoes: "#2c2118" },
    detail: (s) => {
      if (s.part.name === "head" && (s.face.name === "top" || s.row < 2)) return "#8a6b3f";
      if (s.part.name === "body" && s.face.name !== "top" && s.row === 9) return "#3a2a1c";
    },
  },
  {
    name: "Astronaut",
    look: { skin: "#c98f6b", hair: "#e8ecef", eyes: "#2f6f7e", top: "#e8ecef", bottom: "#d5dbe0", shoes: "#6b7378" },
    detail: (s) => {
      if (front(s, "body") && s.row > 2 && s.row < 6 && s.column > 1 && s.column < 6) return "#4f7394";
      if ((s.part.name === "rightArm" || s.part.name === "leftArm") && s.row > 8) return "#6b7378";
    },
  },
  {
    name: "Ninja",
    look: { skin: "#f1c9a5", hair: "#1d2326", eyes: "#1d2326", top: "#23272d", bottom: "#23272d", shoes: "#14171a" },
    detail: (s) => {
      if (s.part.name === "head" && !(s.face.name === "front" && (s.row === 3 || s.row === 4))) return "#23272d";
      if (s.part.name === "body" && s.face.name !== "top" && s.row === 8) return "#a33a3b";
    },
  },
  {
    name: "Knight",
    look: { skin: "#e8b48c", hair: "#8b949c", eyes: "#33506b", top: "#aab3ba", bottom: "#8b949c", shoes: "#454b50" },
    detail: (s) => {
      if (s.part.name === "head" && s.face.name === "front" && s.row === 3) return "#454b50";
      if (front(s, "body") && (s.column === 3 || s.column === 4)) return "#a33a3b";
    },
  },
  {
    name: "Lumberjack",
    look: { skin: "#e8b48c", hair: "#a35a2a", eyes: "#5b3a29", top: "#a33a3b", bottom: "#33506b", shoes: "#5a4632" },
    detail: (s) => {
      if (s.part.name === "body" || s.part.name.endsWith("Arm")) {
        if (s.face.name !== "bottom" && s.row < 4 && (s.row % 3 === 1 || s.column % 3 === 1)) return "#5a1f22";
      }
      if (front(s, "head") && s.row > 5) return "#a35a2a";
    },
  },
  {
    name: "Wizard",
    look: { skin: "#f1c9a5", hair: "#d8d8d4", eyes: "#5e3a66", top: "#3d2f6b", bottom: "#2b2446", shoes: "#1c2c3a" },
    detail: (s) => {
      if (s.part.name === "head" && (s.face.name === "top" || s.row < 2)) return "#3d2f6b";
      if (front(s, "head") && s.row > 5) return "#d8d8d4";
      if (front(s, "body") && (s.row * 5 + s.column * 3) % 13 === 0) return "#e3bf6b";
    },
  },
  {
    name: "Chef",
    look: { skin: "#8d5b3e", hair: "#2a2024", eyes: "#5b3a29", top: "#f0f0ee", bottom: "#3a3948", shoes: "#2c2118" },
    detail: (s) => {
      if (s.part.name === "head" && (s.face.name === "top" || s.row < 2)) return "#f7f7f5";
      if (front(s, "body") && s.row % 3 === 2 && (s.column === 2 || s.column === 5)) return "#454b50";
    },
  },
  {
    name: "Gardener",
    look: { skin: "#5c3a28", hair: "#2a2024", eyes: "#1d2326", top: "#e3bf6b", bottom: "#3f6b3a", shoes: "#6e3b2c" },
    detail: (s) => {
      if (front(s, "body") && s.row > 3 && s.column > 0 && s.column < 7) return "#3f6b3a";
      if (front(s, "body") && (s.column === 1 || s.column === 6)) return "#3f6b3a";
    },
  },
  {
    name: "Robot",
    look: { skin: "#9aa6ae", hair: "#6b7378", eyes: "#39c6d6", top: "#6b7378", bottom: "#454b50", shoes: "#23272d" },
    detail: (s) => {
      if (front(s, "head") && s.row === 6 && s.column > 1 && s.column < 6) return "#23272d";
      if (front(s, "body") && s.row === 3 && s.column > 1 && s.column < 6) return "#39c6d6";
    },
  },
  {
    name: "Sailor",
    look: { skin: "#e8b48c", hair: "#e3bf6b", eyes: "#2f6f7e", top: "#f0f0ee", bottom: "#2c3e63", shoes: "#14171a" },
    detail: (s) => {
      if (s.part.name === "body" && s.face.name !== "top" && s.row % 3 === 1) return "#2c3e63";
      if (s.part.name === "head" && (s.face.name === "top" || s.row === 0)) return "#f0f0ee";
    },
  },
];

export function draw({ look, detail }: ReadyMade, arms: Arms): Pixels {
  const pixels = person(look, arms);
  for (const spot of spotsOf(arms)) {
    if (spot?.part.layer !== "base") continue;
    const colour = detail?.(spot);
    if (colour) pixels.set(fromHex(colour), spot.index * 4);
  }
  return pixels;
}

/** The size of a cape's outside, in pixels. */
export const CAPE = { w: 10, h: 16 };

/** A cape of two colours, in the top half of an image as big as a skin. */
function cape(ground: string, mark: string, marked: (x: number, y: number) => boolean): Pixels {
  const pixels = blank();
  const [back, front] = [fromHex(ground), fromHex(mark)];
  const set = (x: number, y: number, colour: Colour) =>
    pixels.set([...colour, 255], (y * SIZE + x) * 4);
  // The whole box: its edges, its inside and, from (1, 1), its outside.
  for (let y = 0; y <= CAPE.h; y++) {
    for (let x = 0; x < CAPE.w * 2 + 2; x++) set(x, y, back);
  }
  for (let y = 0; y < CAPE.h; y++) {
    for (let x = 0; x < CAPE.w; x++) if (marked(x, y)) set(x + 1, y + 1, front);
  }
  return pixels;
}

export const capes: { name: string; pixels: () => Pixels }[] = [
  { name: "Red with a gold edge", pixels: () => cape("#a33a3b", "#e3bf6b", (x, y) => x === 0 || x === 9 || y === 15) },
  { name: "Night sky", pixels: () => cape("#1f2547", "#f2e9b0", (x, y) => (y * 7 + x * 3) % 17 === 0) },
  { name: "Stripes", pixels: () => cape("#2f6f7e", "#f0f0ee", (x, y) => (x + y) % 6 < 2) },
  { name: "Diamond", pixels: () => cape("#23272d", "#39c6d6", (x, y) => Math.abs(x - 4.5) + Math.abs(y - 7) < 5) },
];
