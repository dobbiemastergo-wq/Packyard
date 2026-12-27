import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { dataUrl } from "./dataUrl";

/** A piece of a picture of the game, and where it goes in the icon, all in the game's pixels. */
interface Part {
  /** The names it may have, as they differ between versions. */
  from: string[];
  /** Left, top, width and height. */
  cut: [number, number, number, number];
  at: [number, number];
  /** Chests are stored upside down. */
  flipped?: boolean;
}

/** A whole item or block. Moving pictures are a strip, of which this takes the first. */
const whole = (name: string): Part[] => [{ from: [name], cut: [0, 0, 16, 16], at: [0, 0] }];

/** The front of the head of a villager, or of one of those who look like one, with its nose. */
const face = (from: string[], top = 0): Part[] => [
  { from, cut: [8, 8, 8, 10], at: [1, top] },
  { from, cut: [26, 2, 2, 4], at: [4, top + 7] },
];

const witch = ["entity/witch", "entity/witch/witch"];
const chest = ["entity/chest/normal"];

/** What stands for each structure. */
export const icons: Record<string, Part[]> = {
  village: face(["entity/villager/villager"]),
  outpost: face(["entity/illager/pillager"]),
  mansion: whole("item/totem_of_undying"),
  camp: whole("item/campfire"),
  desert: whole("block/chiseled_sandstone"),
  jungle: whole("block/mossy_cobblestone"),
  igloo: whole("item/snowball"),
  hut: [
    ...face(witch, 5),
    { from: witch, cut: [10, 74, 10, 2], at: [0, 4] },
    { from: witch, cut: [7, 83, 7, 4], at: [2, 0] },
  ],
  portal: whole("block/crying_obsidian"),
  stronghold: whole("item/ender_eye"),
  mineshaft: whole("item/minecart"),
  city: whole("item/soul_lantern"),
  trial: whole("item/trial_key"),
  trail: whole("item/brush"),
  treasure: [
    { from: chest, cut: [14, 33, 14, 10], at: [0, 4], flipped: true },
    { from: chest, cut: [14, 14, 14, 5], at: [0, 0], flipped: true },
    { from: chest, cut: [1, 1, 2, 4], at: [6, 3], flipped: true },
  ],
  monument: whole("item/trident"),
  oceanruin: whole("item/nautilus_shell"),
  shipwreck: whole("item/oak_boat"),
  well: whole("item/water_bucket"),
  geode: whole("item/amethyst_shard"),
  slime: whole("item/slime_ball"),
  fortress: whole("item/blaze_rod"),
  bastion: whole("item/gold_ingot"),
  fossil: whole("item/bone"),
  netherportal: whole("block/crying_obsidian"),
  endcity: whole("block/purpur_block"),
  // What some of them hold.
  elytra: whole("item/elytra"),
  apple: whole("item/golden_apple"),
  gateway: whole("item/ender_pearl"),
};

/** Puts an icon together, with a dark line of one pixel around it. */
function paint(parts: Part[], pictures: Map<string, HTMLImageElement>): string | undefined {
  const found = parts.map((part) => part.from.map((name) => pictures.get(name)).find(Boolean));
  if (found.some((picture) => !picture)) return;
  const wide = Math.max(...parts.map((p) => p.at[0] + p.cut[2]));
  const high = Math.max(...parts.map((p) => p.at[1] + p.cut[3]));
  // The bare heads are small, so they are enlarged. The rest is shown at one size.
  const side = high <= 11 ? high + 2 : Math.max(wide, high, 16) + 2;
  const canvas = () => {
    const element = document.createElement("canvas");
    element.width = element.height = side;
    return element;
  };
  const icon = canvas();
  const context = icon.getContext("2d")!;
  parts.forEach(({ cut: [x, y, w, h], at, flipped }, i) => {
    const left = Math.floor((side - wide) / 2) + at[0];
    const top = Math.floor((side - high) / 2) + at[1];
    context.save();
    context.translate(left, top + (flipped ? h : 0));
    context.scale(1, flipped ? -1 : 1);
    context.drawImage(found[i]!, x, y, w, h, 0, 0, w, h);
    context.restore();
  });

  const shadow = canvas();
  const dark = shadow.getContext("2d")!;
  dark.drawImage(icon, 0, 0);
  dark.globalCompositeOperation = "source-in";
  dark.fillStyle = "black";
  dark.fillRect(0, 0, side, side);
  const all = canvas();
  const last = all.getContext("2d")!;
  for (const x of [-1, 0, 1]) for (const y of [-1, 0, 1]) last.drawImage(shadow, x, y);
  last.drawImage(icon, 0, 0);
  return all.toDataURL();
}

async function load(): Promise<Record<string, string>> {
  const names = [...new Set(Object.values(icons).flatMap((parts) => parts.flatMap((part) => part.from)))];
  const files = await invoke<Record<string, number[]>>("game_textures", { names });
  const pictures = new Map<string, HTMLImageElement>();
  await Promise.all(
    Object.entries(files).map(async ([name, bytes]) => {
      const picture = new Image();
      picture.src = await dataUrl(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
      await picture.decode();
      pictures.set(name, picture);
    }),
  );
  return Object.fromEntries(
    Object.entries(icons).flatMap(([kind, parts]) => {
      const icon = paint(parts, pictures);
      return icon ? [[kind, icon]] : [];
    }),
  );
}

/** The icons by structure, empty while loading and without a game. */
export function useGameIcons(): Record<string, string> {
  const [found, setFound] = useState<Record<string, string>>({});
  useEffect(() => {
    // Without them the app's own drawings show, so there is nothing to report.
    load().then(setFound, () => {});
  }, []);
  return found;
}
