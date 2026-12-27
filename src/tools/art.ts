/**
 * The icons of the structures: each is the structure itself, built small out of blocks and seen
 * from a corner, standing on the ground it is found on.
 *
 * A model is a list of boxes, `[x, y, z, wide, high, deep, colour]`, with y going up. A later
 * box takes the place of an earlier one, and a box without a colour carves out. The sides that
 * face the viewer are those at the highest x and z.
 */
type Box = [number, number, number, number, number, number, string?];

// Ground.
const grass = "#6aa63c";
const sand = "#e3d08c";
const snow = "#eef4f8";
const water = "#3d6fd6";
const podzol = "#7a5a34";
const rock = "#8a8d90";
const netherrack = "#7d3230";
const soulsand = "#5a4438";
const endstone = "#dfe0a0";
// Blocks.
const oak = "#b8905a";
const log = "#6b4f30";
const darkOak = "#4a2f1b";
const spruce = "#7a5732";
const cobble = "#8d8d8d";
const darkStone = "#55565a";
const glass = "#a8e0f0";
const sandstone = "#d9c27e";
const orange = "#d9782d";
const blue = "#3450b8";
const mossy = "#6f8a5a";
const vine = "#2f6b25";
const leaves = "#3f8a2e";
const obsidian = "#241539";
const crying = "#a63cf0";
const gold = "#ffd13f";
const lava = "#ff7a18";
const prismarine = "#63b3a0";
const darkPrismarine = "#2f6e62";
const lantern = "#e4f7e6";
const deepslate = "#3b3d45";
const sculk = "#0b2d36";
const soul = "#35e0e6";
const copper = "#c4704a";
const terracotta = "#a65a3c";
const amethyst = "#a577e6";
const calcite = "#e6e4dc";
const basalt = "#4a474d";
const slimeGreen = "#7ccf5a";
const netherBrick = "#4a2228";
const blackstone = "#35303a";
const bone = "#e8e2c8";
const purpur = "#ab7bab";
const bedrock = "#4b4b4b";

const ground = (colour: string): Box => [0, 0, 0, 9, 1, 9, colour];

/** A roof that steps in from both sides along z. */
const gable = (y: number, x: number, wide: number, z: number, deep: number, steps: number, colour: string): Box[] =>
  Array.from({ length: steps }, (_, i): Box => [x, y + i, z + i, wide, 1, deep - 2 * i, colour]);

const portal: Box[] = [
  ground(netherrack),
  [0, 1, 5, 3, 1, 3, lava],
  [1, 1, 3, 7, 2, 2, obsidian],
  [1, 3, 3, 2, 7, 2, obsidian],
  [6, 3, 3, 2, 4, 2, obsidian],
  [3, 8, 3, 3, 2, 2, obsidian],
  [3, 3, 3, 3, 5, 1, "#8b2fd0"],
  [1, 5, 4, 1, 2, 1, crying],
  [7, 4, 4, 1, 1, 1, crying],
  [4, 9, 4, 1, 1, 1, crying],
  [6, 1, 6, 2, 2, 2, obsidian],
  [7, 2, 7, 1, 1, 1, gold],
];

