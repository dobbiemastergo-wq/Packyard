import { useMemo, useState } from "react";
import type { Kind } from "../contentApi";

export type Sort = "downloads" | "follows" | "newest" | "updated";

/** What the search leaves out. A result has one of every list of categories. */
export interface Filter {
  categories: string[][];
  sort: Sort | null;
  /** A project that every result needs. */
  addon_to?: string;
}

export const sorts: Record<Sort | "", string> = {
  "": "Best match",
  downloads: "Most downloads",
  follows: "Most followed",
  updated: "Recently updated",
  newest: "Newest",
};

interface Group {
  title: string;
  /** With more than one of these, a result needs any of them. Otherwise it needs all. */
  any?: boolean;
  /** Modrinth's name, with ours when that is more than a capital away. */
  choices: (string | [name: string, label: string])[];
}

const modGroups: Group[] = [
  {
    title: "Category",
    choices: [
      "adventure", "cursed", "decoration", "economy", "equipment", "food",
      ["game-mechanics", "Game mechanics"], "library", "magic", "management", "minigame", "mobs",
      "optimization", "social", "storage", "technology", "transportation", "utility",
      ["worldgen", "World generation"],
    ],
  },
];

export type Searched = Kind | "modpack" | "datapack";

/** From https://api.modrinth.com/v2/tag/category */
export const groups: Record<Searched, Group[]> = {
  mod: modGroups,
  // These are mods too, for Modrinth.
  datapack: modGroups,
  resourcepack: [
    {
      title: "Category",
      choices: [
        "combat", "cursed", "decoration", ["modded", "For mods"], "realistic", "simplistic",
        "themed", "tweaks", "utility", ["vanilla-like", "Vanilla-like"],
      ],
    },
    {
      title: "Changes",
      choices: [
        "audio", "blocks", ["core-shaders", "Core shaders"], "entities", "environment",
        "equipment", "fonts", ["gui", "Menus"], "items", ["locale", "Languages"], "models",
      ],
    },
    {
      title: "Resolution",
      any: true,
      choices: [
        ["8x-", "8x or lower"], "16x", "32x", "48x", "64x", "128x", "256x",
        ["512x+", "512x or higher"],
      ],
    },
  ],
  shader: [
    {
      title: "Category",
      choices: [
        "cartoon", "cursed", "fantasy", "realistic", ["semi-realistic", "Semi-realistic"],
        ["vanilla-like", "Vanilla-like"],
      ],
    },
    {
      title: "Has",
      choices: [
        "atmosphere", "bloom", ["colored-lighting", "Coloured lighting"], "foliage",
        ["path-tracing", "Path tracing"], ["pbr", "PBR"], "reflections", "shadows",
      ],
    },
    {
      title: "Asks of your PC",
      any: true,
      choices: [["potato", "Very little"], ["low", "Little"], "medium", ["high", "A lot"]],
    },
  ],
  modpack: [
    {
      title: "Category",
      choices: [
        "adventure", "challenging", "combat", ["kitchen-sink", "Kitchen sink"], "lightweight",
        "magic", "multiplayer", "optimization", "quests", "technology",
      ],
    },
    {
      title: "Mod loader",
      any: true,
      choices: ["fabric", ["neoforge", "NeoForge"], "forge", "quilt"],
    },
  ],
};

export const nameOf = (choice: Group["choices"][number]) =>
  typeof choice === "string" ? choice : choice[0];
export const labelOf = (choice: Group["choices"][number]) =>
  typeof choice === "string" ? choice[0].toUpperCase() + choice.slice(1) : choice[1];

/** Turns the chosen categories into what the search needs. */
export function categories(of: Searched, chosen: ReadonlySet<string>) {
  return groups[of].flatMap((group) => {
    const names = group.choices.map(nameOf).filter((name) => chosen.has(name));
    if (names.length === 0) return [];
    return group.any ? [names] : names.map((name) => [name]);
  });
}

export function useFilter(of: Searched) {
  const [open, setOpen] = useState(false);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [sort, setSort] = useState<Sort | null>(null);
  const filter = useMemo<Filter>(
    () => ({ categories: categories(of, chosen), sort }),
    [of, chosen, sort],
  );
  return {
    groups: groups[of],
    filter,
    count: chosen.size,
    chosen,
    open,
    setOpen,
    setSort,
    toggle: (name: string) => {
      const next = new Set(chosen);
      if (!next.delete(name)) next.add(name);
      setChosen(next);
    },
    clear: () => setChosen(new Set()),
  };
}

export type Filtering = ReturnType<typeof useFilter>;
