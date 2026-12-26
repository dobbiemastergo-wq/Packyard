// Java Edition's anvil. Each step costs the levels of the enchantments added, plus a penalty
// on both things for every time they have been through an anvil before.

export type Enchantment = {
  key: string;
  name: string;
  max: number;
  /** Levels per enchantment level when it comes from a book. */
  cost: number;
};

const e = (key: string, name: string, max: number, cost: number): Enchantment => ({ key, name, max, cost });

const all = [
  e("protection", "Protection", 4, 1),
  e("fire_protection", "Fire Protection", 4, 1),
  e("blast_protection", "Blast Protection", 4, 2),
  e("projectile_protection", "Projectile Protection", 4, 1),
  e("feather_falling", "Feather Falling", 4, 1),
  e("respiration", "Respiration", 3, 2),
  e("aqua_affinity", "Aqua Affinity", 1, 2),
  e("thorns", "Thorns", 3, 4),
  e("depth_strider", "Depth Strider", 3, 2),
  e("frost_walker", "Frost Walker", 2, 2),
  e("soul_speed", "Soul Speed", 3, 4),
  e("swift_sneak", "Swift Sneak", 3, 4),
  e("sharpness", "Sharpness", 5, 1),
  e("smite", "Smite", 5, 1),
  e("bane_of_arthropods", "Bane of Arthropods", 5, 1),
  e("knockback", "Knockback", 2, 1),
  e("fire_aspect", "Fire Aspect", 2, 2),
  e("looting", "Looting", 3, 2),
  e("sweeping_edge", "Sweeping Edge", 3, 2),
  e("efficiency", "Efficiency", 5, 1),
  e("silk_touch", "Silk Touch", 1, 4),
  e("fortune", "Fortune", 3, 2),
  e("power", "Power", 5, 1),
  e("punch", "Punch", 2, 2),
  e("flame", "Flame", 1, 2),
  e("infinity", "Infinity", 1, 4),
  e("multishot", "Multishot", 1, 2),
  e("piercing", "Piercing", 4, 1),
  e("quick_charge", "Quick Charge", 3, 1),
  e("impaling", "Impaling", 5, 2),
  e("loyalty", "Loyalty", 3, 1),
  e("riptide", "Riptide", 3, 2),
  e("channeling", "Channeling", 1, 4),
  e("density", "Density", 5, 1),
  e("breach", "Breach", 4, 2),
  e("wind_burst", "Wind Burst", 3, 2),
  e("luck_of_the_sea", "Luck of the Sea", 3, 2),
  e("lure", "Lure", 3, 2),
  e("unbreaking", "Unbreaking", 3, 1),
  e("mending", "Mending", 1, 2),
  e("binding_curse", "Curse of Binding", 1, 4),
  e("vanishing_curse", "Curse of Vanishing", 1, 4),
];

export const enchantments: Record<string, Enchantment> = Object.fromEntries(all.map((x) => [x.key, x]));

const wear = ["unbreaking", "mending", "vanishing_curse"];
const armour = ["protection", "fire_protection", "blast_protection", "projectile_protection", "thorns", "binding_curse", ...wear];

