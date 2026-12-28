/** The best height to mine at, from where the game puts its ores. */

/** See `Spread` in `ore_heights.rs`. */
export interface Spread {
  min: number;
  max: number;
  plateau: number;
  amount: number;
}

export interface Place {
  key: string;
  bottom: number;
  lava: number;
  ores: Record<string, Spread[] | undefined>;
}

/** The ores there are to pick, by the Overworld and the Nether. */
export const ores = {
  overworld: [
    ["diamond", "Diamond"],
    ["iron", "Iron"],
    ["gold", "Gold"],
    ["redstone", "Redstone"],
    ["lapis", "Lapis"],
    ["coal", "Coal"],
    ["copper", "Copper"],
    ["emerald", "Emerald"],
  ],
  nether: [
    ["ancient_debris", "Ancient debris"],
    ["nether_quartz", "Quartz"],
    ["nether_gold", "Nether gold"],
  ],
} as const;

/** Where the ground, or the Nether's roof, leaves little to dig in above. */
const tops: Record<string, number> = { normal: 60, dripstone: 60, badlands: 80, mountains: 250, nether: 120, deltas: 120 };

/** The chance that a vein of this spread starts at height `y`. */
export function chance({ min, max, plateau }: Spread, y: number) {
  const span = max - min;
  const at = y - min;
  if (at < 0 || at > span) return 0;
  if (plateau >= span) return 1 / (span + 1);
  // Two even rolls added up, as the game does it.
  const short = Math.floor((span - plateau) / 2);
  const long = span - short;
  const ways = Math.min(short, at) - Math.max(0, at - long) + 1;
  return ways / ((short + 1) * (long + 1));
}

/** What a two high tunnel with your feet at `y` digs through and passes. */
function reached(spreads: Spread[], bottom: number, y: number) {
  let sum = 0;
  for (const [step, part] of [[-1, 1], [0, 3], [1, 3], [2, 1]]) {
    if (y + step < bottom) continue;
    for (const s of spreads) sum += part * s.amount * chance(s, y + step);
  }
  return sum;
}

export interface Best {
  y: number;
  /** For each ore, how much of what its own best height gives. From 0 to 1. */
  parts: { ore: string; part: number; own: number }[];
  /** The score of each height that is in reach, from `low` up. */
  curve: number[];
  low: number;
}

/**
 * The height that gives the most, weighing each ore against its own best. So a
 * common ore doesn't drown out a rare one. `wanted` has the importance of each.
 */
export function bestHeight(place: Place, wanted: [ore: string, importance: number][], aboveLava: boolean): Best | null {
  const found = wanted.filter(([ore, importance]) => place.ores[ore] && importance > 0);
  if (!found.length) return null;
  // The block you stand on is above the lava too.
  const low = aboveLava ? place.lava + 2 : place.bottom + 1;
  const high = tops[place.key] ?? 60;
  const total = found.reduce((sum, [, importance]) => sum + importance, 0);
  const all = found.map(([ore, importance]) => {
    const values = Array.from({ length: high - low + 1 }, (_, i) => reached(place.ores[ore]!, place.bottom, low + i));
    const most = Math.max(...values);
    return { ore, weight: importance / total, parts: values.map((v) => (most > 0 ? v / most : 0)) };
  });
  const curve = all[0].parts.map((_, i) => all.reduce((sum, o) => sum + o.weight * o.parts[i], 0));
  const top = curve.indexOf(Math.max(...curve));
  return {
    y: low + top,
    parts: all.map((o) => ({ ore: o.ore, part: o.parts[top], own: low + o.parts.indexOf(Math.max(...o.parts)) })),
    curve,
    low,
  };
}
