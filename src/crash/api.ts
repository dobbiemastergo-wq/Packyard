import { invoke } from "@tauri-apps/api/core";
import type { Related } from "../modPage/api";
import type { Backup } from "../updateApi";

export interface CrashMod {
  path: string;
  title: string;
  /** Whether the last update changed it. */
  updated: boolean;
}

/** What most likely went wrong. */
export type Cause =
  /** Both in GB. Nothing more means that the PC has no more to give. */
  | { kind: "memory"; now: number; more: number | null }
  | { kind: "pc_memory" | "java" | "graphics" | "java_crash" | "unknown" }
  /** `off` is the missing mod, if it is only switched off. */
  | { kind: "missing"; text: string; id: string; by: string; off: CrashMod | null }
  /** `off` can be switched off to solve the first text. */
  | { kind: "misfit"; texts: string[]; off: CrashMod | null }
  /** Blamed by name, the most likely first. */
  | { kind: "mods"; mods: CrashMod[] }
  /** Only busy when it went wrong. */
  | { kind: "unsure"; mods: CrashMod[] };

export interface Crash {
  at: number;
  reached_menu: boolean;
  cause: Cause;
  details: string;
  /** Going back to this backup undoes the last update. */
  undo: Backup | null;
  /** The mod that couldn't read its settings, which can be reset. */
  reset: CrashMod | null;
}

/** Null when the last game went fine, or when the player doesn't want to know. */
export const lastCrash = (id: string) => invoke<Crash | null>("last_crash", { id });
export const dismissCrash = (id: string, at: number) =>
  invoke<void>("dismiss_crash", { id, at });
export const missingMod = (id: string, by: string, missing: string) =>
  invoke<Related | null>("missing_mod", { id, by, missing });
export const resetModSettings = (id: string, file: string) =>
  invoke<void>("reset_mod_settings", { id, file });
export const giveMemory = (id: string, memory: number) =>
  invoke<void>("give_memory", { id, memory });
export const explainsCrashes = () => invoke<boolean>("explains_crashes");
export const explainCrashes = (explain: boolean) => invoke<void>("explain_crashes", { explain });
