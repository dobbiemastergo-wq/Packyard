import { invoke } from "@tauri-apps/api/core";

/** The player's own group of mods in a pack. */
export interface ModGroup {
  name: string;
  /** The paths of its mods. */
  paths: string[];
}

export interface Schematic {
  path: string;
  name: string;
  size: number;
  /** The mods in the pack that open it. */
  mods: string[];
}

/** What the list of a pack's files shows besides the files themselves. */
export interface Contents {
  /** Paths of the resource packs that the game uses. The first one wins. */
  in_use: string[];
  groups: ModGroup[];
  /** When files were added, by path, in seconds since 1970. */
  added: Record<string, number>;
  /** Null when the pack has no mod for them. */
  schematics: Schematic[] | null;
  /** The paths of what the player added to a modpack. Found out separately. */
  yours?: string[] | null;
}

/** The paths of what the player added to a modpack. Null if it isn't one. */
export const addedByYou = (id: string) => invoke<string[] | null>("added_by_you", { id });
export const contents = (id: string) => invoke<Contents>("contents", { id });
/** Gives the new order. */
export const orderResourcePacks = (id: string, paths: string[]) =>
  invoke<string[]>("order_resource_packs", { id, paths });
/** Makes a group of these mods, or changes the one called `old`. Without mods it is gone. */
export const saveModGroup = (id: string, old: string | null, name: string, paths: string[]) =>
  invoke<void>("save_mod_group", { id, old, name, paths });
export const removeSchematic = (id: string, path: string) =>
  invoke<void>("remove_schematic", { id, path });
/** The other packs with a mod that opens it. */
export const schematicTargets = (id: string, path: string) =>
  invoke<{ id: string; name: string }[]>("schematic_targets", { id, path });
export const copySchematic = (id: string, path: string, to: string) =>
  invoke<void>("copy_schematic", { id, path, to });
