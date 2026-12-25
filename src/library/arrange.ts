import { loaderNames, type Pack } from "../api";
import type { PackInfo } from "./api";

export const sorts = {
  name: "Name",
  played: "Last played",
  time: "Most played",
  created: "Newest",
  minecraft: "Minecraft version",
};
export type Sort = keyof typeof sorts;

type Info = Record<string, PackInfo>;

const byName = (a: Pack, b: Pack) => a.name.localeCompare(b.name, undefined, { numeric: true });

/** Seconds by pack. */
type Times = Record<string, number>;

function compare(sort: Sort, info: Info, times: Times) {
  const time = (pack: Pack, key: "last_played" | "created") => info[pack.id]?.[key] ?? 0;
  return (a: Pack, b: Pack) => {
    if (sort === "played") return time(b, "last_played") - time(a, "last_played") || byName(a, b);
    if (sort === "time") return (times[b.id] ?? 0) - (times[a.id] ?? 0) || byName(a, b);
    if (sort === "created") return time(b, "created") - time(a, "created") || byName(a, b);
    if (sort === "minecraft") {
      return b.minecraft.localeCompare(a.minecraft, "en", { numeric: true }) || byName(a, b);
    }
    return byName(a, b);
  };
}

/**
 * The packs to show, by group. Pinned packs come first, whatever their group. Packs
 * without a group come last, without a name.
 */
export function arrange(packs: Pack[], info: Info, text: string, sort: Sort, times: Times = {}) {
  const words = text.toLowerCase().split(/\s+/);
  const found = packs.filter((pack) => {
    const group = info[pack.id]?.group ?? "";
    const all = `${pack.name} ${loaderNames[pack.loader]} ${pack.minecraft} ${group}`;
    return words.every((word) => all.toLowerCase().includes(word));
  });
  const groups = new Map<string, Pack[]>();
  const sorted = found.sort(compare(sort, info, times));
  const pinned = sorted.filter((pack) => info[pack.id]?.pinned);
  for (const pack of sorted.filter((pack) => !info[pack.id]?.pinned)) {
    const group = info[pack.id]?.group ?? "";
    groups.set(group, [...(groups.get(group) ?? []), pack]);
  }
  const others = [...groups]
    .map(([name, packs]) => ({ name, packs, pinned: false }))
    .sort((a, b) => Number(!a.name) - Number(!b.name) || a.name.localeCompare(b.name));
  return pinned.length ? [{ name: "Pinned", packs: pinned, pinned: true }, ...others] : others;
}
