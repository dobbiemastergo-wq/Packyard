import { invoke } from "@tauri-apps/api/core";

export type Value =
  | { kind: "switch"; value: boolean }
  /** As it is written, because 1.0 and 1 aren't always the same. */
  | { kind: "number"; value: string }
  | { kind: "text"; value: string };

export type ModSetting = Value & {
  /** The sections it is in, and then its own name. */
  name: string[];
  /** What the file says about it. */
  about: string;
  /** The only values it can have, if the file says so. */
  options: string[];
  min: number | null;
  max: number | null;
  default: string | null;
};

export interface SettingsFile {
  /** In the config folder. */
  path: string;
  /** The mod it belongs to, if that is clear. */
  title: string | null;
  icon_url: string | null;
  settings: ModSetting[];
  /** Whether there is more in it, that can only be changed as text. */
  more: boolean;
}

/** The change that would be undone now. */
export interface Undo {
  path: string;
  /** Null if the text was changed. */
  name: string[] | null;
}

export type Changed = Pick<SettingsFile, "path" | "settings" | "more"> & { undo: Undo | null };

export const modSettings = (id: string) =>
  invoke<{ files: SettingsFile[]; undo: Undo | null }>("mod_settings", { id });
export const settingsText = (id: string, path: string) =>
  invoke<string>("mod_settings_text", { id, path });
export const changeSetting = (id: string, path: string, setting: ModSetting, to: Value) => {
  const from = { kind: setting.kind, value: setting.value };
  return invoke<Changed>("change_mod_setting", { id, path, name: setting.name, from, to });
};
/** `from` is the text that the player started with. */
export const saveText = (id: string, path: string, from: string, to: string) =>
  invoke<Changed>("save_mod_settings_text", { id, path, from, to });
export const undoSettings = (id: string) => invoke<Changed>("undo_mod_settings", { id });

export interface KeyUse {
  /** What the game calls it, such as `key.jei.showRecipe`. */
  id: string;
  name: string;
  /** The mod's. */
  title: string;
  icon_url: string | null;
}
export interface KeyClash {
  key: string;
  uses: KeyUse[];
}
export interface Keys {
  /** Keys that two or more mods use. */
  clashes: KeyClash[];
  /** Every key that does something, also in the game itself. */
  used: string[];
}
export const keys = (id: string) => invoke<Keys>("keys", { id });
/** `from` is the key that the player saw. */
export const changeKey = (id: string, name: string, from: string, to: string) =>
  invoke<Keys>("change_key", { id, name, from, to });
