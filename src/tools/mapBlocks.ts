// The blocks map art is made of, by the colour a map gives them.

/** How hard a block is to get a lot of. */
export type Tier = "farm" | "survival" | "rare";
export type Preset = Tier;
export type Kind = "blocks" | "carpet";

export const presets: [Preset, string, string][] = [
  ["farm", "Easy to farm", "Only blocks a farm or a tree keeps giving."],
  ["survival", "Survival", "Also what you can dig or gather plenty of."],
  ["rare", "Everything", "Also rare blocks, such as diamond."],
];

export type MapBlock = {
  /** As a block state, without `minecraft:`. */
  state: string;
  /** Which of the map's colours. */
  colour: number;
  tier: Tier;
  carpet?: boolean;
  /** Falls when nothing is under it. */
  falls?: boolean;
};

export const mapColours: Record<number, [number, number, number]> = {
  1: [127, 178, 56], 2: [247, 233, 163], 3: [199, 199, 199], 4: [255, 0, 0], 5: [160, 160, 255], 6: [167, 167, 167],
  7: [0, 124, 0], 8: [255, 255, 255], 9: [164, 168, 184], 10: [151, 109, 77], 11: [112, 112, 112], 13: [143, 119, 72],
  14: [255, 252, 245], 15: [216, 127, 51], 16: [178, 76, 216], 17: [102, 153, 216], 18: [229, 229, 51], 19: [127, 204, 25],
  20: [242, 127, 165], 21: [76, 76, 76], 22: [153, 153, 153], 23: [76, 127, 153], 24: [127, 63, 178], 25: [51, 76, 178],
  26: [102, 76, 51], 27: [102, 127, 51], 28: [153, 51, 51], 29: [25, 25, 25], 30: [250, 238, 77], 31: [92, 219, 213],
  32: [74, 128, 255], 33: [0, 217, 58], 34: [129, 86, 49], 35: [112, 2, 0], 36: [209, 177, 161], 37: [159, 82, 36],
  38: [149, 87, 108], 39: [112, 108, 138], 40: [186, 133, 36], 41: [103, 117, 53], 42: [160, 77, 78], 43: [57, 41, 35],
  44: [135, 107, 98], 45: [87, 92, 92], 46: [122, 73, 88], 47: [76, 62, 92], 48: [76, 50, 35], 49: [76, 82, 42],
  50: [142, 60, 46], 51: [37, 22, 16], 52: [189, 48, 49], 53: [148, 63, 97], 54: [92, 25, 29], 55: [22, 126, 134],
  56: [58, 142, 140], 57: [86, 44, 62], 58: [20, 180, 133], 59: [100, 100, 100], 60: [216, 175, 147], 61: [127, 167, 150],
};

const block = (colour: number, state: string, tier: Tier, more: Partial<MapBlock> = {}): MapBlock => ({ colour, state, tier, ...more });

const dyes: [string, number][] = [
  ["white", 8], ["orange", 15], ["magenta", 16], ["light_blue", 17], ["yellow", 18], ["lime", 19], ["pink", 20],
  ["gray", 21], ["light_gray", 22], ["cyan", 23], ["purple", 24], ["blue", 25], ["brown", 26], ["green", 27],
  ["red", 28], ["black", 29],
];
const terracotta: [string, number][] = [
  ["white", 36], ["orange", 37], ["magenta", 38], ["light_blue", 39], ["yellow", 40], ["lime", 41], ["pink", 42],
  ["gray", 43], ["light_gray", 44], ["cyan", 45], ["purple", 46], ["blue", 47], ["brown", 48], ["green", 49],
  ["red", 50], ["black", 51],
];

/** Within one colour, the first that may be used is taken. */
export const mapBlocks: MapBlock[] = [
  // Sheep and flowers: every dye grows again.
  ...dyes.map(([dye, colour]) => block(colour, `${dye}_wool`, "farm")),
  ...dyes.map(([dye, colour]) => block(colour, `${dye}_carpet`, "farm", { carpet: true })),
  block(27, "moss_carpet", "farm", { carpet: true }),
  block(1, "slime_block", "farm"),
  block(2, "birch_planks", "farm"),
  block(3, "mushroom_stem", "farm"),
  block(5, "packed_ice", "farm"),
  block(6, "iron_block", "farm"),
  block(7, "oak_leaves[persistent=true]", "farm"),
  block(10, "jungle_planks", "farm"),
  block(11, "cobblestone", "farm"),
  block(13, "oak_planks", "farm"),
  block(15, "acacia_planks", "farm"),
  block(18, "hay_block", "farm"),
  block(26, "dark_oak_planks", "farm"),
  block(27, "moss_block", "farm"),
  block(28, "mangrove_planks", "farm"),
  block(34, "spruce_planks", "farm"),
  block(36, "cherry_planks", "farm"),
  block(53, "crimson_planks", "farm"),
  block(54, "crimson_hyphae", "farm"),
  block(56, "warped_planks", "farm"),
  block(57, "warped_hyphae", "farm"),
  block(58, "warped_wart_block", "farm"),

  block(1, "grass_block", "survival"),
  block(2, "sandstone", "survival"),
  block(4, "redstone_block", "survival"),
  block(9, "clay", "survival"),
  block(14, "diorite", "survival"),
  block(30, "gold_block", "survival"),
  block(31, "prismarine_bricks", "survival"),
  block(33, "emerald_block", "survival"),
  block(35, "netherrack", "survival"),
  ...terracotta.map(([dye, colour]) => block(colour, `${dye}_terracotta`, "survival")),
  block(52, "crimson_nylium", "survival"),
  block(55, "warped_nylium", "survival"),
  block(59, "cobbled_deepslate", "survival"),
  block(60, "raw_iron_block", "survival"),
  block(61, "verdant_froglight", "survival"),
  ...dyes.map(([dye, colour]) => block(colour, `${dye}_concrete`, "survival")),

  block(31, "diamond_block", "rare"),
  block(32, "lapis_block", "rare"),
];

const order: Tier[] = ["farm", "survival", "rare"];

/** One block for every colour that the settings leave. */
export function choose(preset: Preset, kind: Kind, off: ReadonlySet<string>): MapBlock[] {
  const allowed = mapBlocks.filter(
    (b) => order.indexOf(b.tier) <= order.indexOf(preset) && !!b.carpet === (kind === "carpet") && !off.has(b.state),
  );
  const found = new Map<number, MapBlock>();
  for (const b of allowed) if (!found.has(b.colour)) found.set(b.colour, b);
  return [...found.values()];
}
