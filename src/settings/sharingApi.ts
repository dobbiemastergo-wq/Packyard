import { invoke } from "@tauri-apps/api/core";

export interface SharingChoices {
  options: boolean;
  mods: boolean;
  /** Ids of the packs that keep their own. */
  excluded: string[];
}

export interface SharingReport {
  packs: number;
  /** Names of the packs that couldn't be changed now. */
  skipped: string[];
}

export interface PackSharing {
  on: boolean;
  included: boolean;
  replaced: boolean;
}

export const sharingChoices = () => invoke<SharingChoices>("sharing_choices");
/** `from` is the pack whose options the others get when sharing them is switched on. */
export const chooseSharing = (choices: SharingChoices, from?: string) =>
  invoke<SharingReport>("choose_sharing", { choices, from: from ?? null });
export const shareSettings = () => invoke<SharingReport>("share_settings");
export const packSharing = (id: string) => invoke<PackSharing>("pack_sharing", { id });
export const putBackOwnSettings = (id: string) => invoke<void>("put_back_own_settings", { id });
