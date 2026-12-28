import { invoke } from "@tauri-apps/api/core";
import type { Place as OrePlace } from "./ores";

export type Dimension = "overworld" | "nether" | "end";
export type Point = [number, number];

/** Which world the map shows. */
export interface View {
  minecraft: string;
  large: boolean;
  seed: string;
  dimension: Dimension;
}

export interface SeedWorld {
  pack_id: string;
  pack_name: string;
  folder: string;
  name: string;
  minecraft: string;
  seed: string;
  large: boolean;
  player: { x: number; z: number; dimension: Dimension } | null;
  death: { x: number; y: number; z: number; dimension: Dimension } | null;
}

export interface MapInfo {
  biomes: { id: number; key: string; dimension: Dimension }[];
  structures: { kind: string; dimension: Dimension; spacing: number }[];
}

export interface Place {
  kind: string;
  x: number;
  z: number;
  /** Elytra or enchanted golden apples there, where that can be worked out. */
  prize?: number | null;
}

export interface Places {
  places: Place[];
  /** Chunks where slimes appear. */
  slime: Point[];
}

/** Something that has to be near spawn. */
export type Want = { structure: string } | { biome: number };
export const seedFind = (minecraft: string, wants: Want[], within: number) =>
  invoke<{ seed: string | null; tried: number }>("seed_find", { minecraft, wants, within });
export const createWorld = (pack: string, name: string, seed: string, large: boolean, creative: boolean) =>
  invoke<string>("create_world", { pack, name, seed, large, creative });
/** Marks places in the pack's map mods, and says how many weren't there yet. */
export const sendWaypoints = ([pack, world]: [string, string], dimension: Dimension, places: { name: string; x: number; z: number }[]) =>
  invoke<number>("send_waypoints", { pack, world, dimension, places });
export const seedWorlds = () => invoke<SeedWorld[]>("seed_worlds");
/** Null if worlds of this version can't be worked out. */
export const seedInfo = (minecraft: string) => invoke<MapInfo | null>("seed_info", { minecraft });
export const seedFromText = (text: string) => invoke<string | null>("seed_from_text", { text });
/** The pack and folder of a world of the player's. */
export type Own = [pack: string, folder: string] | null;

/** With a world of the player's, what it already has shows as it really is. */
export const seedTile = (view: View, world: Own, scale: number, x: number, z: number) =>
  invoke<ArrayBuffer>("seed_tile", { view, world, scale, x, z });
/** The chunks that a world has. */
export const seedExplored = ([pack, world]: [string, string], dimension: Dimension) =>
  invoke<Point[]>("seed_explored", { pack, world, dimension });
export const seedPlaces = (view: View, kinds: string[], x: Point, z: Point) =>
  invoke<Places>("seed_places", { view, kinds, x, z });
export const seedSpawn = (view: View) => invoke<Point>("seed_spawn", { view });
export const nearestStructure = (view: View, kind: string, from: Point, withPrize = false) =>
  invoke<Point | null>("seed_nearest_structure", { view, kind, from, withPrize });
export const routePlaces = (view: View, kind: string, from: Point, want: number, withPrize: boolean) =>
  invoke<Place[]>("seed_route_places", { view, kind, from, want, withPrize });
export const nearestBiome = (view: View, biome: number, from: Point) =>
  invoke<Point | null>("seed_nearest_biome", { view, biome, from });

/** The releases that the mining height tool knows, newest first. */
export const oreVersions = () => invoke<string[]>("ore_versions");
export const oreData = (minecraft: string) => invoke<OrePlace[]>("ore_data", { minecraft });
