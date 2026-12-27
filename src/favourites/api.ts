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
  /** As in the address of its page. */
  id: string;
  name: string;
  description: string;
  icon_url: string | null;
  items: Item[];
  /** How many projects can't be in a pack by themselves, such as modpacks. */
  others: number;
  /** The Minecraft version and mod loader that most of it is for. */
  suggested: [string, Loader] | null;
}

/** The collection that a new pack keeps an eye on. */
export interface Following {
  id: string;
  name: string;
  /** Projects in it that the player has had the choice about. */
  seen: string[];
}

/** What a collection has that the pack made from it doesn't know about yet. */
export interface CollectionNews {
  name: string;
  link: string;
  /** Added to it since, and working with this pack. */
  items: Item[];
  /** How many more were added but have no version for this pack yet. */
  waiting: number;
  problem: string | null;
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
/** Null if the pack doesn't follow a collection. */
export const collectionNews = (id: string) =>
  invoke<CollectionNews | null>("collection_news", { id });
export const collectionSeen = (id: string, projects: string[]) =>
  invoke("collection_seen", { id, projects });
export const stopFollowing = (id: string) => invoke("stop_following", { id });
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
  following?: Following,
) =>
  invoke<Started>("create_pack_with", {
    name,
    minecraft,
    loader,
    loaderVersion,
    items,
    following,
    progress: reporting(onStep),
  });
