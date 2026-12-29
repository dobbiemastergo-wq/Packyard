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
  /** For each ore, how much of it 100 blocks of tunnel give on average, and how much was asked for. */
  parts: { ore: string; amount: number; share: number; amounts: number[] }[];
  /** The score of each height that is in reach, from `low` up. */
  curve: number[];
  low: number;
}

/** A layer of a chunk is 16 by 16 blocks, so this turns veins' blocks into ore per 100 blocks of tunnel. */
const PER_100 = 100 / 256;

/**
 * The height that gives the most ore on average, in the mix that is asked for.
 * `wanted` has how much of each ore to get, against the others: two equal numbers
 * ask for as many of the one as of the other. More than that of an ore is extra.
 */
export function bestHeight(place: Place, wanted: [ore: string, importance: number][], aboveLava: boolean): Best | null {
  const found = wanted.filter(([ore, importance]) => place.ores[ore] && importance > 0);
  if (!found.length) return null;
  // The block you stand on is above the lava too.
  const low = aboveLava ? place.lava + 2 : place.bottom + 1;
  const high = tops[place.key] ?? 60;
  const all = found.map(([ore, share]) => ({
    ore,
    share,
    amounts: Array.from({ length: high - low + 1 }, (_, i) => reached(place.ores[ore]!, place.bottom, low + i) * PER_100),
  }));
  // The ore that falls shortest of its share decides. Where one isn't there at
  // all, a little for the rest still tells those heights apart.
  const curve = all[0].amounts.map(
    (_, i) => Math.min(...all.map((o) => o.amounts[i] / o.share)) + 1e-9 * all.reduce((sum, o) => sum + o.amounts[i], 0),
  );
  const top = curve.indexOf(Math.max(...curve));
  return { y: low + top, parts: all.map((o) => ({ ore: o.ore, amount: o.amounts[top], share: o.share, amounts: o.amounts })), curve, low };
}

/** How far off the asked mix still passes for it. */
const NEAR = 1.25;

/**
 * For a height that misses the mix: the ore there is least of for what was asked,
 * and the ores there is too much of. Some ores are more common than others at
 * every height that is worth mining, so no height can even them out.
 */
export function offMix({ parts }: Best) {
  const got = (p: Best["parts"][number]) => p.amount / p.share;
  const least = parts.reduce((a, b) => (got(b) < got(a) ? b : a));
  const extra = parts.filter((p) => got(p) > got(least) * NEAR);
  return extra.length ? { least: least.ore, extra: extra.map((p) => p.ore) } : null;
}

export interface Split {
  /** The two heights, and which part of the tunnel to dig at each. Together 1. */
  heights: { y: number; time: number }[];
  /** For each ore, in the order of `parts`, what 100 blocks then give. */
  amounts: number[];
}

/** Two heights are only worth the climb if they give this much more of the mix than one. */
const WORTH = 1.25;

/** Digging part of the time at one height and the rest at another, where that gets far more of the mix. */
export function splitHeights({ parts, low }: Best): Split | null {
  if (parts.length < 2) return null;
  // Each height, as how far it gets each ore towards its share.
  const got = parts[0].amounts.map((_, i) => parts.map((p) => p.amounts[i] / p.share));
  const single = Math.max(...got.map((g) => Math.min(...g)));
  // A height that another one beats for every ore is never one of the two.
  const useful: number[] = [];
  got.forEach((g, i) => {
    const beats = (j: number) => got[j].every((v, k) => v >= g[k]);
    if (!useful.some(beats)) useful.splice(0, useful.length, ...useful.filter((j) => !got[j].every((v, k) => v <= g[k])), i);
  });
  let found = { value: single * WORTH, a: -1, b: -1, time: 0 };
  for (const a of useful) {
    for (const b of useful) {
      if (b <= a) continue;
      const at = (time: number) => Math.min(...got[a].map((v, k) => time * v + (1 - time) * got[b][k]));
      // The best time is where two of the ores are as far as each other.
      for (let k = 0; k < parts.length; k++) {
        for (let m = k + 1; m < parts.length; m++) {
          const here = got[a][k] - got[a][m];
          const there = got[b][k] - got[b][m];
          const time = there / (there - here);
          if (time > 0 && time < 1 && at(time) > found.value) found = { value: at(time), a, b, time };
        }
      }
    }
  }
  const { a, b, time } = found;
  if (a < 0) return null;
  return {
    heights: [
      { y: low + a, time },
      { y: low + b, time: 1 - time },
    ],
    amounts: parts.map((p) => time * p.amounts[a] + (1 - time) * p.amounts[b]),
  };
}
