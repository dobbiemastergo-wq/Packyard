import { invoke } from "@tauri-apps/api/core";
import { type Loader, type Pack, reporting, type Step } from "./api";

export interface MovedMod {
  title: string;
  icon_url: string | null;
  from: string | null;
  /** Null if it doesn't come along. */
  to: string | null;
  fate: "works" | "needs_a_look" | "left_out" | "not_needed";
  reasons: string[];
}

export interface MoveReport {
  minecraft: string;
  loader: Loader;
  loader_version: string;
  /** The new Minecraft version is older, which can break worlds. */
  older: boolean;
  worlds: string[];
  mods: MovedMod[];
  also_adds: string[];
}

export interface Target {
  minecraft: string;
  loader: Loader;
}

/** With no `loaderVersion`, it checks the recommended one. */
export const checkMove = (
  id: string,
  { minecraft, loader, loaderVersion }: Target & { loaderVersion?: string },
  onStep: (step: Step) => void,
) =>
  invoke<MoveReport>("check_move", {
    id,
    minecraft,
    loader,
    loaderVersion,
    progress: reporting(onStep),
  });
/** Changes the pack itself, in the way the last check found. */
export const movePack = (id: string, { minecraft, loader }: Target, onStep: (step: Step) => void) =>
  invoke<{ pack: Pack }>("move_pack", { id, minecraft, loader, progress: reporting(onStep) });
/** Makes a new pack in the way the last check found. */
export const moveCopy = (
  id: string,
  { minecraft, loader }: Target,
  name: string,
  worlds: boolean,
  onStep: (step: Step) => void,
) =>
  invoke<Pack>("move_copy", { id, minecraft, loader, name, worlds, progress: reporting(onStep) });
