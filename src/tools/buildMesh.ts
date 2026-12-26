import * as THREE from "three";
import { blockColour } from "./blockColours";
import { visible, type Build } from "./builds";
import { dataUrl } from "./dataUrl";
import { box, parseState, shapeOf, sides, type Models, type Shape, type Side } from "./models";

/** Pixels on a side of each picture, as the game's own are. */
const TILE = 16;
/** Daylight on each side of a block, as the game shades it. */
const light: Record<Side, number> = { up: 1, down: 0.5, north: 0.8, south: 0.8, west: 0.6, east: 0.6 };

export type Look = {
  /** For each place in the build's palette. */
  shapes: (Shape | undefined)[];
  /** All pictures on one sheet. The first place is plain white. */
  sheet: HTMLCanvasElement;
  /** Pictures in one row of it. */
  columns: number;
  places: Map<string, number>;
  /** Pictures that can be seen through here and there, and ones that are glassy. */
  holes: Set<string>;
  glassy: Set<string>;
};

/** The colour that the game gives to what takes it from the biome, as in plains. */
function tint(name: string): string {
  if (name === "water") return "#3f76e4";
  if (name === "birch_leaves") return "#80a755";
  if (name === "spruce_leaves") return "#619961";
  if (name.endsWith("leaves") || name === "vine") return "#77ab2f";
  if (name === "lily_pad") return "#208030";
  if (name === "redstone_wire") return "#b00000";
  return "#91bd59";
}

function picture(bytes: number[]): Promise<HTMLImageElement | undefined> {
  return dataUrl(new Blob([new Uint8Array(bytes)], { type: "image/png" })).then(
    (url) =>
      new Promise((resolve) => {
        const image = new Image();
        image.onload = () => resolve(image);
        image.onerror = () => resolve(undefined);
        image.src = url;
      }),
  );
}

export async function loadLook(build: Build, models: Models): Promise<Look> {
  const shapes = build.states.map((state, i) => (i ? shapeOf(state, models) : undefined));
  // Some are a cut-out of a larger picture, as `name@left,top,wide,high`.
  const file = (name: string) => name.split("@")[0];
  const used = [...new Set(shapes.flatMap((s) => s?.faces.map((f) => f.texture) ?? []))].filter((t) => models.textures[file(t)]);
  const across = Math.ceil(Math.sqrt(used.length + 1));
  const sheet = document.createElement("canvas");
  sheet.width = sheet.height = THREE.MathUtils.ceilPowerOfTwo(across * TILE);
  const context = sheet.getContext("2d", { willReadFrequently: true })!;
  context.imageSmoothingEnabled = false;
  context.fillStyle = "white";
  context.fillRect(0, 0, TILE, TILE);
  const look: Look = { shapes, sheet, columns: across, places: new Map(), holes: new Set(), glassy: new Set() };
  const images = await Promise.all(used.map((name) => picture(models.textures[file(name)])));
  images.forEach((image, i) => {
    if (!image) return;
    const at = i + 1;
    const [x, y] = [(at % across) * TILE, Math.floor(at / across) * TILE];
    const rect = used[i].split("@")[1]?.split(",").map(Number);
    if (rect) {
      // Measured on a picture of 64, which a resource pack can make larger.
      const size = image.width / 64;
      const [left, top, wide, high] = rect;
      context.drawImage(image, left * size, top * size, wide * size, high * size, x, y, wide, high);
    } else {
      // Moving pictures are a strip of them. The first will do.
      context.drawImage(image, 0, 0, image.width, image.width, x, y, TILE, TILE);
    }
    look.places.set(used[i], at);
    const data = context.getImageData(x, y, rect?.[2] ?? TILE, rect?.[3] ?? TILE).data;
    for (let a = 3; a < data.length; a += 4) {
      if (data[a] < 250) look.holes.add(used[i]);
      if (data[a] > 10 && data[a] < 245) look.glassy.add(used[i]);
    }
  });
  return look;
}

/** The faces of every block that can be seen, as one shape for the solid and one for the glassy. */
export function buildMeshes(build: Build, layers: number, look: Look) {
  const [wide, high, long] = build.size;
  const across = look.sheet.width / TILE;
  const { columns } = look;
  const hides = look.shapes.map((s) => !!s?.full && s.faces.every((f) => !look.holes.has(f.texture)));
  const plain = box([0, 0, 0], [16, 16, 16], "");
  const lists = [0, 1].map(() => ({ positions: [] as number[], uvs: [] as number[], colours: [] as number[] }));
  const at = (x: number, y: number, z: number) =>
    x < 0 || y < 0 || z < 0 || x >= wide || y >= Math.min(layers, high) || z >= long ? 0 : build.blocks[(y * long + z) * wide + x];

  // A block that the game says nothing about is drawn as a full one.
  const covers = (block: number) => hides[block] || !look.shapes[block];
  for (const [x, y, z, block] of visible(build, layers, covers)) {
    const name = build.palette[block];
    const shape = look.shapes[block] ?? plain;
    const unknown = !look.shapes[block];
    for (const face of shape.faces) {
      if (face.cull) {
        const [dx, dy, dz] = sides[face.cull];
        const next = at(x + dx, y + dy, z + dz);
        // A full block hides it, and so does more of the same glass or water.
        if (next && (covers(next) || (build.palette[next] === name && (name === "water" || look.shapes[next]?.full)))) continue;
      }
      const place = look.places.get(face.texture);
      const list = lists[look.glassy.has(face.texture) ? 1 : 0];
      const colour = new THREE.Color();
      // Without a picture, the block's own colour.
      if (unknown || place === undefined) colour.setStyle(blockColour(parseState(name)[0]), THREE.LinearSRGBColorSpace);
      else if (face.tinted) colour.setStyle(tint(name), THREE.LinearSRGBColorSpace);
      else colour.setRGB(1, 1, 1);
      colour.multiplyScalar(light[face.side]);
      const corner = (i: number) => {
        const [cx, cy, cz] = face.corners[i];
        list.positions.push(x + cx - wide / 2, y + cy - high / 2, z + cz - long / 2);
        const spot = place ?? 0;
        // Just inside the picture, so that the one next to it never shows.
        const inside = (v: number) => Math.min(0.999, Math.max(0.001, v));
        const [u, v] = place === undefined ? [0.5, 0.5] : face.uv[i];
        list.uvs.push(((spot % columns) + inside(u)) / across, (Math.floor(spot / columns) + inside(v)) / across);
        list.colours.push(colour.r, colour.g, colour.b);
      };
      for (const i of [0, 1, 2, 0, 2, 3]) corner(i);
    }
  }

  const map = new THREE.CanvasTexture(look.sheet);
  map.flipY = false;
  map.magFilter = map.minFilter = THREE.NearestFilter;
  map.generateMipmaps = false;
  const parts = lists.map((list, glassy) => {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(list.positions, 3));
    geometry.setAttribute("uv", new THREE.Float32BufferAttribute(list.uvs, 2));
    geometry.setAttribute("color", new THREE.Float32BufferAttribute(list.colours, 3));
    const material = new THREE.MeshBasicMaterial({
      map,
      vertexColors: true,
      transparent: !!glassy,
      depthWrite: !glassy,
      alphaTest: glassy ? 0 : 0.5,
    });
    return new THREE.Mesh(geometry, material);
  });
  return {
    all: parts,
    dispose: () => {
      for (const mesh of parts) {
        mesh.geometry.dispose();
        mesh.material.dispose();
      }
      map.dispose();
    },
  };
}
