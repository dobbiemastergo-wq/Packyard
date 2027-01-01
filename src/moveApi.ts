import { Channel, invoke } from "@tauri-apps/api/core";
import { type Loader, type Pack, reporting, type Step } from "./api";
import type { StandIns } from "./contentApi";

export type Port = StandIns["ports"][number];

export interface MovedMod {
  title: string;
  icon_url: string | null;
  from: string | null;
  /** Null if it doesn't come along. */
  to: string | null;
  fate: "works" | "needs_a_look" | "left_out" | "not_needed";
  reasons: string[];
  /** The project that has no version, which others may have made one of. */
  missing: string | null;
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
  /** Resource packs and shaders, which all come along. */
  packs: MovedMod[];
  /** The pack's own Java, if the move stops using it. */
  old_java: number | null;
}

export interface TestReport {
  outcome: "starts" | "starts_with_changes" | "crashes" | "unclear";
  /** Mods that have to be switched off. */
  off: string[];
  /** Settings files that have to start over. */
  settings: string[];
  /** What the crash said. */
  details: string;
  /** If nothing helped: the mods that the crashes named. */
  broke: { title: string; reason: string }[];
  /** How many times the game was started. */
  tried: number;
}

export interface Target {
  minecraft: string;
  loader: Loader;
}

/** With no `loaderVersion`, it checks the recommended one. */
export const checkMove = (
  id: string,
  { minecraft, loader, loaderVersion }: Target & { loaderVersion?: string },
  standIns: Record<string, string>,
  onStep: (step: Step) => void,
) =>
  invoke<MoveReport>("check_move", {
    id,
    minecraft,
    loader,
    loaderVersion,
    standIns,
    progress: reporting(onStep),
  });
export const findPorts = (
  id: string,
  { minecraft, loader }: Target,
  missing: string,
) => invoke<Port[]>("find_move_ports", { id, minecraft, loader, missing });
/** Whether the game can be started to try the change. */
export const canTestStart = () => invoke<boolean>("can_test_start");
/** Starts the game on a copy, in the way the last check found. It can't be seen. */
export function testMove(
  id: string,
  { minecraft, loader }: Target,
  onSay: (text: string) => void,
  onStep: (step: Step) => void,
) {
  const say = new Channel<string>();
  say.onmessage = onSay;
  const progress = reporting(onStep);
  return invoke<TestReport>("test_move", {
    id,
    minecraft,
    loader,
    say,
    progress,
  });
}
/** Changes the pack itself, in the way the last check found. With `fixes`, also
    in the way the test start found. */
export const movePack = (
  id: string,
  { minecraft, loader }: Target,
  fixes: boolean,
  onStep: (step: Step) => void,
) =>
  invoke<{ pack: Pack }>("move_pack", {
    id,
    minecraft,
    loader,
    fixes,
    progress: reporting(onStep),
  });
/** Makes a new pack in the way the last check found. */
export const moveCopy = (
  id: string,
  { minecraft, loader }: Target,
  name: string,
  worlds: boolean,
  fixes: boolean,
  onStep: (step: Step) => void,
) =>
  invoke<Pack>("move_copy", {
    id,
    minecraft,
    loader,
    name,
    worlds,
    fixes,
    progress: reporting(onStep),
  });
