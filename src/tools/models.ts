// The game's block models as flat faces, the way Minecraft puts them together.

export type Json = any; // eslint-disable-line @typescript-eslint/no-explicit-any

export type Models = { states: Record<string, Json>; models: Record<string, Json>; textures: Record<string, number[]> };

export type Vec = [number, number, number];
export type Side = "down" | "up" | "north" | "south" | "west" | "east";

export type Face = {
  /** Top left, bottom left, bottom right and top right as seen from outside, in blocks. */
  corners: Vec[];
  /** Of each corner, from the top left of the picture, 1 being all of it. */
  uv: [number, number][];
  texture: string;
  /** Hidden when a full block is on this side. */
  cull?: Side;
  side: Side;
  tinted: boolean;
};

export type Shape = {
  faces: Face[];
  /** Fills its whole place, so it hides what is behind it if its pictures do. */
  full: boolean;
};

export const sides: Record<Side, Vec> = {
  down: [0, -1, 0],
  up: [0, 1, 0],
  north: [0, 0, -1],
  south: [0, 0, 1],
  west: [-1, 0, 0],
  east: [1, 0, 0],
};

const plain = (name: string) => name.replace(/^minecraft:/, "");

/** `oak_stairs[facing=east]` as its name and what sets it apart. */
export function parseState(state: string): [string, Record<string, string>] {
  const [name, rest = ""] = state.split("[");
  const pairs = rest.replace("]", "").split(",").filter(Boolean);
  return [plain(name), Object.fromEntries(pairs.map((p) => p.split("=")))];
}

function holds(when: Json, properties: Record<string, string>): boolean {
  if (when.OR) return when.OR.some((w: Json) => holds(w, properties));
  if (when.AND) return when.AND.every((w: Json) => holds(w, properties));
  return Object.entries(when).every(([key, value]) => String(value).split("|").includes(properties[key]));
}

/** The models that make up a block in this state. */
export function pick(blockstate: Json, properties: Record<string, string>): Json[] {
  const first = (apply: Json) => (Array.isArray(apply) ? apply[0] : apply);
  if (blockstate.multipart)
    return blockstate.multipart.filter((p: Json) => !p.when || holds(p.when, properties)).map((p: Json) => first(p.apply));
  const variants: [string, Json][] = Object.entries(blockstate.variants ?? {});
  const fits = ([key]: [string, Json]) =>
    key.split(",").every((pair) => {
      const [name, value] = pair.split("=");
      // A file doesn't have to say what is as it was placed.
      return !value || properties[name] === undefined || properties[name] === value;
    });
  const found = variants.find(fits) ?? variants[0];
  return found ? [first(found[1])] : [];
}

/** A model with everything that it takes over from the ones it builds on. */
function resolve(name: string, models: Record<string, Json>) {
  const textures: Record<string, string> = {};
  let elements: Json[] | undefined;
  for (let at: string | undefined = plain(name), n = 0; at && n < 16; n++) {
    const model: Json = models[at];
    if (!model) break;
    for (const [key, value] of Object.entries<Json>(model.textures ?? {}))
      textures[key] ??= typeof value === "string" ? value : value.sprite;
    elements ??= model.elements;
    at = model.parent && plain(model.parent);
  }
  const texture = (ref: string) => {
    for (let n = 0; ref?.startsWith("#") && n < 16; n++) ref = textures[ref.slice(1)];
    return ref ? plain(ref) : "";
  };
  return { elements: elements ?? [], texture, particle: texture("#particle") };
}

/** Turns a point around an axis through a middle. */
function turn([x, y, z]: Vec, axis: string, degrees: number, [mx, my, mz]: Vec): Vec {
  const a = (degrees * Math.PI) / 180;
  const [c, s] = [Math.cos(a), Math.sin(a)];
  const [dx, dy, dz] = [x - mx, y - my, z - mz];
  const to: Vec =
    axis === "x" ? [dx, dy * c - dz * s, dy * s + dz * c] : axis === "y" ? [dx * c + dz * s, dy, -dx * s + dz * c] : [dx * c - dy * s, dx * s + dy * c, dz];
  return [to[0] + mx, to[1] + my, to[2] + mz];
}

function facing([x, y, z]: Vec): Side {
  const [ax, ay, az] = [Math.abs(x), Math.abs(y), Math.abs(z)];
  if (ay >= ax && ay >= az) return y > 0 ? "up" : "down";
  return ax >= az ? (x > 0 ? "east" : "west") : z > 0 ? "south" : "north";
}

