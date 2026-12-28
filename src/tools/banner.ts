/* Banners as the game draws them: its own pictures, tinted by dye and laid over each other. */

export const dyes: Record<string, { name: string; rgb: [number, number, number] }> = {
  white: { name: "White", rgb: [249, 255, 254] },
  light_gray: { name: "Light gray", rgb: [157, 157, 151] },
  gray: { name: "Gray", rgb: [71, 79, 82] },
  black: { name: "Black", rgb: [29, 29, 33] },
  brown: { name: "Brown", rgb: [131, 84, 50] },
  red: { name: "Red", rgb: [176, 46, 38] },
  orange: { name: "Orange", rgb: [249, 128, 29] },
  yellow: { name: "Yellow", rgb: [254, 216, 61] },
  lime: { name: "Lime", rgb: [128, 199, 31] },
  green: { name: "Green", rgb: [94, 124, 22] },
  cyan: { name: "Cyan", rgb: [22, 156, 156] },
  light_blue: { name: "Light blue", rgb: [58, 179, 218] },
  blue: { name: "Blue", rgb: [60, 68, 170] },
  purple: { name: "Purple", rgb: [137, 50, 184] },
  magenta: { name: "Magenta", rgb: [199, 78, 189] },
  pink: { name: "Pink", rgb: [243, 139, 170] },
};

/** The item that the loom needs beside the dye. It is not used up. */
export interface PatternItem {
  id: string;
  name: string;
  how: string;
}

const crafted = (id: string, name: string, from: string): PatternItem => ({ id, name, how: `Craft it from paper and ${from}.` });
const found = (id: string, name: string, how: string): PatternItem => ({ id, name, how });

export const patterns: Record<string, { name: string; item?: PatternItem }> = {
  stripe_bottom: { name: "Bottom stripe" },
  stripe_top: { name: "Top stripe" },
  stripe_left: { name: "Left stripe" },
  stripe_right: { name: "Right stripe" },
  stripe_center: { name: "Upright stripe" },
  stripe_middle: { name: "Stripe across" },
  stripe_downright: { name: "Slash from top left" },
  stripe_downleft: { name: "Slash from top right" },
  small_stripes: { name: "Thin stripes" },
  cross: { name: "Diagonal cross" },
  straight_cross: { name: "Cross" },
  half_vertical: { name: "Left half" },
  half_vertical_right: { name: "Right half" },
  half_horizontal: { name: "Top half" },
  half_horizontal_bottom: { name: "Bottom half" },
  diagonal_left: { name: "Top left corner half" },
  diagonal_up_right: { name: "Bottom right corner half" },
  diagonal_up_left: { name: "Bottom left corner half" },
  diagonal_right: { name: "Top right corner half" },
  square_top_left: { name: "Top left square" },
  square_top_right: { name: "Top right square" },
  square_bottom_left: { name: "Bottom left square" },
  square_bottom_right: { name: "Bottom right square" },
  triangle_bottom: { name: "Bottom triangle" },
  triangle_top: { name: "Top triangle" },
  triangles_bottom: { name: "Bottom teeth" },
  triangles_top: { name: "Top teeth" },
  circle: { name: "Circle" },
  rhombus: { name: "Diamond" },
  border: { name: "Border" },
  gradient: { name: "Fade from the top" },
  gradient_up: { name: "Fade from the bottom" },
  curly_border: { name: "Wavy border", item: crafted("bordure_indented", "Bordure Indented Banner Pattern", "vines") },
  bricks: { name: "Bricks", item: crafted("field_masoned", "Field Masoned Banner Pattern", "a block of bricks") },
  creeper: { name: "Creeper face", item: crafted("creeper", "Creeper Charge Banner Pattern", "a creeper head") },
  skull: { name: "Skull", item: crafted("skull", "Skull Charge Banner Pattern", "a wither skeleton skull") },
  flower: { name: "Flower", item: crafted("flower", "Flower Charge Banner Pattern", "an oxeye daisy") },
  mojang: { name: "Mojang logo", item: crafted("mojang", "Thing Banner Pattern", "an enchanted golden apple") },
  globe: { name: "Globe", item: found("globe", "Globe Banner Pattern", "Buy it from a master cartographer villager.") },
  piglin: { name: "Snout", item: found("piglin", "Snout Banner Pattern", "Look in the chests of bastion remnants.") },
  flow: { name: "Swirl", item: found("flow", "Flow Banner Pattern", "Look in ominous vaults in trial chambers.") },
  guster: { name: "Guster", item: found("guster", "Guster Banner Pattern", "Look in vaults in trial chambers.") },
};

export type Layer = { pattern: string; colour: string };
export type Design = { base: string; layers: Layer[] };

/** As many as the loom puts on one banner. Commands can go past it. */
export const most = 6;

/** A design as it was kept, without what this version doesn't know. */
export function readDesign(text: string | null): Design {
  try {
    const kept = JSON.parse(text ?? "") as Design;
    return {
      base: kept.base in dyes ? kept.base : "white",
      layers: kept.layers.filter((l) => l.pattern in patterns && l.colour in dyes).slice(0, most),
    };
  } catch {
    return { base: "white", layers: [] };
  }
}

