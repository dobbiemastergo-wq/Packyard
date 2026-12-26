import type { Arms } from "./api";

// Where every pixel of a skin image sits on the player model. The preview, the
// painting tools and the image conversions all work from this one description.

/** The width and height of a skin image. */
export const SIZE = 64;

export type PartName = "head" | "body" | "rightArm" | "leftArm" | "rightLeg" | "leftLeg";
export type Layer = "base" | "outer";
export type FaceName = "top" | "bottom" | "right" | "front" | "left" | "back";
export type Vec = readonly [number, number, number];

export interface Face {
  name: FaceName;
  /** The face's rectangle in the image. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** The rectangle's top left corner on the box, measured from the box's centre. */
  origin: Vec;
  /** One pixel to the right and one pixel down in the image, on the box. */
  across: Vec;
  down: Vec;
}

export interface Part {
  name: PartName;
  layer: Layer;
  /** Width, height and depth in pixels. */
  size: Vec;
  /** The box's centre. The player faces +z and stands on y = 0, so their right is -x. */
  centre: Vec;
  faces: Face[];
}

export const partNames: PartName[] = [
  "head",
  "body",
  "rightArm",
  "leftArm",
  "rightLeg",
  "leftLeg",
];

/** Where each box starts in the image: for the skin itself, and for the layer over it. */
const corners: Record<PartName, Record<Layer, readonly [number, number]>> = {
  head: { base: [0, 0], outer: [32, 0] },
  body: { base: [16, 16], outer: [16, 32] },
  rightArm: { base: [40, 16], outer: [40, 32] },
  leftArm: { base: [32, 48], outer: [48, 48] },
  rightLeg: { base: [0, 16], outer: [0, 32] },
  leftLeg: { base: [16, 48], outer: [0, 48] },
};

function box(name: PartName, arms: Arms): { size: Vec; centre: Vec } {
  const arm = arms === "slim" ? 3 : 4;
  switch (name) {
    case "head":
      return { size: [8, 8, 8], centre: [0, 28, 0] };
    case "body":
      return { size: [8, 12, 4], centre: [0, 18, 0] };
    case "rightArm":
      return { size: [arm, 12, 4], centre: [-4 - arm / 2, 18, 0] };
    case "leftArm":
      return { size: [arm, 12, 4], centre: [4 + arm / 2, 18, 0] };
    // Like in the game, the legs sit slightly inwards and back, so that no two
    // surfaces are in exactly the same place.
    case "rightLeg":
      return { size: [4, 12, 4], centre: [-1.9, 6, -0.1] };
    case "leftLeg":
      return { size: [4, 12, 4], centre: [1.9, 6, -0.1] };
  }
}

export function faces([u, v]: readonly [number, number], [w, h, d]: Vec): Face[] {
  const [x, y, z] = [w / 2, h / 2, d / 2];
  const right: Vec = [1, 0, 0];
  const left: Vec = [-1, 0, 0];
  const lower: Vec = [0, -1, 0];
  const forward: Vec = [0, 0, 1];
  const backward: Vec = [0, 0, -1];
  const face = (
    name: FaceName,
    rect: [number, number, number, number],
    origin: Vec,
    across: Vec,
    down: Vec,
  ): Face => ({ name, x: rect[0], y: rect[1], w: rect[2], h: rect[3], origin, across, down });
  return [
    face("top", [u + d, v, w, d], [-x, y, -z], right, forward),
    face("bottom", [u + d + w, v, w, d], [-x, -y, -z], right, forward),
    face("right", [u, v + d, d, h], [-x, y, -z], forward, lower),
    face("front", [u + d, v + d, w, h], [-x, y, z], right, lower),
    face("left", [u + d + w, v + d, d, h], [x, y, z], backward, lower),
    face("back", [u + d + w + d, v + d, w, h], [x, y, -z], left, lower),
  ];
}

function build(arms: Arms): Part[] {
  return partNames.flatMap((name) =>
    (["base", "outer"] as const).map((layer) => {
      const { size, centre } = box(name, arms);
      return { name, layer, size, centre, faces: faces(corners[name][layer], size) };
    }),
  );
}

const layouts: Record<Arms, Part[]> = { classic: build("classic"), slim: build("slim") };
export const layout = (arms: Arms) => layouts[arms];

/** One pixel of the image and the place on the model it belongs to. */
export interface Spot {
  /** `y * SIZE + x`. */
  index: number;
  part: Part;
  face: Face;
  column: number;
  row: number;
}

function buildSpots(arms: Arms): (Spot | undefined)[] {
  const spots: (Spot | undefined)[] = new Array(SIZE * SIZE).fill(undefined);
  for (const part of layout(arms)) {
    for (const face of part.faces) {
      for (let row = 0; row < face.h; row++) {
        for (let column = 0; column < face.w; column++) {
          const index = (face.y + row) * SIZE + face.x + column;
          spots[index] = { index, part, face, column, row };
        }
      }
    }
  }
  return spots;
}

const spots = { classic: buildSpots("classic"), slim: buildSpots("slim") };
/** The spot for every pixel, or undefined where the image isn't used. */
export const spotsOf = (arms: Arms) => spots[arms];

/** A point on a face, in pixels from its top left corner, measured from the box's centre. */
export const pointOn = (face: Face, column: number, row: number): Vec => [
  face.origin[0] + face.across[0] * column + face.down[0] * row,
  face.origin[1] + face.across[1] * column + face.down[1] * row,
  face.origin[2] + face.across[2] * column + face.down[2] * row,
];

/**
 * The pixels of the same box within `reach` of this one, going around its
 * edges. A reach of 1 gives the pixels that share a side.
 */
export function near(arms: Arms, spot: Spot, reach: number): Spot[] {
  const from = pointOn(spot.face, spot.column + 0.5, spot.row + 0.5);
  const found: Spot[] = [];
  for (const face of spot.part.faces) {
    for (let row = 0; row < face.h; row++) {
      for (let column = 0; column < face.w; column++) {
        const to = pointOn(face, column + 0.5, row + 0.5);
        const distance = Math.hypot(to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        if (distance <= reach + 1e-6) {
          found.push(spots[arms][(face.y + row) * SIZE + face.x + column]!);
        }
      }
    }
  }
  return found;
}

const otherSide: Partial<Record<PartName | FaceName, PartName | FaceName>> = {
  rightArm: "leftArm",
  leftArm: "rightArm",
  rightLeg: "leftLeg",
  leftLeg: "rightLeg",
  right: "left",
  left: "right",
};

/** The same place on the other half of the player. */
export function mirrored(arms: Arms, spot: Spot): Spot {
  const name = otherSide[spot.part.name] ?? spot.part.name;
  const side = otherSide[spot.face.name] ?? spot.face.name;
  const part = layout(arms).find((p) => p.name === name && p.layer === spot.part.layer)!;
  const face = part.faces.find((f) => f.name === side)!;
  const column = face.w - 1 - spot.column;
  return spots[arms][(face.y + spot.row) * SIZE + face.x + column]!;
}
