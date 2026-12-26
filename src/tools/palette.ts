import type { Preset, Tier } from "./mapBlocks";

// Full blocks and the colour they look on the whole, more or less.
const list = (tier: Tier, all: string): [string, string, Tier][] =>
  all.split(",").map((one) => {
    const [block, colour] = one.trim().split(" ");
    return [block, `#${colour}`, tier];
  });

export const blocks = [
  ...list("farm", `white_wool e9ecec, light_gray_wool 8e8e86, gray_wool 3e4447, black_wool 141519, brown_wool 724728,
    red_wool a12722, orange_wool f07613, yellow_wool f8c527, lime_wool 70b919, green_wool 546d1b, cyan_wool 158991,
    light_blue_wool 3aafd9, blue_wool 35399d, purple_wool 792aac, magenta_wool bd44b3, pink_wool ed8dac,
    oak_planks a2834f, spruce_planks 725530, birch_planks c0af79, jungle_planks a07351, acacia_planks a85a32,
    dark_oak_planks 432b14, mangrove_planks 763631, cherry_planks e3b3ad, bamboo_planks c3ad50, crimson_planks 653147,
    warped_planks 2b6963, oak_log 6d5533, spruce_log 3b2611, birch_log d8d7d2, stripped_oak_log b19056,
    stripped_spruce_log 745a34, stripped_birch_log c5b076, stripped_cherry_log d79194, cobblestone 7f7f7f,
    mossy_cobblestone 6e775f, stone 7e7e7e, smooth_stone 9e9e9e, stone_bricks 7a7979, moss_block 596e2d,
    snow_block f9fefe, packed_ice 8db4fa, hay_block a68b0c, pumpkin c57618, melon 729020, mushroom_stem cbc4b9,
    honeycomb_block e5941d, warped_wart_block 167879, nether_wart_block 720202, iron_block dcdcdc, bone_block d1ceb3`),
  ...list("survival", `dirt 866043, coarse_dirt 77553b, podzol 5c3f18, mud 3c393c, packed_mud 8e6a4f, mud_bricks 89674f,
    clay a0a6b3, sand dbcfa3, red_sand be6621, sandstone d8cb9b, red_sandstone b5621f, gravel 837f7e,
    granite 956755, polished_granite 9a6a59, diorite bcbcbc, polished_diorite c0c1c2, andesite 888888,
    polished_andesite 848685, deepslate 505053, cobbled_deepslate 4d4d50, deepslate_bricks 464647, tuff 6c6d66,
    calcite dfe0dc, dripstone_block 866b5c, bricks 976152, netherrack 622626, nether_bricks 2c1619,
    blackstone 2a242a, polished_blackstone 35313a, basalt 49494e, end_stone dbdf9e, purpur_block a97da9,
    prismarine 639c97, prismarine_bricks 63ac9e, dark_prismarine 345c4b, quartz_block ebe5de, glowstone ac8354,
    copper_block c06b4f, oxidized_copper 52a284, amethyst_block 8562bf, obsidian 0f0b19, redstone_block af1805,
    coal_block 101010, terracotta 985e43, white_terracotta d1b2a1, light_gray_terracotta 876b62,
    gray_terracotta 392a24, black_terracotta 251710, brown_terracotta 4d3324, red_terracotta 8f3d2f,
    orange_terracotta a15325, yellow_terracotta ba8523, lime_terracotta 677535, green_terracotta 4c532a,
    cyan_terracotta 575b5b, light_blue_terracotta 716c8a, blue_terracotta 4a3c5b, purple_terracotta 764656,
    magenta_terracotta 95586d, pink_terracotta a24e4f, white_concrete cfd5d6, light_gray_concrete 7d7d73,
    gray_concrete 37393e, black_concrete 080a0f, brown_concrete 603c20, red_concrete 8e2121, orange_concrete e06101,
    yellow_concrete f1af15, lime_concrete 5ea919, green_concrete 495b24, cyan_concrete 157788,
    light_blue_concrete 2489c7, blue_concrete 2d2f8f, purple_concrete 64209c, magenta_concrete a9309f,
    pink_concrete d6658f, gold_block f6d03d, emerald_block 2acb58`),
  ...list("rare", `diamond_block 62ede4, lapis_block 1f438c, netherite_block 433d3f, sea_lantern acc8be,
    crying_obsidian 200a3c, sculk 0d1e24`),
];

const order: Tier[] = ["farm", "survival", "rare"];

export function rgb(colour: string): [number, number, number] {
  return [1, 3, 5].map((at) => parseInt(colour.slice(at, at + 2), 16)) as [number, number, number];
}

/** The blocks that look most like a colour. */
export function matching(colour: string, preset: Preset, count: number, looks: Record<string, string> = {}) {
  const [r, g, b] = rgb(colour);
  const far = (other: string) => {
    const [x, y, z] = rgb(other);
    const red = (r + x) / 2;
    return (2 + red / 256) * (r - x) ** 2 + 4 * (g - y) ** 2 + (2 + (255 - red) / 256) * (b - z) ** 2;
  };
  return blocks
    .filter(([, , tier]) => order.indexOf(tier) <= order.indexOf(preset))
    .map(([block, guess]) => ({ block, look: looks[block] ?? guess, far: far(looks[block] ?? guess) }))
    .sort((a, c) => a.far - c.far)
    .slice(0, count);
}

/** The colours a picture mostly has, the most used first. */
export function mainColours(data: ArrayLike<number>, count: number): string[] {
  // Put in boxes of much the same colour, then take the average of the fullest ones.
  const boxes = new Map<number, [number, number, number, number]>();
  for (let at = 0; at < data.length; at += 4) {
    if (data[at + 3] < 128) continue;
    const key = ((data[at] >> 5) << 6) | ((data[at + 1] >> 5) << 3) | (data[at + 2] >> 5);
    const box = boxes.get(key) ?? [0, 0, 0, 0];
    for (let c = 0; c < 3; c++) box[c] += data[at + c];
    box[3]++;
    boxes.set(key, box);
  }
  const found: number[][] = [];
  for (const box of [...boxes.values()].sort((a, b) => b[3] - a[3])) {
    const average = [0, 1, 2].map((c) => Math.round(box[c] / box[3]));
    // Shades of one that is already there say nothing new.
    if (found.every((other) => Math.hypot(...average.map((part, c) => part - other[c])) > 60)) found.push(average);
    if (found.length === count) break;
  }
  return found.map((one) => "#" + one.map((part) => part.toString(16).padStart(2, "0")).join(""));
}