export const models: Record<string, Box[]> = {
  village: [
    ground(grass),
    [6, 1, 0, 2, 1, 9, "#b89c62"],
    [1, 1, 2, 5, 3, 5, oak],
    ...[[1, 2], [5, 2], [1, 6], [5, 6]].map(([x, z]): Box => [x, 1, z, 1, 3, 1, log]),
    [1, 1, 2, 5, 1, 5, cobble],
    [3, 1, 6, 1, 2, 1, darkOak],
    [5, 2, 4, 1, 1, 1, glass],
    ...gable(4, 0, 7, 1, 7, 4, "#a4472f"),
    [1, 4, 3, 5, 1, 3, oak],
    [1, 5, 4, 5, 1, 1, oak],
  ],
  outpost: [
    ground(grass),
    ...[[2, 2], [6, 2], [2, 6], [6, 6]].map(([x, z]): Box => [x, 1, z, 1, 5, 1, log]),
    [2, 1, 2, 5, 2, 5, cobble],
    [3, 1, 6, 1, 2, 1, darkStone],
    [1, 6, 1, 7, 1, 7, darkOak],
    ...[[1, 1], [7, 1], [1, 7], [7, 7], [4, 7], [7, 4]].map(([x, z]): Box => [x, 7, z, 1, 2, 1, log]),
    [1, 9, 1, 7, 1, 7, darkOak],
    [2, 10, 2, 5, 1, 5, darkStone],
    [8, 5, 4, 1, 4, 1, "#e8e8e8"],
    [8, 6, 4, 1, 2, 1, "#3a3f46"],
  ],
  mansion: [
    ground(grass),
    [0, 1, 1, 9, 5, 6, darkOak],
    [0, 1, 1, 9, 1, 6, cobble],
    ...[0, 4, 8].map((x): Box => [x, 2, 6, 1, 4, 1, log]),
    ...[1, 3, 5, 7].map((x): Box => [x, 4, 6, 1, 1, 1, glass]),
    [8, 2, 3, 1, 1, 2, glass],
    [8, 4, 3, 1, 1, 2, glass],
    [3, 1, 6, 3, 2, 1, "#2a180c"],
    [2, 1, 7, 5, 1, 1, cobble],
    ...gable(6, 0, 9, 0, 8, 3, "#33231a"),
    [3, 6, 4, 3, 2, 3, darkOak],
    [4, 6, 6, 1, 1, 1, glass],
    [3, 8, 4, 3, 1, 3, "#33231a"],
  ],
  camp: [
    ground(podzol),
    ...gable(1, 0, 6, 0, 8, 4, "#e2d2a8"),
    [0, 4, 3, 6, 1, 2, "#b9503c"],
    [5, 1, 2, 1, 2, 4, "#2a1c10"],
    [5, 3, 3, 1, 1, 2, "#2a1c10"],
    [6, 1, 7, 3, 1, 1, log],
    [7, 1, 6, 1, 1, 3, log],
    [7, 2, 7, 1, 2, 1, lava],
    [6, 2, 7, 1, 1, 1, lava],
    [8, 2, 7, 1, 1, 1, lava],
    [7, 4, 7, 1, 1, 1, gold],
  ],
  desert: [
    ground(sand),
    [0, 1, 0, 9, 2, 9, sandstone],
    [1, 3, 1, 7, 2, 7, sandstone],
    [2, 5, 2, 5, 1, 5, sandstone],
    [3, 6, 3, 3, 1, 3, sandstone],
    [4, 7, 4, 1, 1, 1, orange],
    ...[0, 6].flatMap((x): Box[] => [
      [x, 1, 6, 3, 7, 3, sandstone],
      [x + 1, 5, 8, 1, 2, 1, orange],
      [x + 1, 6, 8, 1, 1, 1, blue],
      [x, 8, 6, 3, 1, 3, orange],
    ]),
    [3, 1, 8, 3, 4, 1, sandstone],
    [4, 1, 8, 1, 2, 1, "#4a3a20"],
    [4, 4, 8, 1, 1, 1, blue],
  ],
  jungle: [
    ground(grass),
    [1, 1, 1, 7, 3, 7, mossy],
    [2, 4, 2, 5, 2, 5, cobble],
    [3, 6, 3, 3, 2, 3, mossy],
    [3, 1, 7, 3, 1, 2, cobble],
    [4, 1, 7, 1, 3, 1, "#1f2a18"],
    [7, 2, 3, 1, 2, 1, vine],
    [1, 2, 7, 1, 2, 1, vine],
    [6, 4, 6, 1, 2, 1, vine],
    [2, 3, 7, 1, 1, 1, vine],
    [0, 1, 7, 1, 4, 1, log],
    [0, 5, 6, 2, 2, 3, leaves],
  ],
  igloo: [
    ground(snow),
    [1, 1, 1, 6, 2, 6, snow],
    [2, 3, 2, 4, 1, 4, snow],
    [3, 4, 3, 2, 1, 2, snow],
    ...[[1, 1], [1, 6], [6, 1], [6, 6]].map(([x, z]): Box => [x, 1, z, 1, 2, 1]),
    [1, 2, 3, 6, 1, 1, "#c4d8e8"],
    [3, 1, 6, 3, 3, 3, snow],
    [3, 3, 8, 1, 1, 1],
    [5, 3, 8, 1, 1, 1],
    [4, 1, 8, 1, 2, 1, "#33465c"],
    [6, 2, 4, 1, 1, 1, gold],
  ],
  hut: [
    ground(water),
    [0, 0, 0, 3, 1, 4, "#4d6b3a"],
    ...[[2, 2], [6, 2], [2, 6], [6, 6]].map(([x, z]): Box => [x, 1, z, 1, 3, 1, log]),
    [1, 3, 1, 7, 1, 7, spruce],
    [2, 4, 2, 5, 3, 4, spruce],
    [3, 5, 5, 1, 1, 1, glass],
    [5, 4, 5, 1, 2, 1, "#2a180c"],
    [6, 5, 3, 1, 1, 2, glass],
    ...gable(7, 1, 7, 1, 6, 3, "#4b3526"),
    [1, 4, 7, 1, 1, 1, "#8b5cc7"],
  ],
  portal,
  stronghold: [
    ground(rock),
    [1, 1, 1, 7, 1, 7, "#6d6f72"],
    ...[[3, 1], [4, 1], [5, 1], [3, 7], [4, 7], [5, 7], [1, 3], [1, 4], [1, 5], [7, 3], [7, 4], [7, 5]].flatMap(
      ([x, z]): Box[] => [
        [x, 2, z, 1, 1, 1, "#dfe6a8"],
        [x, 3, z, 1, 1, 1, (x + z) % 2 ? "#2f7a5e" : "#dfe6a8"],
      ],
    ),
    [3, 1, 3, 3, 1, 3, "#0c0a18"],
    [3, 1, 3, 1, 1, 1, "#5b3fa8"],
    [5, 1, 4, 1, 1, 1, "#5b3fa8"],
    [4, 5, 4, 1, 3, 1, "#3fae72"],
    [3, 6, 4, 3, 1, 1, "#3fae72"],
    [4, 6, 3, 1, 1, 3, "#3fae72"],
    [4, 6, 5, 1, 1, 1, "#d5ff9a"],
  ],
  mineshaft: [
    ground(rock),
    [0, 1, 0, 3, 7, 9, "#77797d"],
    [2, 3, 2, 1, 1, 1, "#2b2b30"],
    [2, 5, 6, 1, 1, 1, "#4fd8d0"],
    [2, 2, 7, 1, 1, 1, "#e0a070"],
    ...[1, 5].flatMap((z): Box[] => [
      [4, 1, z, 1, 5, 1, oak],
      [8, 1, z, 1, 5, 1, oak],
      [4, 6, z, 5, 1, 1, spruce],
    ]),
    [5, 1, 0, 1, 1, 9, "#4a3a28"],
    [7, 1, 0, 1, 1, 9, "#4a3a28"],
    [5, 2, 3, 3, 3, 4, "#6f737a"],
    [6, 4, 4, 1, 1, 2],
    [5, 1, 3, 3, 1, 4, darkStone],
    [6, 4, 3, 1, 1, 1, gold],
  ],
  city: [
    ground(sculk),
    [0, 1, 3, 9, 1, 3, deepslate],
    [0, 2, 3, 2, 7, 2, deepslate],
    [7, 2, 3, 2, 7, 2, deepslate],
    [0, 8, 3, 9, 2, 2, deepslate],
    [3, 10, 3, 3, 1, 2, deepslate],
    [1, 6, 4, 1, 1, 1, soul],
    [7, 6, 4, 1, 1, 1, soul],
    [4, 9, 4, 1, 1, 1, soul],
    [2, 1, 6, 1, 2, 1, "#c9d8c0"],
    [2, 3, 6, 1, 1, 1, soul],
    [6, 1, 6, 1, 2, 1, "#c9d8c0"],
    [6, 3, 6, 1, 1, 1, soul],
  ],
  trial: [
    ground("#6b7a78"),
    [1, 1, 1, 7, 1, 7, copper],
    [2, 2, 2, 5, 5, 5, "#2e3440"],
    ...[[2, 2], [6, 2], [2, 6], [6, 6]].map(([x, z]): Box => [x, 2, z, 1, 5, 1, copper]),
    [2, 6, 2, 5, 1, 5, copper],
    [3, 6, 3, 3, 1, 3, "#1b1f27"],
    [3, 3, 6, 3, 3, 1, "#1b1f27"],
    [6, 3, 3, 1, 3, 3, "#1b1f27"],
    [4, 3, 6, 1, 2, 1, "#ffb32e"],
    [6, 3, 4, 1, 2, 1, "#ffb32e"],
    [4, 7, 4, 1, 2, 1, "#ffb32e"],
  ],
  trail: [
    ground("#8b6b48"),
    [0, 1, 0, 5, 3, 2, terracotta],
    [0, 4, 0, 2, 2, 2, "#d0a070"],
    [0, 1, 2, 2, 2, 4, cobble],
    [6, 1, 1, 2, 2, 2, "#9a9a92"],
    [2, 1, 7, 2, 1, 2, "#a39a8c"],
    [4, 1, 4, 3, 1, 3, terracotta],
    [3, 2, 3, 5, 3, 5, "#b86a45"],
    [3, 3, 3, 5, 1, 5, "#3d6a80"],
    [4, 5, 4, 3, 1, 3, "#b86a45"],
    [4, 6, 4, 3, 1, 3, terracotta],
    [5, 6, 5, 1, 1, 1, "#2a180c"],
  ],
  treasure: [
    ground(sand),
    [0, 1, 0, 3, 2, 3, sand],
    [1, 1, 3, 7, 3, 4, "#9a6a2e"],
    [1, 4, 3, 7, 2, 4, "#b17f3a"],
    [1, 3, 3, 7, 1, 4, "#4a3018"],
    [1, 1, 3, 1, 5, 4, "#5a5d63"],
    [7, 1, 3, 1, 5, 4, "#5a5d63"],
    [4, 2, 6, 1, 3, 1, gold],
    [7, 1, 8, 1, 1, 1, gold],
    [2, 1, 8, 1, 1, 1, gold],
    [8, 1, 1, 1, 1, 1, gold],
  ],
  monument: [
    ground(water),
    [0, 1, 0, 9, 1, 9, darkPrismarine],
    [1, 2, 1, 7, 2, 7, prismarine],
    [2, 4, 2, 5, 2, 5, prismarine],
    [3, 6, 3, 3, 2, 3, darkPrismarine],
    [4, 8, 4, 1, 1, 1, lantern],
    [3, 2, 7, 3, 2, 1, "#14332e"],
    ...[[0, 8], [8, 8], [8, 0]].flatMap(([x, z]): Box[] => [
      [x, 2, z, 1, 3, 1, prismarine],
      [x, 5, z, 1, 1, 1, lantern],
    ]),
    [2, 6, 6, 1, 1, 1, lantern],
    [6, 6, 2, 1, 1, 1, lantern],
    [6, 6, 6, 1, 1, 1, lantern],
  ],
  oceanruin: [
    ground(water),
    [1, 1, 1, 7, 1, 2, "#8d8a78"],
    [1, 2, 1, 2, 5, 2, "#a7a38c"],
    [1, 7, 1, 2, 1, 1, mossy],
    [5, 2, 1, 3, 2, 2, "#a7a38c"],
    [6, 4, 1, 2, 2, 2, mossy],
    [1, 1, 3, 2, 3, 2, mossy],
    [5, 1, 5, 2, 4, 2, "#a7a38c"],
    [5, 5, 5, 2, 1, 2, "#c4c0a8"],
    [3, 1, 7, 1, 1, 1, "#a7a38c"],
    [7, 1, 7, 1, 3, 1, "#2f9a5c"],
    [4, 1, 4, 1, 1, 1, lantern],
  ],
  shipwreck: [
    ground(water),
    [2, 1, 1, 4, 1, 7, darkOak],
    [1, 2, 0, 6, 2, 9, spruce],
    [2, 3, 1, 4, 1, 7],
    [2, 2, 1, 4, 1, 7, oak],
    [1, 4, 0, 6, 1, 3, spruce],
    [1, 5, 0, 6, 1, 1, darkOak],
    [6, 2, 4, 1, 2, 2],
    [3, 2, 9, 2, 2, 1, spruce],
    [4, 3, 5, 1, 8, 1, log],
    [1, 9, 5, 7, 1, 1, log],
    [2, 6, 5, 2, 3, 1, "#e9e4d4"],
    [5, 7, 5, 2, 2, 1, "#e9e4d4"],
    [6, 2, 7, 1, 1, 1, gold],
  ],
  well: [
    ground(sand),
    [1, 1, 1, 7, 2, 7, sandstone],
    [3, 2, 3, 3, 1, 3, water],
    ...[[2, 2], [6, 2], [2, 6], [6, 6]].map(([x, z]): Box => [x, 3, z, 1, 4, 1, sandstone]),
    [2, 7, 2, 5, 1, 5, sandstone],
    [3, 8, 3, 3, 1, 3, sandstone],
    [4, 9, 4, 1, 1, 1, orange],
    [4, 1, 7, 1, 1, 1, orange],
  ],
  geode: [
    ground(rock),
    [0, 1, 0, 9, 3, 9, basalt],
    [1, 2, 1, 8, 2, 8, calcite],
    [2, 2, 2, 7, 2, 7, "#7b50b8"],
    [3, 2, 3, 6, 2, 6],
    [0, 4, 0, 2, 4, 9, basalt],
    [2, 4, 0, 7, 4, 2, basalt],
    [2, 2, 2, 1, 4, 7, "#7b50b8"],
    [3, 2, 2, 6, 4, 1, "#7b50b8"],
    [3, 2, 3, 2, 5, 2, amethyst],
    [3, 7, 3, 1, 2, 1, "#d8b8ff"],
    [6, 2, 4, 1, 3, 1, amethyst],
    [4, 2, 6, 1, 4, 1, "#c79cf5"],
    [6, 2, 7, 1, 2, 1, amethyst],
    [3, 2, 6, 1, 2, 1, amethyst],
  ],
  slime: [
    [1, 0, 1, 7, 7, 7, slimeGreen],
    [2, 4, 7, 2, 2, 1, "#2e5c22"],
    [5, 4, 7, 2, 2, 1, "#2e5c22"],
    [5, 2, 7, 1, 1, 1, "#2e5c22"],
    [7, 4, 2, 1, 2, 2, "#2e5c22"],
    [7, 4, 5, 1, 2, 2, "#2e5c22"],
  ],
  fortress: [
    ground(lava),
    ...[0, 6].map((x): Box => [x, 1, 3, 3, 6, 4, netherBrick]),
    [3, 4, 3, 3, 2, 4, netherBrick],
    [3, 3, 3, 1, 1, 4, netherBrick],
    [5, 3, 3, 1, 1, 4, netherBrick],
    ...[0, 2, 6, 8].flatMap((x): Box[] => [
      [x, 7, 3, 1, 1, 1, netherBrick],
      [x, 7, 6, 1, 1, 1, netherBrick],
    ]),
    ...[3, 5].map((x): Box => [x, 6, 6, 1, 1, 1, netherBrick]),
    [1, 4, 6, 1, 2, 1, "#ff9a2e"],
    [7, 4, 6, 1, 2, 1, "#ff9a2e"],
    [8, 4, 4, 1, 2, 1, "#ff9a2e"],
  ],
  bastion: [
    ground(soulsand),
    [0, 1, 0, 9, 4, 3, blackstone],
    [0, 1, 3, 3, 7, 4, blackstone],
    [0, 8, 3, 1, 1, 1, blackstone],
    [2, 8, 6, 1, 1, 1, blackstone],
    [3, 1, 3, 6, 2, 3, "#48404c"],
    [6, 3, 0, 3, 3, 3, blackstone],
    [1, 5, 6, 1, 1, 1, gold],
    [1, 2, 6, 1, 1, 1, gold],
    [5, 4, 2, 1, 1, 1, gold],
    [4, 3, 4, 2, 1, 1, gold],
    [8, 2, 2, 1, 1, 1, gold],
    [7, 1, 7, 1, 1, 1, lava],
  ],
  fossil: [
    ground(soulsand),
    [4, 1, 0, 1, 1, 9, bone],
    ...[1, 4, 7].flatMap((z): Box[] => [
      [1, 2, z, 1, 4, 1, bone],
      [7, 2, z, 1, 4, 1, bone],
      [1, 6, z, 2, 1, 1, bone],
      [6, 6, z, 2, 1, 1, bone],
      [2, 1, z, 5, 1, 1, bone],
    ]),
  ],
  netherportal: portal,
  endcity: [
    ground(endstone),
    [3, 1, 3, 4, 6, 4, "#e2e4b4"],
    ...[[3, 3], [6, 3], [3, 6], [6, 6]].map(([x, z]): Box => [x, 1, z, 1, 6, 1, purpur]),
    [4, 1, 6, 2, 2, 1, "#4a2a4a"],
    [2, 7, 2, 6, 1, 6, purpur],
    [2, 8, 2, 6, 2, 6, "#e2e4b4"],
    [4, 8, 7, 2, 1, 1, "#d66cf0"],
    [7, 8, 4, 1, 1, 2, "#d66cf0"],
    [1, 10, 1, 8, 1, 8, purpur],
    [3, 11, 3, 4, 2, 4, "#e2e4b4"],
    [2, 13, 2, 6, 1, 6, purpur],
    [8, 11, 8, 1, 2, 1, "#f4f0ff"],
    [1, 11, 8, 1, 2, 1, "#f4f0ff"],
    [8, 11, 1, 1, 2, 1, "#f4f0ff"],
  ],
  gateway: [
    [4, 0, 4, 1, 3, 1, bedrock],
    [3, 2, 4, 3, 1, 1, bedrock],
    [4, 2, 3, 1, 1, 3, bedrock],
    [4, 3, 4, 1, 3, 1, "#12082a"],
    [4, 6, 4, 1, 3, 1, bedrock],
    [3, 6, 4, 3, 1, 1, bedrock],
    [4, 6, 3, 1, 1, 3, bedrock],
    [4, 4, 4, 1, 1, 1, "#e58cff"],
    [1, 1, 6, 1, 1, 1, "#b866e8"],
    [7, 7, 2, 1, 1, 1, "#b866e8"],
    [2, 8, 6, 1, 1, 1, "#e58cff"],
  ],
};

