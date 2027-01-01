import { invoke } from "@tauri-apps/api/core";
import { type Pack, reporting, type Step } from "./api";

export interface Update {
  key: string;
  title: string;
  icon_url: string | null;
  from: string | null;
  to: string;
  risk: "safe" | "needs_a_look" | "would_break";
  reasons: string[];
  also_adds: string[];
  /** The newest version, if `to` is an older one because this doesn't work. */
  newer: { version: string; reason: string } | null;
}

/** Updates that can't be used until the mods in `by` have a new version. */
export interface HeldBack {
  by: string[];
  /** What to switch off to get `updates` now. */
  off: string[];
  icon_url: string | null;
  reasons: string[];
  updates: Update[];
  can_switch_off: boolean;
  /** Other mods that can be switched off instead. */
  instead: { group: number; off: string[]; updates: Update[] }[];
}

export interface UpdateReport {
  updates: Update[];
  held_back: HeldBack[];
  already_broken: string[];
  unchecked: { title: string; reason: string }[];
}

export interface Backup {
  id: string;
  /** Seconds since 1970. */
  created: number;
  reason: string;
  /** What the player calls it. */
  name: string | null;
  worlds: string[];
  /** Null for older backups. */
  minecraft: string | null;
  /** `path` is null for the Minecraft and loader versions. */
  changes: { path: string | null; title: string; from: string | null; to: string }[];
}

export interface LastRun {
  /** Going back to this backup undoes the update. */
  backup: Backup;
  state: "not_played" | "playing" | "fine" | "crashed" | "unclear";
  reached_menu: boolean;
  suspects: { title: string; updated: boolean }[];
  details: string;
}

export const checkUpdates = (id: string, onStep: (step: Step) => void) =>
  invoke<UpdateReport>("check_updates", { id, progress: reporting(onStep) });
export const applyUpdates = (id: string, keys: string[], onStep: (step: Step) => void) =>
  invoke<{ pack: Pack; backup: Backup }>("apply_updates", {
    id,
    keys,
    progress: reporting(onStep),
  });
/** Switches off what holds back a group of updates, and applies those. */
export const applyHeldBack = (id: string, group: number, onStep: (step: Step) => void) =>
  invoke<{ pack: Pack; backup: Backup }>("apply_held_back", {
    id,
    group,
    progress: reporting(onStep),
  });
export const lastRun = (id: string) => invoke<LastRun | null>("last_run", { id });
/** The mods and settings of the last game that didn't crash. */
export interface Working {
  /** Seconds since 1970. */
  at: number;
  minecraft: string;
}
/** Null if no game went fine yet, or the pack is still the same as then. */
export const lastWorking = (id: string) => invoke<Working | null>("last_working", { id });
export const restoreWorking = (id: string, onStep: (step: Step) => void) =>
  invoke<Pack>("restore_working", { id, progress: reporting(onStep) });
export const listBackups = (id: string) => invoke<Backup[]>("list_backups", { id });
export const backUp = (id: string, onStep: (step: Step) => void) =>
  invoke<Backup>("back_up", { id, progress: reporting(onStep) });
/** An empty name takes it away. */
export const nameBackup = (id: string, backup: string, name: string) =>
  invoke<void>("name_backup", { id, backup, name });
export const restoreBackup = (
  id: string,
  backup: string,
  worlds: boolean,
  onStep: (step: Step) => void,
) => invoke<Pack>("restore_backup", { id, backup, worlds, progress: reporting(onStep) });
