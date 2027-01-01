import { Channel, invoke } from "@tauri-apps/api/core";

export type Loader = "fabric" | "neoforge" | "forge" | "quilt" | "vanilla";

export const loaderNames: Record<Loader, string> = {
  fabric: "Fabric",
  neoforge: "NeoForge",
  forge: "Forge",
  quilt: "Quilt",
  vanilla: "Vanilla",
};

export interface Dependency {
  project_id: string | null;
  version_id: string | null;
  dependency_type: string;
}

export interface PackFile {
  path: string;
  title: string;
  version_number: string | null;
  project_id: string | null;
  version_id: string | null;
  icon_url: string | null;
  /** In bytes. */
  size: number;
  automatic: boolean;
  /** The player doesn't want it to be updated. */
  pinned?: boolean;
  dependencies: Dependency[];
}

export interface Pack {
  id: string;
  name: string;
  version: string;
  minecraft: string;
  loader: Loader;
  loader_version: string;
  files: PackFile[];
  /** Community versions that the player chose: the project used, by the one it replaces. */
  stand_ins?: Record<string, string>;
}

/** The file of a project in a pack, or of the one that stands in for it. */
export function fileOf(pack: Pack, project: string) {
  const find = (id?: string) => (id ? pack.files.find((f) => f.project_id === id) : undefined);
  return find(project) ?? find(pack.stand_ins?.[project]);
}

/** Keeps what is the same in both, so that only what changed is drawn again. */
export function keepFiles(old: Pack | undefined, pack: Pack): Pack {
  const before = new Map(old?.files.map((f) => [f.path, f]));
  const files = pack.files.map((file) => {
    const same = before.get(file.path);
    return same && JSON.stringify(same) === JSON.stringify(file) ? same : file;
  });
  return { ...pack, files };
}

export interface SearchHit {
  project_id: string;
  title: string;
  description: string;
  author: string;
  author_id: string | null;
  /** The group that it belongs to. */
  organization: string | null;
  organization_id: string | null;
  downloads: number;
  icon_url: string | null;
}

export interface SearchPage {
  hits: SearchHit[];
  offset: number;
  total_hits: number;
}

export interface Step {
  done: number;
  total: number;
}

/** The channels of work that is going on, by the function that hears about its steps. */
const channels = new WeakMap<(step: Step) => void, Channel<Step>>();

export function reporting(onStep: (step: Step) => void) {
  const channel = new Channel<Step>();
  channel.onmessage = onStep;
  channels.set(onStep, channel);
  return channel;
}

/** Stops the work that reports to this function. It then fails, and undoes itself. */
export async function stopReporting(onStep: (step: Step) => void) {
  const channel = channels.get(onStep);
  if (channel) await invoke<void>("stop_download", { channel: channel.id });
}

export const listPacks = () => invoke<{ packs: Pack[]; unreadable: string[] }>("list_packs");
/** Newest first. */
export const minecraftVersions = (snapshots = false) =>
  invoke<string[]>("minecraft_versions", { snapshots });
export const aprilFoolsVersions = () => invoke<string[]>("april_fools_versions");
/** Every version of a mod loader for a Minecraft version, newest first. */
export const loaderVersions = (minecraft: string, loader: Loader) =>
  invoke<string[]>("loader_versions", { minecraft, loader });
/** The mod loaders that exist for a Minecraft version. */
export const availableLoaders = (minecraft: string) =>
  invoke<Loader[]>("available_loaders", { minecraft });
/** With no `loaderVersion`, the pack gets the recommended one. */
export const createPack = (name: string, minecraft: string, loader: Loader, loaderVersion?: string) =>
  invoke<Pack>("create_pack", { name, minecraft, loader, loaderVersion });
export const deletePack = (id: string) => invoke<void>("delete_pack", { id });
/** Who started the game: Packyard, or the official launcher when nobody signed in here. */
export type Played = "started" | "started_offline" | "launcher" | "launcher_was_open";
export const play = (id: string, onStep: (step: Step) => void) =>
  invoke<Played>("play", { id, progress: reporting(onStep) });
/** Whether the official launcher is in the way of playing, and may be closed. With a pack's id: only when it has to close for this pack to be played. */
export const canCloseLauncher = (id: string | null) =>
  invoke<boolean>("can_close_launcher", { id });
export const closeLauncher = () => invoke<void>("close_launcher");
/** Ids of the packs whose game is running. */
export const playing = () => invoke<string[]>("playing");
/** Says whether the game closed. */
export const stop = (id: string) => invoke<boolean>("stop", { id });
/** Ends a game that doesn't close, without saving. */
export const forceStop = (id: string) => invoke<void>("force_stop", { id });
/** A newer Packyard that is ready to install. */
export interface NewVersion {
  version: string;
  notes: string | null;
}
/** Looks for a newer Packyard and downloads it. */
export const findAppUpdate = () => invoke<NewVersion | null>("find_app_update");
/** Closes Packyard and opens the new version. Only returns if that failed. */
export const installAppUpdate = () => invoke<void>("install_app_update");
