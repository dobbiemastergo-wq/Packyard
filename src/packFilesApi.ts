import { invoke } from "@tauri-apps/api/core";
import type { Notice } from "./App";
import { type Pack, reporting, type Step } from "./api";

/** Something a pack should have, that only its CurseForge page offers. */
export interface Missing {
  /** Null when the pack file doesn't say. */
  name: string | null;
  page: string;
  folder: string;
}

export interface Collected {
  pack: Pack;
  missing: Missing[];
  added: string[];
}

export type Format = "modrinth" | "curseforge" | "zip" | "packyard";

export interface Imported {
  pack: Pack;
  missing: Missing[];
  note: string | null;
}

export function importedNotice({ pack, note }: Imported): Notice {
  const text = `${pack.name} was imported`;
  return note ? { text: `${text}. ${note}`, stay: true } : { text };
}

/** Null when the player closes the file picker, here and below. */
export const importPack = (onStep: (step: Step) => void) =>
  invoke<Imported | null>("import_pack", {
    progress: reporting(onStep),
  });
/** A file or folder of a pack that isn't a mod or a mod's settings. */
export interface Extra {
  name: string;
  /** Whether it goes in when the player doesn't choose. */
  included: boolean;
}

/** The file's name, or nothing when the player closes the file picker. */
export const saveHelpFile = (id: string) => invoke<string | null>("save_help_file", { id });
export const exportExtras = (id: string) => invoke<Extra[]>("export_extras", { id });
/**
 * Resolves to the names of files that couldn't be put in. Without `extras`, the
 * ones that belong in every pack go in.
 */
export const exportPack = (id: string, format: Format, extras: string[] | null) =>
  invoke<string[] | null>("export_pack", { id, format, extras });
export const missingFiles = (id: string) => invoke<Missing[]>("missing_files", { id });
export const skipMissing = (id: string, page: string) =>
  invoke<Missing[]>("skip_missing", { id, page });
export const openMissing = (id: string, page: string) => invoke<void>("open_missing", { id, page });
export const collectDownloads = (id: string, since: number, opened: string) =>
  invoke<Collected>("collect_downloads", { id, since, opened });
export const chooseDownload = (id: string, page: string) =>
  invoke<Collected | null>("choose_download", { id, page });
