import { invoke } from "@tauri-apps/api/core";
import { type Pack, reporting, type Step } from "../api";

/** Times are in seconds since 1970. */
export interface PackInfo {
  group: string | null;
  last_played: number | null;
  created: number | null;
  worlds: number;
  /** Shown before the other packs. */
  pinned: boolean;
}

export interface Waiting {
  /** The number of a newer version of the whole modpack. */
  modpack: string | null;
  files: number;
}

/** By the id of each pack. */
export const library = () => invoke<Record<string, PackInfo>>("library");
/** How long each pack was played, in seconds. */
export const playTimes = () => invoke<Record<string, number>>("play_times");
export const setGroup = (id: string, group: string | null) =>
  invoke<void>("set_group", { id, group });
export const pinPack = (id: string, pinned: boolean) =>
  invoke<void>("pin_pack", { id, pinned });
export const copyPack = (
  id: string,
  name: string,
  worlds: boolean,
  onStep: (step: Step) => void,
) => invoke<Pack>("copy_pack", { id, name, worlds, progress: reporting(onStep) });
export const waitingUpdates = (id: string) => invoke<Waiting>("waiting_updates", { id });
