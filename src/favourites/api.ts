import { invoke } from "@tauri-apps/api/core";
import { type Loader, type Pack, reporting, type Step } from "../api";
import type { Kind } from "../contentApi";

/** A project on Modrinth, in a list of favourites or in a collection. */
export interface Item {
  project_id: string;
  kind: Kind;
  title: string;
  icon_url: string | null;
}

export interface Collection {
  name: string;
  description: string;
  icon_url: string | null;
  items: Item[];
  /** How many projects can't be in a pack by themselves, such as modpacks. */
  others: number;
  /** The Minecraft version and mod loader that most of it is for. */
  suggested: [string, Loader] | null;
}

export interface Started {
  pack: Pack;
  left_out: { title: string; reason: string }[];
  notes: string[];
}

export const listFavourites = () => invoke<Item[]>("favourites");
export const setFavourite = (item: Item, on: boolean) =>
  invoke<Item[]>("set_favourite", { item, on });
/** By the address of its page on Modrinth. */
export const findCollection = (link: string) => invoke<Collection>("find_collection", { link });
/** Ids of the projects that work with this Minecraft version and mod loader. */
export const whichFit = (items: readonly Item[], minecraft: string, loader: Loader) =>
  invoke<string[]>("which_fit", { items, minecraft, loader });
export const createPackWith = (
  name: string,
  minecraft: string,
  loader: Loader,
  items: readonly Item[],
  onStep: (step: Step) => void,
  loaderVersion?: string,
) =>
  invoke<Started>("create_pack_with", {
    name,
    minecraft,
    loader,
    loaderVersion,
    items,
    progress: reporting(onStep),
  });
