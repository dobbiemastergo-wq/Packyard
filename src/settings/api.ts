import { invoke } from "@tauri-apps/api/core";
import type { Pack } from "../api";

export interface GameWindow {
  width: number;
  height: number;
}

/** What every pack uses. Null means that it is chosen automatically. */
export interface Defaults {
  /** In GB. */
  memory: number | null;
  window: GameWindow | null;
  java_args: string;
  /** Not to ask Windows for the fast graphics card. */
  windows_chooses_card: boolean;
  /** To play through the official launcher, also after signing in here. */
  official_launcher: boolean;
}

/** A setting that is missing follows the defaults, and null means automatic. */
export type PackSettings = Partial<Defaults> & {
  /** The program's path. Missing means that Minecraft chooses it. */
  java?: string;
};

/** In GB. */
export interface MemoryAdvice {
  total: number;
  /** With more than this, Windows and other programs run out. */
  most: number;
}

/** Whether there is enough free memory to play a pack now. */
export interface MemoryCheck {
  /** What the pack may use, in GB. */
  needs: number;
  /** In bytes. */
  free: number;
  enough: boolean;
}

export interface PackSettingsPage {
  own: PackSettings;
  defaults: Defaults;
  memory: MemoryAdvice;
  mods: number;
  /** What Packyard chooses for this pack. */
  suggested: number;
  /** What a pack this size usually needs, whatever is in the PC. */
  needed: number;
  /** The oldest Java that works, or 0 if that isn't known. */
  java_needed: number;
}

export interface Java {
  path: string;
  version: string;
  major: number;
}

export const appSettings = () =>
  invoke<{ defaults: Defaults; memory: MemoryAdvice; cards: string[] }>("app_settings");
export const saveAppSettings = (defaults: Defaults) =>
  invoke<void>("save_app_settings", { defaults });
export const checkMemory = (id: string) => invoke<MemoryCheck>("check_memory", { id });
export const packSettings = (id: string) => invoke<PackSettingsPage>("pack_settings", { id });
export const savePackSettings = (id: string, own: PackSettings) =>
  invoke<void>("save_pack_settings", { id, own });
export const renamePack = (id: string, name: string) => invoke<Pack>("rename_pack", { id, name });
export const packPicture = (id: string) => invoke<string | null>("pack_picture", { id });
/** The picture of the modpack on Modrinth that a pack was made from, the first time this is
 * asked. Both are image files as base64. */
export const ownPicture = (id: string) =>
  invoke<{ icon: string; behind: string | null } | null>("own_picture", { id });
export const setPackPicture = (id: string, picture: string, icon: string) =>
  invoke<void>("set_pack_picture", { id, picture, icon });
/** Goes back to the automatic landscape. */
export const removePackPicture = (id: string) => invoke<void>("remove_pack_picture", { id });
/** A landscape that the player chose. Another seed gives other hills. */
export interface PackCover {
  look: string;
  seed: number;
}
export const packCover = (id: string) => invoke<PackCover | null>("pack_cover", { id });
/** This and a picture replace each other. */
export const setPackCover = (id: string, cover: PackCover, icon: string) =>
  invoke<void>("set_pack_cover", { id, cover, icon });
export const listJavas = () => invoke<Java[]>("list_javas");
/** Null when the player closed the file picker. */
export const chooseJava = () => invoke<Java | null>("choose_java");
