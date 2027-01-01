// The letters and the signal bars come out of the player's own game, so that the
// list looks as it does there. Without a game, the app's font stands in.

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { dataUrl } from "../tools/dataUrl";

export interface Letter {
  picture: HTMLImageElement;
  /** Where it is on the picture, and how much of it is drawn. */
  cut: [number, number, number, number];
  /** In the game's pixels. */
  width: number;
  height: number;
  ascent: number;
  advance: number;
}

export interface GameFont {
  letters: Map<string, Letter>;
  /** Pictures of the signal bars, by names such as `ping_5`. */
  bars: Record<string, string>;
}

interface Page {
  picture: number[];
  chars: string[];
  height: number;
  ascent: number;
}

async function picture(bytes: number[]) {
  const image = new Image();
  image.src = await dataUrl(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
  await image.decode();
  return image;
}

/** A letter is as wide as what is filled in of its place. */
function letters(image: HTMLImageElement, page: Page, into: Map<string, Letter>) {
  const rows = page.chars.map((row) => [...row]);
  const cellW = Math.floor(image.width / (rows[0]?.length || 1));
  const cellH = Math.floor(image.height / (rows.length || 1));
  const canvas = document.createElement("canvas");
  canvas.width = image.width;
  canvas.height = image.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context || !cellW || !cellH) return;
  context.drawImage(image, 0, 0);
  const alpha = context.getImageData(0, 0, image.width, image.height).data;
  rows.forEach((row, y) =>
    row.forEach((char, x) => {
      if (char === "\0" || char === " " || into.has(char)) return;
      let used = cellW;
      const empty = (column: number) => {
        for (let line = 0; line < cellH; line++) {
          if (alpha[((y * cellH + line) * image.width + x * cellW + column) * 4 + 3]) return false;
        }
        return true;
      };
      while (used > 0 && empty(used - 1)) used--;
      if (!used) return;
      const scale = page.height / cellH;
      into.set(char, {
        picture: image,
        cut: [x * cellW, y * cellH, used, cellH],
        width: used * scale,
        height: page.height,
        ascent: page.ascent,
        advance: Math.floor(0.5 + used * scale) + 1,
      });
    }),
  );
}

const BARS = ["ping_1", "ping_2", "ping_3", "ping_4", "ping_5", "unreachable"];

async function load(): Promise<GameFont | null> {
  const names = BARS.map((name) => `gui/sprites/server_list/${name}`);
  const [pages, files] = await Promise.all([
    invoke<Page[]>("game_font"),
    invoke<Record<string, number[]>>("game_textures", { names }),
  ]);
  const all = new Map<string, Letter>();
  for (const page of pages ?? []) letters(await picture(page.picture), page, all);
  const bars: Record<string, string> = {};
  for (const [name, bytes] of Object.entries(files ?? {})) {
    bars[name.split("/").at(-1)!] = (await picture(bytes)).src;
  }
  return all.size ? { letters: all, bars } : null;
}

let loaded: GameFont | null = null;
let loading: Promise<GameFont | null> | undefined;

/** Null while it loads and without a game. */
export function useGameFont() {
  const [font, setFont] = useState(loaded);
  useEffect(() => {
    let current = true;
    loading ??= load().then(
      (found) => {
        // Without a game, another try later may find one.
        if (!found) loading = undefined;
        return (loaded = found);
      },
      () => {
        loading = undefined;
        return null;
      },
    );
    void loading.then((found) => current && setFont(found));
    return () => {
      current = false;
    };
  }, []);
  return font;
}