const components = (layers: Layer[]) =>
  `banner_patterns=[${layers.map((l) => `{pattern:"minecraft:${l.pattern}",color:"${l.colour}"}`).join(",")}]`;

export const giveBanner = ({ base, layers }: Design) =>
  `/give @p minecraft:${base}_banner` + (layers.length ? `[${components(layers)}]` : "");

export const giveShield = ({ base, layers }: Design) =>
  `/give @p minecraft:shield[base_color="${base}"${layers.length ? `,${components(layers)}` : ""}]`;

/** Pixels, four bytes each, as a canvas has them. */
export interface Pixels {
  width: number;
  height: number;
  data: Uint8ClampedArray;
}

export const blank = (width: number, height: number): Pixels => ({ width, height, data: new Uint8ClampedArray(width * height * 4) });

/** Lays a part of a picture over another, multiplied by a colour, as the game tints it. */
export function lay(on: Pixels, from: Pixels, cut: [number, number, number, number], at: [number, number], tint?: [number, number, number]) {
  const [left, top, width, height] = cut;
  // A resource pack's pictures may be finer than the game's 64 by 64.
  const scale = from.width / 64;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const s = (Math.floor((top + y) * scale) * from.width + Math.floor((left + x) * scale)) * 4;
      const d = ((at[1] + y) * on.width + at[0] + x) * 4;
      const alpha = from.data[s + 3] / 255;
      if (!alpha) continue;
      const under = (on.data[d + 3] / 255) * (1 - alpha);
      const out = alpha + under;
      for (let c = 0; c < 3; c++) {
        const colour = tint ? (from.data[s + c] * tint[c]) / 255 : from.data[s + c];
        on.data[d + c] = (colour * alpha + on.data[d + c] * under) / out;
      }
      on.data[d + 3] = out * 255;
    }
  }
}

export type Textures = Map<string, Pixels>;

/** The names of a picture, newest first: the game has moved some of them. */
const banner = ["entity/banner/banner_base", "entity/banner_base"];
const shieldPlain = ["entity/shield/shield_base_nopattern", "entity/shield_base_nopattern"];
const shieldDyed = ["entity/shield/shield_base", "entity/shield_base"];

export const textureNames = [
  ...banner,
  ...shieldPlain,
  ...shieldDyed,
  "entity/banner/base",
  "entity/shield/base",
  ...Object.keys(patterns).flatMap((p) => [`entity/banner/${p}`, `entity/shield/${p}`]),
];

const first = (textures: Textures, names: string[]) => names.map((n) => textures.get(n)).find(Boolean);

/** Whether the game at hand has what it takes to draw at all, and each pattern. */
export const canDraw = (textures: Textures) =>
  !!(first(textures, banner) && first(textures, shieldDyed) && textures.has("entity/banner/base") && textures.has("entity/shield/base"));
export const hasPattern = (textures: Textures, pattern: string) =>
  textures.has(`entity/banner/${pattern}`) && textures.has(`entity/shield/${pattern}`);

function cloth(on: Pixels, textures: Textures, kind: "banner" | "shield", { base, layers }: Design) {
  const [width, height] = kind === "banner" ? [20, 40] : [12, 22];
  for (const { pattern, colour } of [{ pattern: "base", colour: base }, ...layers]) {
    const picture = textures.get(`entity/${kind}/${pattern}`);
    if (picture) lay(on, picture, [1, 1, width, height], [0, 0], dyes[colour].rgb);
  }
}

/** Only the hanging cloth, 20 by 40: what the loom and the little pictures show. */
export function drawFlag(textures: Textures, design: Design): Pixels {
  const flag = blank(20, 40);
  const wood = first(textures, banner);
  if (wood) lay(flag, wood, [1, 1, 20, 40], [0, 0]);
  cloth(flag, textures, "banner", design);
  return flag;
}

/** A banner standing on its pole, 20 by 44. */
export function drawStanding(textures: Textures, design: Design): Pixels {
  const all = blank(20, 44);
  const wood = first(textures, banner);
  if (wood) {
    lay(all, wood, [46, 2, 2, 42], [9, 2]);
    lay(all, wood, [2, 44, 20, 2], [0, 0]);
  }
  // The cloth has no holes, and hangs in front of the bar and the pole.
  all.data.set(drawFlag(textures, design).data);
  return all;
}

/** The front of a shield, 12 by 22. Without a design, the plain wooden one. */
export function drawShield(textures: Textures, design: Design | null): Pixels {
  const shield = blank(12, 22);
  const wood = first(textures, design ? shieldDyed : shieldPlain);
  if (wood) lay(shield, wood, [1, 1, 12, 22], [0, 0]);
  if (design) cloth(shield, textures, "shield", design);
  return shield;
}

/** What the whole thing takes, from nothing to the shield. */
export function materials({ base, layers }: Design) {
  const used = new Map<string, number>();
  for (const { colour } of layers) used.set(colour, (used.get(colour) ?? 0) + 1);
  const items = [...new Set(layers.map((l) => patterns[l.pattern].item).filter((i) => i !== undefined))];
  return {
    wool: { colour: base, count: 6 },
    dyes: [...used].map(([colour, count]) => ({ colour, count })),
    items,
  };
}