export const items: { name: string; takes: string[] }[] = [
  { name: "Sword", takes: ["sharpness", "smite", "bane_of_arthropods", "knockback", "fire_aspect", "looting", "sweeping_edge", ...wear] },
  { name: "Pickaxe", takes: ["efficiency", "silk_touch", "fortune", ...wear] },
  { name: "Axe", takes: ["efficiency", "silk_touch", "fortune", "sharpness", "smite", "bane_of_arthropods", ...wear] },
  { name: "Shovel", takes: ["efficiency", "silk_touch", "fortune", ...wear] },
  { name: "Hoe", takes: ["efficiency", "silk_touch", "fortune", ...wear] },
  { name: "Bow", takes: ["power", "punch", "flame", "infinity", ...wear] },
  { name: "Crossbow", takes: ["multishot", "piercing", "quick_charge", ...wear] },
  { name: "Trident", takes: ["impaling", "loyalty", "riptide", "channeling", ...wear] },
  { name: "Mace", takes: ["density", "breach", "wind_burst", "smite", "bane_of_arthropods", "fire_aspect", ...wear] },
  { name: "Helmet", takes: ["respiration", "aqua_affinity", ...armour] },
  { name: "Chestplate", takes: armour },
  { name: "Leggings", takes: ["swift_sneak", ...armour] },
  { name: "Boots", takes: ["feather_falling", "depth_strider", "frost_walker", "soul_speed", ...armour] },
  { name: "Elytra", takes: [...wear, "binding_curse"] },
  { name: "Fishing rod", takes: ["luck_of_the_sea", "lure", ...wear] },
  { name: "Shears", takes: ["efficiency", ...wear] },
  { name: "Shield", takes: wear },
];

const clashes = [
  ["protection", "fire_protection", "blast_protection", "projectile_protection"],
  ["sharpness", "smite", "bane_of_arthropods", "density", "breach"],
  ["silk_touch", "fortune"],
  ["infinity", "mending"],
  ["depth_strider", "frost_walker"],
  ["multishot", "piercing"],
  ["riptide", "loyalty"],
  ["riptide", "channeling"],
];

export const clash = (a: string, b: string) => a !== b && clashes.some((group) => group.includes(a) && group.includes(b));

export type Wanted = { key: string; level: number };

/** The item or a book, and what was done to get it. `books` are indexes into what was wanted. */
export type Thing = { item: boolean; books: number[]; from?: { target: Thing; added: Thing; levels: number } };

/** An anvil refuses anything that costs more than this. */
export const limit = 39;

const penalty = (uses: number) => 2 ** uses - 1;

/**
 * The order that costs the fewest levels in all, or null when every order gets "Too
 * expensive!". The item is bare and each enchantment is on its own book.
 */
export function cheapest(wanted: Wanted[]): { result: Thing; total: number } | null {
  const count = wanted.length;
  if (!count) return null;
  const itemBit = 1 << count;
  const value = (mask: number) =>
    wanted.reduce((sum, w, i) => (mask & (1 << i) ? sum + w.level * enchantments[w.key].cost : sum), 0);
  type Best = { total: number; thing: Thing };
  // For every set of things put together: the cheapest way for each number of anvil uses.
  const best: Map<number, Best>[] = [];
  for (let mask = 1; mask < itemBit * 2; mask++) {
    const found = new Map<number, Best>();
    best[mask] = found;
    if ((mask & (mask - 1)) === 0) {
      const item = mask === itemBit;
      found.set(0, { total: 0, thing: { item, books: item ? [] : [Math.log2(mask)] } });
      continue;
    }
    for (let target = (mask - 1) & mask; target; target = (target - 1) & mask) {
      const added = mask ^ target;
      if (added & itemBit) continue;
      const worth = value(added);
      for (const [a, one] of best[target]) {
        for (const [b, two] of best[added]) {
          const levels = worth + penalty(a) + penalty(b);
          if (levels > limit) continue;
          const uses = Math.max(a, b) + 1;
          const total = one.total + two.total + levels;
          if (total < (found.get(uses)?.total ?? Infinity)) {
            const thing = {
              item: one.thing.item,
              books: [...one.thing.books, ...two.thing.books],
              from: { target: one.thing, added: two.thing, levels },
            };
            found.set(uses, { total, thing });
          }
        }
      }
    }
  }
  const ends = [...best[itemBit * 2 - 1].values()].sort((a, b) => a.total - b.total);
  return ends.length ? { result: ends[0].thing, total: ends[0].total } : null;
}

export type Step = { target: Thing; added: Thing; levels: number };

/** The anvil uses in an order that can be followed. */
export function steps(thing: Thing): Step[] {
  return thing.from ? [...steps(thing.from.target), ...steps(thing.from.added), thing.from] : [];
}
