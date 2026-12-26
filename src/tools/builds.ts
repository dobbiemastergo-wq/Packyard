import { invoke } from "@tauri-apps/api/core";

export interface Material {
  item: string;
  count: number;
  stack: number;
}

export interface Build {
  name: string;
  /** Wide, high and long. */
  size: [number, number, number];
  /** The first is air. */
  palette: string[];
  /** The same with what sets them apart, such as `oak_stairs[facing=east]`. */
  states: string[];
  /** By layer, then row, then column. Empty when the build is too big to draw. */
  blocks: number[];
  materials: Material[];
}

export const chooseBuild = () => invoke<Build | null>("choose_build");

/** "oak_stairs" as people write it. */
export function blockName(key: string): string {
  const words = key.replace(/^.*:/, "").replaceAll("_", " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** What to carry: "2 shulker boxes, 3 stacks and 5". */
export function amount(count: number, stack: number): string {
  const boxes = Math.floor(count / (27 * stack));
  const left = count % (27 * stack);
  // Things that don't stack are counted one by one.
  const stacks = stack === 1 ? 0 : Math.floor(left / stack);
  const rest = stack === 1 ? left : left % stack;
  const parts = [
    boxes ? `${boxes} shulker ${boxes === 1 ? "box" : "boxes"}` : "",
    stacks ? `${stacks} ${stacks === 1 ? "stack" : "stacks"}` : "",
    rest ? `${rest}` : "",
  ].filter(Boolean);
  return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}` : (parts[0] ?? "0");
}

/** The blocks of the lowest `layers` that can be seen, as [x, y, z, place in the palette]. */
export function visible(
  build: Build,
  layers: number,
  /** Whether a place in the palette hides what is behind it. */
  hides = (block: number) => !seeThrough(build.palette[block]),
): [number, number, number, number][] {
  const [wide, , long] = build.size;
  const high = Math.min(layers, build.size[1]);
  const at = (x: number, y: number, z: number) =>
    x < 0 || y < 0 || z < 0 || x >= wide || y >= high || z >= long ? 0 : build.blocks[(y * long + z) * wide + x];
  const found: [number, number, number, number][] = [];
  if (!build.blocks.length) return found;
  for (let y = 0; y < high; y++)
    for (let z = 0; z < long; z++)
      for (let x = 0; x < wide; x++) {
        const block = at(x, y, z);
        if (!block) continue;
        // Only one with air next to it, or a block that can be seen through.
        const open = (next: number) => !next || !hides(next);
        if (open(at(x - 1, y, z)) || open(at(x + 1, y, z)) || open(at(x, y - 1, z)) || open(at(x, y + 1, z)) || open(at(x, y, z - 1)) || open(at(x, y, z + 1)))
          found.push([x, y, z, block]);
      }
  return found;
}

const seeThrough = (name: string) => /glass|pane|door|fence|wall|slab|stairs|torch|leaves|water|sign|button|plate|rail|carpet|ladder|chain|lantern|bars/.test(name);
