// The colour a block mostly has, for drawing builds. Guessed from its name, so
// that blocks of mods get one too.

const dyed: Record<string, string> = {
  white: "#dfe3e4", light_gray: "#8e8e86", gray: "#44494d", black: "#1a1b20", brown: "#724829", red: "#9b2b24",
  orange: "#e5700f", yellow: "#f4bf27", lime: "#6db31a", green: "#54691c", cyan: "#157b89", light_blue: "#3aabd1",
  blue: "#343a96", purple: "#76289f", magenta: "#b4479e", pink: "#e68ca9",
};

// The first that is part of the name counts, so the longer words come first.
const known: [string, string][] = [
  ["cherry_leaves", "#e8aacb"], ["leaves", "#3f7a2a"],
  ["dark_oak", "#4a3018"], ["pale_oak", "#e3d9d8"], ["spruce", "#72532f"], ["birch", "#c5b37c"], ["jungle", "#a2754f"],
  ["acacia", "#a95a31"], ["mangrove", "#773934"], ["cherry", "#e3b4ad"], ["bamboo", "#c2ad50"], ["crimson", "#6a344b"],
  ["warped", "#2b6963"], ["oak", "#a2844f"],
  ["grass_block", "#5f9a37"], ["grass", "#5f9a37"], ["fern", "#5f9a37"], ["kelp", "#3b5ed0"], ["seagrass", "#3b5ed0"], ["vine", "#3f7a2a"], ["moss", "#596e2d"], ["dirt", "#866043"], ["podzol", "#5c3f18"],
  ["mud", "#3c3a3d"], ["clay", "#a1a6b3"], ["gravel", "#837f7e"], ["red_sand", "#be6621"], ["sandstone", "#dbcf9b"],
  ["sand", "#dbcf9b"], ["snow", "#f2fbfb"], ["ice", "#91b4fd"], ["water", "#3b5ed0"], ["lava", "#d45a12"],
  ["deepslate", "#505052"], ["blackstone", "#2d2930"], ["basalt", "#49494e"], ["tuff", "#6c6d66"],
  ["andesite", "#88888a"], ["diorite", "#bcbcbd"], ["granite", "#956755"], ["calcite", "#dfe0dc"],
  ["mud_brick", "#89674f"], ["nether_brick", "#2c161a"], ["end_stone", "#dbde9e"], ["stone_brick", "#7a7979"],
  ["brick", "#975f4f"], ["cobblestone", "#7f7f7f"], ["stone", "#7d7d7d"], ["obsidian", "#100c1c"],
  ["netherrack", "#622626"], ["soul", "#51403a"], ["quartz", "#ece6df"], ["prismarine", "#639c92"],
  ["purpur", "#a97da9"], ["amethyst", "#8662bf"], ["copper", "#c06c50"], ["iron", "#d8d8d8"], ["gold", "#f6d03d"],
  ["diamond", "#62ede4"], ["emerald", "#2acb57"], ["lapis", "#1f438c"], ["redstone", "#b01505"], ["coal", "#101010"],
  ["netherite", "#433d3f"], ["glowstone", "#ab8354"], ["lantern", "#d9a35b"], ["torch", "#f8c04d"],
  ["glass", "#c3e3ea"], ["hay", "#a68b0c"], ["bookshelf", "#75603c"], ["chest", "#a2742b"], ["barrel", "#86643a"],
  ["terracotta", "#985e43"], ["pumpkin", "#c67318"], ["melon", "#6f9120"],
];

export function blockColour(name: string): string {
  const key = name.replace(/^.*:/, "");
  const colour = Object.keys(dyed).find((dye) => key.startsWith(`${dye}_`) && /wool|carpet|concrete|terracotta|glass|bed|banner|shulker|candle/.test(key));
  if (colour) return dyed[colour];
  return known.find(([part]) => key.includes(part))?.[1] ?? "#9a9a9a";
}
