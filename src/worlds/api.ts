import { invoke } from "@tauri-apps/api/core";
import { type Pack, reporting, type SearchPage, type Step } from "../api";
import type { Filter } from "../search/filters";

export interface RecentWorld {
  pack_id: string;
  /** The name of its folder, which is how a pack's worlds are told apart. */
  folder: string;
  name: string;
  /** Seconds since 1970, like every time here. */
  last_played: number;
}

export interface Advancement {
  title: string;
  description: string;
  done: boolean;
  done_at: number | null;
}

export interface Rule {
  id: string;
  name: string;
  /** `true`, `false` or a number. */
  value: string;
}

/** Only what has to change. */
export interface WorldChanges {
  name?: string;
  difficulty?: string;
  cheats?: boolean;
  rules: { id: string; value: string }[];
}

/** All stacks of something together. */
export interface Carried {
  name: string;
  count: number;
}

/** What could be taken out of a world to make it smaller. */
export interface Land {
  chunks: number;
  /** The shortest visit first. */
  choices: { seconds: number; chunks: number; bytes: number }[];
}

export interface Area {
  /** Such as `minecraft:overworld`. */
  dimension: string;
  /** The middle, in blocks. */
  x: number;
  z: number;
  /** How many chunks it goes on to every side: 1, 3, 7 or 15. */
  reach: number;
}

export interface AreaChoices {
  dimensions: { id: string; name: string }[];
  /** Where the player is now, in blocks. */
  standing: { dimension: string; x: number; z: number } | null;
}

export interface Map {
  path: string;
  /** Names of the worlds in it. */
  names: string[];
  /** The Minecraft version of a world that is newer than the pack's. */
  newer: string | null;
}

export interface Sorted {
  maps: Map[];
  /** Why these maps can't be used. */
  refused: string[];
  /** Paths of what isn't a map. */
  others: string[];
}

export interface WorldDetails {
  /** As text, because it can be larger than what a number here can hold. */
  seed: string | null;
  difficulty: string | null;
  hardcore: boolean;
  cheats: boolean | null;
  rules: Rule[];
  /** Those that are done come first. */
  advancements: { name: string; advancements: Advancement[] }[];
}

export interface DataPack {
  file: string;
  title: string;
  version: string | null;
  /** Null if it isn't from Modrinth. */
  project_id: string | null;
  icon_url: string | null;
  on: boolean;
}

export interface Friend {
  uuid: string;
  name: string;
}

export const recentWorlds = () => invoke<RecentWorld[]>("recent_worlds");
/** Returns the name of the installation to pick in the official launcher, or null if the game started. */
export const playWorld = (id: string, world: string, onStep: (step: Step) => void) =>
  invoke<string | null>("play_world", { id, world, progress: reporting(onStep) });
/**
 * Adds e4mc if the pack doesn't have it. `straight` says whether the game goes straight
 * to the world, which old versions can't. If the game didn't start, the official launcher
 * opens, and `installation` is what to pick there. Null is the pack itself.
 */
export const playWithFriends = (
  id: string,
  world: string,
  anyone: boolean,
  onStep: (step: Step) => void,
) =>
  invoke<{
    pack: Pack;
    installation: string | null;
    started: boolean;
    straight: boolean;
  }>("play_with_friends", {
    id,
    world,
    anyone,
    progress: reporting(onStep),
  });

export const worldDetails = (id: string, world: string) =>
  invoke<WorldDetails>("world_details", { id, world });

/** These four make a backup of the world first. */
export const changeWorldSettings = (id: string, world: string, changes: WorldChanges) =>
  invoke<void>("change_world_settings", { id, world, changes });
export const restoreInventory = (id: string, world: string, backup: string) =>
  invoke<void>("restore_inventory", { id, world, backup });
/** Gives whether all of the area was in the backup. What wasn't stays as it is. */
export const restoreArea = (id: string, world: string, backup: string, area: Area) =>
  invoke<boolean>("restore_area", { id, world, backup, area });
export const makeWorldSmaller = (
  id: string,
  world: string,
  seconds: number,
  onStep: (step: Step) => void,
) => invoke<void>("make_world_smaller", { id, world, seconds, progress: reporting(onStep) });

export const carriedInBackup = (id: string, world: string, backup: string) =>
  invoke<Carried[]>("carried_in_backup", { id, world, backup });
export const areaChoices = (id: string, world: string, backup: string) =>
  invoke<AreaChoices>("area_choices", { id, world, backup });
/** False when the player closes the file picker. */
export const saveWorldZip = (
  id: string,
  world: string,
  name: string,
  onStep: (step: Step) => void,
) => invoke<boolean>("save_world_zip", { id, world, name, progress: reporting(onStep) });
export const worldLand = (id: string, world: string, onStep: (step: Step) => void) =>
  invoke<Land>("world_land", { id, world, progress: reporting(onStep) });

/** Finds the worlds among files and folders on this PC. */
export const sortMaps = (id: string, paths: string[]) =>
  invoke<Sorted>("sort_maps", { id, paths });
/** Null when the player closes the file picker. */
export const chooseMaps = (id: string) => invoke<Sorted | null>("choose_maps", { id });
/** Gives the names of the worlds that were added. */
export const addMap = (id: string, path: string, onStep: (step: Step) => void) =>
  invoke<string[]>("add_map", { id, path, progress: reporting(onStep) });

export const listDataPacks = (id: string, world: string) =>
  invoke<DataPack[]>("list_data_packs", { id, world });
export const searchDataPacks = (text: string, minecraft: string, filter: Filter, offset: number) =>
  invoke<SearchPage>("search_data_packs", { text, minecraft, filter, offset });
export const addDataPack = (
  id: string,
  world: string,
  project: string,
  onStep: (step: Step) => void,
) =>
  invoke<{ also_added: string[]; notes: string[] }>("add_data_pack", {
    id,
    world,
    project,
    progress: reporting(onStep),
  });
export const removeDataPack = (id: string, world: string, file: string, backUp: boolean) =>
  invoke<void>("remove_data_pack", { id, world, file, backUp });

/** One list for every pack. Adding and removing give the new list. */
export const listFriends = () => invoke<Friend[]>("list_friends");
export const addFriend = (name: string) => invoke<Friend[]>("add_friend", { name });
export const removeFriend = (uuid: string) => invoke<Friend[]>("remove_friend", { uuid });