/** The corners of one side of a box. */
function corners(side: Side, [a, b, c]: Vec, [d, e, f]: Vec): Vec[] {
  const all: Record<Side, Vec[]> = {
    north: [[d, e, c], [d, b, c], [a, b, c], [a, e, c]],
    south: [[a, e, f], [a, b, f], [d, b, f], [d, e, f]],
    west: [[a, e, c], [a, b, c], [a, b, f], [a, e, f]],
    east: [[d, e, f], [d, b, f], [d, b, c], [d, e, c]],
    up: [[a, e, c], [a, e, f], [d, e, f], [d, e, c]],
    down: [[a, b, f], [a, b, c], [d, b, c], [d, b, f]],
  };
  return all[side];
}

/** Where a point of a side is on a picture that lines up with the world. */
function onPicture(side: Side, [x, y, z]: Vec): [number, number] {
  const all: Record<Side, [number, number]> = {
    down: [x, 16 - z],
    up: [x, z],
    north: [16 - x, 16 - y],
    south: [x, 16 - y],
    west: [z, 16 - y],
    east: [16 - z, 16 - y],
  };
  return all[side];
}

const blocks = (p: Vec): Vec => [p[0] / 16, p[1] / 16, p[2] / 16];

/** A box with one picture, for what the game has no model of. */
export function box(from: Vec, to: Vec, texture: string): Shape {
  const faces = (Object.keys(sides) as Side[]).map((side) => ({
    corners: corners(side, from, to).map(blocks),
    uv: corners(side, from, to).map((p) => onPicture(side, p).map((v) => v / 16) as [number, number]),
    texture,
    side,
    tinted: false,
  }));
  const full = from.every((v) => v === 0) && to.every((v) => v === 16);
  return { faces: faces.map((f) => (full ? { ...f, cull: f.side } : f)), full };
}

/** How far something is turned to look a way, from how its model is made. */
const turned = (from: Side, to: string) => {
  const round = ["north", "east", "south", "west"];
  return ((round.indexOf(to) - round.indexOf(from) + 4) % 4) * 90;
};

/**
 * A side of a box with a cut-out of a picture: `rect` is left, top, wide and high
 * in pixels, and `at` the pixel of it that each corner gets.
 */
function cut(side: Side, from: Vec, to: Vec, sheet: string, rect: number[], at: [number, number][]): Face {
  return {
    corners: corners(side, from, to),
    uv: at.map(([u, v]) => [u / 16, v / 16]),
    texture: `${sheet}@${rect.join()}`,
    side,
    tinted: false,
  };
}

/** Faces made looking one way, turned to look another, and measured in blocks. */
function place(faces: Face[], angle: number): Face[] {
  const around = (p: Vec) => turn(p, "y", -angle, [8, 8, 8]);
  return faces.map((f) => ({
    ...f,
    corners: f.corners.map((p) => blocks(around(p))),
    side: facing(around(sides[f.side].map((v) => v + 8) as Vec).map((v) => v - 8) as Vec),
  }));
}

const upright = (w: number, h: number): [number, number][] => [[0, 0], [0, h], [w, h], [w, 0]];
const upsideDown = (w: number, h: number): [number, number][] => [[w, h], [w, 0], [0, 0], [0, h]];

/** Chests are drawn from one large picture, which the game has upside down. */
function chest(name: string, way: string): Shape {
  const sheet = `entity/chest/${name === "trapped_chest" ? "trapped" : name === "ender_chest" ? "ender" : "normal"}`;
  const part = (from: Vec, to: Vec, top: number, high: number) => [
    cut("up", from, to, sheet, [28, top, 14, 14], upright(14, 14)),
    cut("down", from, to, sheet, [14, top, 14, 14], upright(14, 14)),
    ...(["west", "north", "east", "south"] as Side[]).map((side, i) =>
      cut(side, from, to, sheet, [i * 14, top + 14, 14, high], upsideDown(14, high)),
    ),
  ];
  const latch = (Object.keys(sides) as Side[]).map((side) => cut(side, [7, 7, 15], [9, 11, 16], sheet, [1, 1, 2, 4], upright(2, 4)));
  const faces = [...part([1, 0, 1], [15, 10, 15], 19, 10), ...part([1, 10, 1], [15, 14, 15], 0, 4), ...latch];
  return { faces: place(faces, turned("south", way)), full: false };
}

