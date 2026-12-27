import { invoke } from "@tauri-apps/api/core";
import { type Pack, reporting, type Step } from "../api";

export interface WorldBackup {
  id: string;
  /** Seconds since 1970, like every time here. */
  created: number;
  reason: string;
  /** Part of a backup of the whole pack. */
  of_pack: boolean;
}

export interface World {
  /** The name of its folder, which no other world in the pack has. */
  folder: string;
  name: string;
  /** False when only backups of it are left. */
  here: boolean;
  last_played: number | null;
  mode: string | null;
  minecraft: string | null;
  size: number;
  /** Whether the game can go straight to it when it starts. */
  can_play: boolean;
  /** Whether there is a mod that opens it for friends. */
  for_friends: boolean;
  /** Whether that mod can keep everyone else out. */
  can_lock: boolean;
  /** Newest first. */
  backups: WorldBackup[];
}

export interface Screenshot {
  name: string;
  taken: number;
}

export interface LogFile {
  name: string;
  kind: "log" | "crash" | "java";
  changed: number;
}

/** Private things are already taken out. */
export interface LogText {
  text: string;
  /** The start was left out because it is so long. */
  cut: boolean;
  crashed: boolean;
  suspects: string[];
  details: string;
}

export interface PlayTime {
  seconds: number;
  last_played: number | null;
}

/** When worlds are backed up by themselves. */
export interface PlayBackups {
  before: boolean;
  after: boolean;
  keep: number;
}

/** A world of normal Minecraft, which the official launcher keeps. */
export interface LauncherWorld extends World {
  /** Last played in a newer Minecraft than the pack has. */
  newer: boolean;
}

/** With a pack, it also says which are too new for that. */
export const launcherWorlds = (id: string | null) =>
  invoke<LauncherWorld[]>("launcher_worlds", { id });
/** Copies one to a pack, and gives the name of its folder there. */
export const bringWorld = (id: string, world: string, onStep: (step: Step) => void) =>
  invoke<string>("bring_world", { id, world, progress: reporting(onStep) });
/** Copies them to a new pack without mods. */
export const packOfWorlds = (worlds: string[], onStep: (step: Step) => void) =>
  invoke<Pack>("pack_of_worlds", { worlds, progress: reporting(onStep) });

/** The packs with worlds that were played, but not backed up afterwards. */
export const missedBackups = () => invoke<{ packs: string[]; at: number }>("missed_backups");
/** Says that what was missed at that time has a backup now. */
export const caughtUp = (at: number) => invoke<void>("caught_up", { at });

export const listWorlds = (id: string) => invoke<World[]>("list_worlds", { id });
export const backUpWorld = (id: string, world: string) =>
  invoke<void>("back_up_world", { id, world });
export const playBackups = () => invoke<PlayBackups>("play_backups");
export const savePlayBackups = (choices: PlayBackups) =>
  invoke<void>("save_play_backups", { choices });
/**
 * Backs up the worlds that changed, if the player wants that at this moment. Gives
 * what went wrong, and only fails when it is stopped or something else is busy.
 */
export const backUpPlayed = (
  id: string,
  moment: "before" | "after",
  onStep: (step: Step) => void,
) => invoke<string | null>("back_up_played", { id, moment, progress: reporting(onStep) });
export const restoreWorld = (id: string, world: string, backup: string) =>
  invoke<void>("restore_world", { id, world, backup });
/** Gives the name of the copy's folder. */
export const copyWorld = (id: string, world: string, to: string) =>
  invoke<string>("copy_world", { id, world, to });
export const deleteWorld = (id: string, world: string) =>
  invoke<void>("delete_world", { id, world });
export const deleteWorldBackup = (id: string, backup: string) =>
  invoke<void>("delete_world_backup", { id, backup });
/** Empty when the world has no picture. */
export const worldIcon = (id: string, world: string) =>
  invoke<ArrayBuffer>("world_icon", { id, world });

export const listScreenshots = (id: string) => invoke<Screenshot[]>("list_screenshots", { id });
export const readScreenshot = (id: string, name: string) =>
  invoke<ArrayBuffer>("read_screenshot", { id, name });
export const deleteScreenshot = (id: string, name: string) =>
  invoke<void>("delete_screenshot", { id, name });
export const showScreenshot = (id: string, name: string) =>
  invoke<void>("show_screenshot", { id, name });

export const listLogs = (id: string) => invoke<LogFile[]>("list_logs", { id });
export const readLog = (id: string, name: string) => invoke<LogText>("read_log", { id, name });

export const shareLog = (id: string, name: string) => invoke<string>("share_log", { id, name });

export const playTime = (id: string) => invoke<PlayTime>("play_time", { id });
export const openPackFolder = (id: string) => invoke<void>("open_pack_folder", { id });
