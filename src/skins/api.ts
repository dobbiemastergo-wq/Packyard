import { invoke } from "@tauri-apps/api/core";

/** How wide the arms are: 4 pixels for classic, 3 for slim. */
export type Arms = "classic" | "slim";

export const armNames: Record<Arms, string> = { classic: "Classic", slim: "Slim" };

export interface Skin {
  id: string;
  name: string;
  arms: Arms;
  /** The 64×64 PNG, as base64. */
  png: string;
}

export const listSkins = () => invoke<{ skins: Skin[]; unreadable: string[] }>("list_skins");
/** Adds a new skin when `id` is null, and otherwise changes that skin. */
export const saveSkin = (id: string | null, name: string, arms: Arms, png: string) =>
  invoke<Skin>("save_skin", { id, name, arms, png });
export const deleteSkin = (id: string) => invoke<void>("delete_skin", { id });
/** A skin as a player wears it now. */
export type WornSkin = Omit<Skin, "id">;
export const playerSkin = (name: string) => invoke<WornSkin>("player_skin", { name });
export const playerCape = (name: string) =>
  invoke<{ name: string; png: string }>("player_cape", { name });
/** Gives the name of the saved file, or null when the player closed the file picker. */
export const exportSkin = (id: string) => invoke<string | null>("export_skin", { id });
export const showExportedSkin = () => invoke<void>("show_exported_skin");
export const openSkinSite = () => invoke<void>("open_skin_site");
