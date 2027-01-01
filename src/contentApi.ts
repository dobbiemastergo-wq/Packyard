import { invoke } from "@tauri-apps/api/core";
import { type Pack, type PackFile, reporting, type SearchPage, type Step } from "./api";
import type { Filter } from "./search/filters";

export type Kind = "mod" | "resourcepack" | "shader";

export const kinds: Record<Kind, { folder: string; title: string; many: string }> = {
  mod: { folder: "mods", title: "Mods", many: "mods" },
  resourcepack: { folder: "resourcepacks", title: "Resource packs", many: "resource packs" },
  shader: { folder: "shaderpacks", title: "Shaders", many: "shaders" },
};

export const allKinds = Object.keys(kinds) as Kind[];

/** Nothing for other files, such as data packs. */
export const kindOf = (file: PackFile) =>
  allKinds.find((kind) => file.path.startsWith(`${kinds[kind].folder}/`)) ?? null;

const OFF = ".disabled";

export const isOn = (file: PackFile) => !file.path.endsWith(OFF);

/** Stays the same when a file is switched on or off, which its path doesn't. */
export const keyOf = (path: string) => (path.endsWith(OFF) ? path.slice(0, -OFF.length) : path);

/** Whether every word is somewhere in its title or file name. */
export function matches(file: PackFile, text: string) {
  const all = `${file.title} ${file.path}`.toLowerCase();
  return text.toLowerCase().split(/\s+/).every((word) => all.includes(word));
}

/** Iris and Oculus, the mods that make shaders work. */
const shaderMods = ["YL57xq9U", "GchcoXML"];

/** Other files that are on and stop working without these, also through each other. */
export function neededBy(pack: Pack, files: PackFile[], on = isOn) {
  const found = new Set(files);
  // Files that are added to a set while it is walked through get their turn too.
  for (const gone of found) {
    for (const other of pack.files) {
      const needs = other.dependencies.some(
        (d) =>
          d.dependency_type === "required" &&
          ((d.project_id !== null && d.project_id === gone.project_id) ||
            (d.version_id !== null && d.version_id === gone.version_id)),
      );
      const isItsShader =
        kindOf(other) === "shader" && gone.project_id !== null && shaderMods.includes(gone.project_id);
      if (on(other) && (needs || isItsShader)) found.add(other);
    }
  }
  return [...found].filter((other) => !files.includes(other));
}

export type ShaderMod =
  | { state: "ready" | "unavailable" }
  | { state: "off"; title: string; path: string }
  | { state: "missing"; title: string; project: string };

export const searchContent = (
  kind: Kind,
  text: string,
  { minecraft, loader }: Pick<Pack, "minecraft" | "loader">,
  filter: Filter,
  offset: number,
) => invoke<SearchPage>("search_content", { kind, text, minecraft, loader, filter, offset });
export const addContent = (
  id: string,
  kind: Kind,
  project: string,
  /** Null for the best one. */
  version: string | null,
  withShaderMod: boolean,
  onStep: (step: Step) => void,
) =>
  invoke<{ pack: Pack; also_added: string[]; notes: string[] }>("add_content", {
    id,
    kind,
    project,
    version,
    withShaderMod,
    progress: reporting(onStep),
  });
export interface StandIns {
  missing: { id: string; title: string };
  ports: {
    id: string;
    title: string;
    author: string;
    description: string;
    downloads: number;
    icon_url: string | null;
  }[];
}

/** Community versions of the mod that kept something from being added, if any. */
export const findStandIns = (id: string, kind: Kind, project: string, error: string) =>
  invoke<StandIns | null>("find_stand_ins", { id, kind, project, error });
export const useStandIn = (id: string, missing: string, port: string) =>
  invoke<void>("use_stand_in", { id, missing, port });
export const shaderMod = (id: string) => invoke<ShaderMod>("shader_mod", { id });
export const switchFiles = (id: string, paths: string[], on: boolean) =>
  invoke<{ pack: Pack; also: string[] }>("switch_files", { id, paths, on });
