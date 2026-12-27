import type { Point } from "./api";

/** In the order of the panel. */
export const structureNames: Record<string, string> = {
  village: "Village",
  outpost: "Pillager outpost",
  mansion: "Woodland mansion",
  camp: "Abandoned camp",
  desert: "Desert pyramid",
  jungle: "Jungle pyramid",
  igloo: "Igloo",
  hut: "Swamp hut",
  portal: "Ruined portal",
  stronghold: "Stronghold",
  mineshaft: "Mineshaft",
  city: "Ancient city",
  trial: "Trial chambers",
  trail: "Trail ruins",
  treasure: "Buried treasure",
  monument: "Ocean monument",
  oceanruin: "Ocean ruins",
  shipwreck: "Shipwreck",
  well: "Desert well",
  geode: "Amethyst geode",
  slime: "Slime chunks",
  fortress: "Nether fortress",
  bastion: "Bastion",
  fossil: "Nether fossil",
  netherportal: "Ruined portal",
  endcity: "End city",
  gateway: "End gateway",
};

/** Shown until someone chooses otherwise. The others are everywhere. */
export const hiddenAtFirst = [
  "portal",
  "mineshaft",
  "treasure",
  "oceanruin",
  "shipwreck",
  "well",
  "geode",
  "netherportal",
];

export function biomeName(key: string): string {
  const words = key.replaceAll("_", " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

const colours: Record<string, string> = {
  ocean: "#2f4daa",
  deep_ocean: "#22337f",
  cold_ocean: "#3556a8",
  deep_cold_ocean: "#27407f",
  frozen_ocean: "#8fa9d6",
  deep_frozen_ocean: "#6d86b8",
  lukewarm_ocean: "#356cbc",
  deep_lukewarm_ocean: "#28539a",
  warm_ocean: "#3f8fc4",
  river: "#4766dc",
  frozen_river: "#a5bdea",
  beach: "#e8dca0",
  snowy_beach: "#e9ead6",
  stony_shore: "#8f948f",
  plains: "#87b35a",
  sunflower_plains: "#9ebf50",
  meadow: "#7dbd7b",
  cherry_grove: "#f0aac8",
  forest: "#3f7f3f",
  flower_forest: "#5c9a54",
  birch_forest: "#5f8f5a",
  old_growth_birch_forest: "#6c9c66",
  dark_forest: "#2b5c31",
  pale_garden: "#9aa39a",
  jungle: "#478c28",
  sparse_jungle: "#64a03a",
  bamboo_jungle: "#5f9a1c",
  taiga: "#3d7062",
  snowy_taiga: "#55807a",
  old_growth_pine_taiga: "#4f6148",
  old_growth_spruce_taiga: "#42553f",
  swamp: "#566b45",
  mangrove_swamp: "#4a6b50",
  savanna: "#b3ad55",
  savanna_plateau: "#a89f5c",
  windswept_savanna: "#a7a04c",
  desert: "#eebd5a",
  badlands: "#c4683a",
  wooded_badlands: "#a96b45",
  eroded_badlands: "#d97a45",
  snowy_plains: "#d8e4e8",
  ice_spikes: "#b8dbe8",
  snowy_slopes: "#e3e9ec",
  grove: "#b9cec9",
  frozen_peaks: "#c9d6ee",
  jagged_peaks: "#d5d9de",
  stony_peaks: "#7f8481",
  windswept_hills: "#6f7f6f",
  windswept_forest: "#587058",
  windswept_gravelly_hills: "#83877f",
  mushroom_fields: "#8a6b8f",
  dripstone_caves: "#8c7361",
  lush_caves: "#6a9140",
  deep_dark: "#10323a",
  nether_wastes: "#8a3b36",
  crimson_forest: "#a32634",
  warped_forest: "#1f7a72",
  soul_sand_valley: "#6b5545",
  basalt_deltas: "#5c5a60",
  the_end: "#c9c78a",
  end_highlands: "#d8d69c",
  end_midlands: "#bcbb80",
  end_barrens: "#9d9c6c",
  small_end_islands: "#6e6d52",
  the_void: "#14141c",
};

/** Versions before 1.18 have other names for some, which get a colour of their own. */
export function biomeColour(key: string): string {
  if (colours[key]) return colours[key];
  let hash = 0;
  for (const letter of key) hash = (hash * 31 + letter.charCodeAt(0)) % 360;
  return hslToHex(hash, 0.35, 0.45);
}

function hslToHex(h: number, s: number, l: number): string {
  const channel = (n: number) => {
    const k = (n + h / 30) % 12;
    const value = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(value * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${channel(0)}${channel(8)}${channel(4)}`;
}

const WAYS = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];

/** Such as "310 blocks north-east". In Minecraft north is towards lower Z. */
export function wayTo([x, z]: Point, [fromX, fromZ]: Point): string {
  const away = Math.round(Math.hypot(x - fromX, z - fromZ));
  if (away === 0) return "right here";
  const turn = Math.atan2(x - fromX, fromZ - z) / (Math.PI / 4);
  return `${away.toLocaleString("en")} blocks ${WAYS[(Math.round(turn) + 8) % 8]}`;
}

/** The smallest cells that still are about a pixel wide or more. */
export function scaleFor(blocksPerPixel: number): number {
  return [4, 16, 64, 256].find((scale) => scale >= blocksPerPixel / 1.5) ?? 256;
}

/**
 * How far out each structure still shows, in blocks in one pixel: the further apart they are and
 * the more they are looked for, the further out. Slime chunks are one too.
 */
export const zoomGroups: [number, string[]][] = [
  [Infinity, ["stronghold"]],
  [32, ["mansion"]],
  [16, ["village", "monument", "city", "endcity"]],
  [10, ["outpost", "desert", "jungle", "igloo", "hut", "fortress", "bastion"]],
  // Trial chambers are common and deep down, so they wait with the small things.
  [6, ["trial", "camp", "portal", "netherportal", "trail", "shipwreck", "oceanruin", "gateway"]],
  [3, ["mineshaft", "treasure", "well"]],
  [2, ["slime"]],
  // Every few chunks, so only close up.
  [1.2, ["geode", "fossil"]],
];

export const shownUpTo = (kind: string): number => zoomGroups.find(([, kinds]) => kinds.includes(kind))?.[0] ?? 3;

/** What can be found in some structures, by what it is worked out for. */
export const prizes: Record<string, { name: string; icon: string; dimension: string }> = {
  endcity: { name: "Elytra", icon: "elytra", dimension: "end" },
  desert: { name: "Enchanted golden apple", icon: "apple", dimension: "overworld" },
};

/** What a structure's popup says of its prize. Nothing where it can't be worked out. */
export function prizeText(kind: string, count: number | null | undefined): string | undefined {
  if (count == null) return;
  if (kind === "endcity") return count ? "Has an End ship with an elytra." : "No End ship, so no elytra.";
  if (!count) return "No enchanted golden apples in its chests.";
  return `${count} enchanted golden apple${count === 1 ? "" : "s"} in its chests.`;
}