/** A colour with some of its light taken away. */
function shade(colour: string, light: number): string {
  const n = parseInt(colour.slice(1), 16);
  const part = (at: number) => Math.round(((n >> at) & 255) * light);
  return `#${((1 << 24) | (part(16) << 16) | (part(8) << 8) | part(0)).toString(16).slice(1)}`;
}

/** The sides of a model's blocks that can be seen, those further away first. */
function draw(boxes: Box[]): { view: string; picture: string } {
  const blocks = new Map<string, [number, number, number, string]>();
  for (const [x, y, z, wide, high, deep, colour] of boxes)
    for (let i = x; i < x + wide; i++)
      for (let j = y; j < y + high; j++)
        for (let k = z; k < z + deep; k++)
          if (colour) blocks.set(`${i},${j},${k}`, [i, j, k, colour]);
          else blocks.delete(`${i},${j},${k}`);
  const corners: number[][] = [];
  const faces: [string, string][] = [];
  const at = (x: number, y: number, z: number) => {
    const point = [(x - z) * 2, x + z - y * 2];
    corners.push(point);
    return point.join(" ");
  };
  const side = (colour: string, points: string[]) => faces.push([colour, `M${points.join("L")}z`]);
  for (const [x, y, z, colour] of [...blocks.values()].sort((a, b) => a[0] + a[1] + a[2] - b[0] - b[1] - b[2])) {
    const bare = (i: number, j: number, k: number) => !blocks.has(`${i},${j},${k}`);
    const [a, b, c] = [x + 1, y + 1, z + 1];
    if (bare(x, b, z)) side(colour, [at(x, b, z), at(a, b, z), at(a, b, c), at(x, b, c)]);
    if (bare(x, y, c)) side(shade(colour, 0.8), [at(x, b, c), at(a, b, c), at(a, y, c), at(x, y, c)]);
    if (bare(a, y, z)) side(shade(colour, 0.62), [at(a, b, c), at(a, b, z), at(a, y, z), at(a, y, c)]);
  }
  const xs = corners.map((p) => p[0]);
  const ys = corners.map((p) => p[1]);
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const size = Math.max(right - left, bottom - top) + 3;
  // A dark line around the whole, so that it stands out on any biome. Under each side, a thin
  // line of its own colour closes the hairline between two sides.
  const outline = `<path d="${faces.map((f) => f[1]).join("")}" fill="none" stroke="#10181a" stroke-width="2" stroke-linejoin="round"/>`;
  return {
    view: `${(left + right - size) / 2} ${(top + bottom - size) / 2} ${size} ${size}`,
    picture: outline + faces.map(([c, d]) => `<path d="${d}" fill="${c}" stroke="${c}" stroke-width=".12"/>`).join(""),
  };
}

export const art: Record<string, { view: string; picture: string }> = Object.fromEntries(
  Object.entries(models).map(([name, boxes]) => [name, draw(boxes)]),
);
