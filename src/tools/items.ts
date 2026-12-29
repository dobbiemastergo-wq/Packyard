// Draws items as the inventory shows them: flat ones as their picture, blocks from their model.

import { shapeOf, type Face, type Json, type Vec } from "./models";

/** As the app sends it: the model of each item, those models and their pictures. */
export interface ItemIcons {
  items: Record<string, string>;
  models: Record<string, Json>;
  textures: Record<string, number[]>;
}

const plain = (name: string) => name.replace(/^minecraft:/, "");

/** What a model takes over from the ones it builds on. */
export function describe(model: string, models: Record<string, Json>) {
  const textures: Record<string, string> = {};
  let shaped = false;
  let turn: number[] | undefined;
  for (let at: string | undefined = model, n = 0; at && n < 16; n++) {
    const found: Json = models[plain(at)];
    if (!found) break;
    for (const [key, value] of Object.entries<Json>(found.textures ?? {}))
      textures[key] ??= typeof value === "string" ? value : value.sprite;
    shaped ||= !!found.elements;
    turn ??= found.display?.gui?.rotation;
    at = found.parent;
  }
  const layers: string[] = [];
  for (let n = 0; !shaped && textures[`layer${n}`]; n++) layers.push(plain(textures[`layer${n}`]));
  return { shaped, layers, turn: turn ?? [30, 225, 0] };
}

/**
 * Where a point of a block is seen, turned and tipped as in the inventory: right, down and
 * how near, measured in blocks from the middle.
 */
export function project([x, y, z]: Vec, [tip, yaw]: number[]): Vec {
  const [a, b] = [(yaw * Math.PI) / 180, (tip * Math.PI) / 180];
  const [dx, dy, dz] = [x - 0.5, y - 0.5, z - 0.5];
  const side = dx * Math.cos(a) + dz * Math.sin(a);
  const deep = -dx * Math.sin(a) + dz * Math.cos(a);
  return [side, -(dy * Math.cos(b) - deep * Math.sin(b)), dy * Math.sin(b) + deep * Math.cos(b)];
}

const SIZE = 64;
/** A block takes this much of its square. */
const BLOCK = 40;
const shades = { up: 1, down: 0.5, north: 0.6, south: 0.6, east: 0.8, west: 0.8 };
/** Leaves and grass are grey in their pictures. */
const green = [121, 192, 90];

async function picture(bytes: number[]) {
  const image = new Image();
  const url = await new Promise<string>((resolve) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.readAsDataURL(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
  });
  image.src = url;
  await image.decode();
  return image;
}

function canvas(width: number, height: number) {
  const element = document.createElement("canvas");
  element.width = width;
  element.height = height;
  const context = element.getContext("2d")!;
  context.imageSmoothingEnabled = false;
  return [element, context] as const;
}

/** A picture, or a part of it, darker and coloured. */
function coloured(image: HTMLImageElement, rect: number[], colour: number[]) {
  const [element, context] = canvas(rect[2], rect[3]);
  const draw = () => context.drawImage(image, rect[0], rect[1], rect[2], rect[3], 0, 0, rect[2], rect[3]);
  draw();
  context.globalCompositeOperation = "multiply";
  context.fillStyle = `rgb(${colour.map(Math.round).join()})`;
  context.fillRect(0, 0, rect[2], rect[3]);
  context.globalCompositeOperation = "destination-in";
  draw();
  return element;
}

function drawFace(context: CanvasRenderingContext2D, face: Face, image: HTMLImageElement, turn: number[]) {
  const [, cut] = face.texture.split("@");
  // An animated picture is a strip of them, one under the other.
  const rect = cut?.split(",").map(Number) ?? [0, 0, image.width, Math.min(image.width, image.height)];
  const scale = cut ? [image.width / 64, image.height / 64] : [1, 1];
  const source = [rect[0] * scale[0], rect[1] * scale[1], rect[2] * scale[0], rect[3] * scale[1]];
  const to = face.corners.map((c) => project(c, turn).slice(0, 2).map((v) => SIZE / 2 + v * BLOCK));
  // Where each corner is on the picture, in its pixels.
  const from = face.uv.map(([u, v]) =>
    cut ? [u * 16 * scale[0], v * 16 * scale[1]] : [u * source[2], v * source[3]],
  );
  const [ax, ay] = [from[1][0] - from[0][0], from[1][1] - from[0][1]];
  const [bx, by] = [from[2][0] - from[0][0], from[2][1] - from[0][1]];
  const over = ax * by - bx * ay;
  if (!over) return;
  const [px, py] = [to[1][0] - to[0][0], to[1][1] - to[0][1]];
  const [qx, qy] = [to[2][0] - to[0][0], to[2][1] - to[0][1]];
  const a = (px * by - qx * ay) / over;
  const b = (py * by - qy * ay) / over;
  const c = (qx * ax - px * bx) / over;
  const d = (qy * ax - py * bx) / over;
  const shade = shades[face.side];
  const colour = (face.tinted ? green : [255, 255, 255]).map((v) => v * shade);
  context.save();
  context.beginPath();
  to.forEach(([x, y], i) => (i ? context.lineTo(x, y) : context.moveTo(x, y)));
  context.closePath();
  context.clip();
  context.transform(a, b, c, d, to[0][0] - a * from[0][0] - c * from[0][1], to[0][1] - b * from[0][0] - d * from[0][1]);
  context.drawImage(coloured(image, source, colour), 0, 0);
  context.restore();
}

/** Each item as the address of a picture. Those that can't be drawn are left out. */
export async function drawItems(all: ItemIcons): Promise<Record<string, string>> {
  const images = new Map<string, HTMLImageElement>();
  await Promise.all(
    Object.entries(all.textures).map(async ([name, bytes]) => {
      try {
        images.set(name, await picture(bytes));
      } catch {
        // A picture that a mod got wrong.
      }
    }),
  );
  const found: Record<string, string> = {};
  for (const [id, model] of Object.entries(all.items)) {
    const { shaped, layers, turn } = describe(model, all.models);
    const [element, context] = canvas(SIZE, SIZE);
    // The game draws these as creatures, so their models have no shape.
    const own = /^minecraft:((trapped_|ender_)?chest|(\w+_)?shulker_box|\w+_bed)$/.test(id);
    if (layers.length) {
      for (const layer of layers) {
        const image = images.get(layer);
        if (image) context.drawImage(image, 0, 0, image.width, Math.min(image.width, image.height), 0, 0, SIZE, SIZE);
      }
      if (!layers.some((layer) => images.has(layer))) continue;
    } else if (shaped || own) {
      const name = own ? plain(id) : "item";
      const shape = shapeOf(name, {
        states: { [name]: { variants: { "": { model } } } },
        models: all.models,
        textures: all.textures,
      });
      const near = (face: Face) =>
        face.corners.reduce((sum, c) => sum + project(c, turn)[2], 0) / face.corners.length;
      let drawn = 0;
      for (const face of [...(shape?.faces ?? [])].sort((a, b) => near(a) - near(b))) {
        const image = images.get(face.texture.split("@")[0]);
        if (!image) continue;
        drawFace(context, face, image, turn);
        drawn++;
      }
      if (!drawn) continue;
    } else {
      continue;
    }
    found[id] = element.toDataURL();
  }
  return found;
}