/** Half a bed, with its head to the north until it is turned. */
function bed(name: string, properties: Record<string, string>, wood: string): Shape {
  const sheet = `entity/bed/${name.replace(/_bed$/, "")}`;
  const head = properties.part === "head";
  const top = head ? 0 : 22;
  const from: Vec = [0, 3, 0];
  const to: Vec = [16, 9, 16];
  const faces = [
    cut("up", from, to, sheet, [6, top + 6, 16, 16], upright(16, 16)),
    cut("west", from, to, sheet, [0, top + 6, 6, 16], [[6, 0], [0, 0], [0, 16], [6, 16]]),
    cut("east", from, to, sheet, [22, top + 6, 6, 16], [[0, 16], [6, 16], [6, 0], [0, 0]]),
    head
      ? cut("north", from, to, sheet, [6, top, 16, 6], upsideDown(16, 6))
      : cut("south", from, to, sheet, [22, top, 16, 6], upsideDown(16, 6)),
  ];
  const z = head ? 0 : 13;
  const planks = [
    ...box([0, 3, 0], [16, 9, 16], wood).faces.filter((f) => f.side === "down"),
    ...box([0, 0, z], [3, 3, z + 3], wood).faces,
    ...box([13, 0, z], [16, 3, z + 3], wood).faces,
  ].map((f) => ({ ...f, corners: f.corners.map((c) => c.map((v) => v * 16) as Vec) }));
  return { faces: place([...faces, ...planks], turned("north", properties.facing ?? "north")), full: false };
}

/** What the game draws as a creature rather than a block, more or less. */
function stand(name: string, properties: Record<string, string>, texture: string): Shape {
  if (/^(trapped_|ender_)?chest$/.test(name)) return chest(name, properties.facing ?? "north");
  if (name.endsWith("chest")) return box([1, 0, 1], [15, 14, 15], texture);
  if (name.endsWith("_bed")) return bed(name, properties, texture);
  if (name.endsWith("sign")) return box([0, 6, 7], [16, 14, 9], texture);
  if (name.endsWith("banner")) return box([2, 0, 7], [14, 16, 9], texture);
  if (name.endsWith("_head") || name.endsWith("_skull")) return box([4, 0, 4], [12, 8, 12], texture);
  return box([0, 0, 0], [16, 16, 16], texture);
}

/** The faces of a block in this state. Nothing if the game doesn't say. */
export function shapeOf(state: string, all: Models): Shape | undefined {
  const [name, properties] = parseState(state);
  if (name === "water" || name === "lava") {
    const liquid = box([0, 0, 0], [16, name === "water" ? 14 : 16, 16], `block/${name}_still`);
    return { full: name === "lava", faces: liquid.faces.map((f) => ({ ...f, cull: f.side, tinted: name === "water" })) };
  }
  const blockstate = all.states[name];
  if (!blockstate) return undefined;
  const faces: Face[] = [];
  let full = false;
  let particle = "";
  for (const use of pick(blockstate, properties)) {
    const model = resolve(use.model, all.models);
    particle ||= model.particle;
    const [rx, ry] = [use.x ?? 0, use.y ?? 0];
    const placed = (p: Vec) => turn(turn(p, "x", -rx, [8, 8, 8]), "y", -ry, [8, 8, 8]);
    for (const element of model.elements) {
      const { from, to, rotation } = element;
      full ||= !rotation && from.every((v: number) => v === 0) && to.every((v: number) => v === 16);
      for (const [key, face] of Object.entries<Json>(element.faces)) {
        const side = key as Side;
        let points = corners(side, from, to);
        const [u1, v1, u2, v2] = face.uv ?? [...onPicture(side, points[0]), ...onPicture(side, points[2])];
        const picture: [number, number][] = [[u1, v1], [u1, v2], [u2, v2], [u2, v1]];
        const by = (face.rotation ?? 0) / 90;
        let uv = points.map((_, i) => picture[(i + by) % 4]);
        if (rotation) {
          const stretch = rotation.rescale ? 1 / Math.cos((rotation.angle * Math.PI) / 180) : 1;
          const middle = rotation.origin as Vec;
          points = points.map((p) => {
            const wide = p.map((v, i) => ("xyz"[i] === rotation.axis ? v : middle[i] + (v - middle[i]) * stretch)) as Vec;
            return turn(wide, rotation.axis, rotation.angle, middle);
          });
        }
        points = points.map(placed);
        const now = facing(placed(sides[side].map((v) => v + 8) as Vec).map((v) => v - 8) as Vec);
        // Turned with the model, but the picture stays lined up with the world.
        if (use.uvlock && !rotation) uv = points.map((p) => onPicture(now, p));
        const cull = face.cullface && facing(placed(sides[face.cullface as Side].map((v) => v + 8) as Vec).map((v) => v - 8) as Vec);
        faces.push({
          corners: points.map(blocks),
          uv: uv.map(([u, v]) => [u / 16, v / 16]),
          texture: model.texture(face.texture),
          cull: cull || undefined,
          side: now,
          tinted: face.tintindex !== undefined,
        });
      }
    }
  }
  return faces.length ? { faces, full } : stand(name, properties, particle);
}
