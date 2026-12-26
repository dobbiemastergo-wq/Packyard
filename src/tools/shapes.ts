export type Shape = "circle" | "sphere" | "dome";
export type Fill = "outline" | "filled";

/** Blocks seen from above: rows of columns, true where a block goes. */
export type Layer = boolean[][];

export const biggest = 128;

/**
 * The layers of a shape, from the bottom up. A circle is one layer. `depth` is only used by
 * circles, for ovals.
 */
export function layers(shape: Shape, width: number, depth: number, fill: Fill): Layer[] {
  const deep = shape === "circle" ? depth : width;
  const high = shape === "circle" ? 1 : shape === "sphere" ? width : Math.ceil(width / 2);
  const inside = (x: number, y: number, z: number) => {
    if (x < 0 || x >= width || z < 0 || z >= deep) return false;
    const dx = (x + 0.5) / (width / 2) - 1;
    const dz = (z + 0.5) / (deep / 2) - 1;
    let dy = 0;
    if (shape === "sphere") {
      if (y < 0 || y >= high) return false;
      dy = (y + 0.5) / (width / 2) - 1;
    } else if (shape === "dome") {
      if (y >= high) return false;
      // Below the floor counts as inside, so the dome is open underneath.
      dy = y < 0 ? 0 : (y + (width % 2 ? 0 : 0.5)) / (width / 2);
    }
    return dx * dx + dy * dy + dz * dz <= 1;
  };
  const edge = (x: number, y: number, z: number) =>
    !inside(x - 1, y, z) ||
    !inside(x + 1, y, z) ||
    !inside(x, y, z - 1) ||
    !inside(x, y, z + 1) ||
    (shape !== "circle" && (!inside(x, y - 1, z) || !inside(x, y + 1, z)));
  return Array.from({ length: high }, (_, y) =>
    Array.from({ length: deep }, (_, z) =>
      Array.from({ length: width }, (_, x) => inside(x, y, z) && (fill === "filled" || edge(x, y, z))),
    ),
  );
}

export function blocksIn(layer: Layer): number {
  return layer.reduce((sum, row) => sum + row.filter(Boolean).length, 0);
}

/** "3 stacks and 5", the way they are carried. */
export function stacks(blocks: number): string {
  const full = Math.floor(blocks / 64);
  const rest = blocks % 64;
  if (!full) return rest === 1 ? "1 block" : `${rest} blocks`;
  const words = full === 1 ? "1 stack" : `${full} stacks`;
  return rest ? `${words} and ${rest}` : words;
}
