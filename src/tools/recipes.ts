export interface RecipeItem {
  id: string;
  name: string;
  from: string;
  craftable: boolean;
}

export interface Book {
  minecraft: string;
  items: RecipeItem[];
}

export interface Slot {
  items: string[];
  tag: string | null;
}

export interface Recipe {
  station: string;
  slots: (Slot | null)[];
  shapeless: boolean;
  makes: string;
  count: number;
}

export interface RecipesOf {
  makes: Recipe[];
  uses: Recipe[];
  uses_total: number;
}

/** As many as are shown at once. */
export const most = 60;

/** The items with all of these words in their name or mod, the closest names first. */
export function matching(items: RecipeItem[], search: string): RecipeItem[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const whole = words.join(" ");
  const rank = (item: RecipeItem) => {
    const name = item.name.toLowerCase();
    const close = name === whole ? 0 : name.startsWith(whole) ? 1 : words.every((w) => name.includes(w)) ? 2 : 3;
    return close * 2 + (item.craftable ? 0 : 1);
  };
  return items
    .filter((item) => {
      const text = `${item.name} ${item.from} ${item.id}`.toLowerCase();
      return words.every((w) => text.includes(w));
    })
    .map((item) => [rank(item), item] as const)
    .sort((a, b) => a[0] - b[0] || a[1].name.length - b[1].name.length)
    .slice(0, most)
    .map(([, item]) => item);
}

const stations: Record<string, string> = {
  crafting: "Crafting table",
  smithing: "Smithing table",
  smelting: "Furnace",
  blasting: "Blast furnace",
  smoking: "Smoker",
  campfire: "Campfire",
  stonecutting: "Stonecutter",
};

/** What a recipe is made with. A mod's own kind is named after the mod and the kind. */
export function stationName(station: string) {
  if (stations[station]) return stations[station];
  const [mod, way = mod] = station.split(":");
  const words = `${mod === "minecraft" ? "" : `${mod}: `}${way.split("/").pop()}`.replace(/_/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}
