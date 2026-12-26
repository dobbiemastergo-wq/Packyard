import { type Own, seedTile, type View } from "./api";

export const CELLS = 128;
const AT_ONCE = 4;
const KEPT = 600;

export interface Tile {
  /** The biome of every cell, row by row. */
  ids: Uint8Array;
  /** Painted with the colours for `painted`. */
  picture?: HTMLCanvasElement;
  painted?: string;
}

/** Biomes that were worked out before, and the ones still to do. */
export class Tiles {
  private kept = new Map<string, Tile>();
  private busy = new Set<string>();
  private waiting: [string, View, Own, number, number, number][] = [];

  constructor(private redraw: () => void) {}

  private key(view: View, world: Own, scale: number, x: number, z: number) {
    return `${world?.join("/") ?? ""} ${view.minecraft} ${view.large} ${view.seed} ${view.dimension} ${scale} ${x} ${z}`;
  }

  get(view: View, world: Own, scale: number, x: number, z: number): Tile | undefined {
    return this.kept.get(this.key(view, world, scale, x, z));
  }

  /** What is needed now, the most wanted first. Anything asked for before is dropped. */
  want(view: View, world: Own, scale: number, places: [number, number][]) {
    this.waiting = places
      .map(([x, z]) => [this.key(view, world, scale, x, z), view, world, scale, x, z] as (typeof this.waiting)[number])
      .filter(([key]) => !this.kept.has(key) && !this.busy.has(key));
    this.next();
  }

  private next() {
    while (this.busy.size < AT_ONCE) {
      const job = this.waiting.shift();
      if (!job) return;
      const [key, view, world, scale, x, z] = job;
      this.busy.add(key);
      seedTile(view, world, scale, x, z)
        .then((data) => {
          this.kept.set(key, { ids: new Uint8Array(data) });
          if (this.kept.size > KEPT) this.kept.delete(this.kept.keys().next().value!);
          this.redraw();
        })
        // Past the edge of the world there is nothing to show.
        .catch(() => {})
        .finally(() => {
          this.busy.delete(key);
          this.next();
        });
    }
  }
}

/** Paints a tile, with every biome but `only` in grey if there is one. */
export function paint(tile: Tile, colours: string[], only: number | null): HTMLCanvasElement {
  const painted = `${only}`;
  if (tile.picture && tile.painted === painted) return tile.picture;
  const picture = tile.picture ?? document.createElement("canvas");
  picture.width = picture.height = CELLS;
  const context = picture.getContext("2d")!;
  const image = context.createImageData(CELLS, CELLS);
  tile.ids.forEach((id, i) => {
    let colour = parseInt((colours[id] ?? "#000000").slice(1), 16);
    if (only !== null && id !== only) {
      const light = ((colour >> 16) + ((colour >> 8) & 255) + (colour & 255)) / 3;
      const grey = Math.round(24 + light / 5);
      colour = (grey << 16) | (grey << 8) | grey;
    }
    image.data.set([colour >> 16, (colour >> 8) & 255, colour & 255, 255], i * 4);
  });
  context.putImageData(image, 0, 0);
  tile.picture = picture;
  tile.painted = painted;
  return picture;
}
