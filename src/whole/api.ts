import { invoke } from "@tauri-apps/api/core";
import { type Loader, type Pack, reporting, type Step } from "../api";
import type { Backup } from "../updateApi";

export interface PackVersion {
  id: string;
  number: string;
  minecraft: string[];
  is_release: boolean;
}

/** Versions of the modpack that are newer than the player's, newest first. */
export interface NewerVersions {
  versions: PackVersion[];
  best: string | null;
}

interface Basics {
  version: string;
  minecraft: string;
  loader: Loader;
  loader_version: string;
}

export interface Change {
  kind: "added" | "updated" | "removed" | "switchedon" | "switchedoff";
  title: string;
  icon_url: string | null;
  from: string | null;
  to: string | null;
}

export interface Report {
  name: string;
  from: Basics;
  to: Basics;
  changes: Change[];
  /** Mods the player added, which stay. */
  yours: string[];
  /** What the player removed earlier, which stays away. */
  stays_out: string[];
  /** What the player added that doesn't work with the rest. */
  left_out: LeftOut[];
  /** Mods that a code says nothing about. */
  unknown: string[];
  warnings: string[];
  settings: number;
  /** Settings files that both sides changed. */
  settings_kept: number;
  /** How many files of the code are no longer on Modrinth. */
  missing: number;
  /** The pack's own Java, if it stops being used because it can't run the new Minecraft. */
  old_java: number | null;
}

export interface LeftOut {
  title: string;
  reason: string;
}

export type From =
  | { kind: "modrinth"; version: string }
  | { kind: "code"; code: string }
  | { kind: "file" };

/** Null if the pack didn't come from Modrinth. */
export const newerVersions = (id: string) => invoke<NewerVersions | null>("newer_versions", { id });
/** The modpack's own version for another Minecraft. Null if it has none. */
export const packEdition = (id: string, minecraft: string, loader: Loader) =>
  invoke<PackVersion | null>("pack_edition", { id, minecraft, loader });
/** Null when the player closes the file picker. */
export const checkWhole = (id: string, from: From, onStep: (step: Step) => void) =>
  invoke<Report | null>("check_whole", { id, from, progress: reporting(onStep) });
export const comparePack = (id: string, code: string, onStep: (step: Step) => void) =>
  invoke<Report>("compare_pack", { id, code, progress: reporting(onStep) });
export const applyWhole = (
  id: string,
  choices: { keep_extra: boolean; pack_settings: boolean },
  onStep: (step: Step) => void,
) => invoke<{ pack: Pack; backup: Backup; left_out: LeftOut[] }>("apply_whole", {
    id,
    choices,
    progress: reporting(onStep),
  });
