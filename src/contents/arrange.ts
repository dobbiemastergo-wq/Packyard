import { loaderNames, type Pack, type PackFile } from "../api";
import { allKinds, isOn, keyOf, kindOf, kinds, matches } from "../contentApi";
import type { Contents } from "./api";

export const sorts = { name: "Name", added: "Newest added", size: "Largest" };
export type Sort = keyof typeof sorts;

export const filters = {
  all: "Everything",
  off: "Switched off",
  needed: "Needed by others",
  own: "Not from Modrinth",
  yours: "Added by you",
};
export type Filter = keyof typeof filters;

/** The same contents with the paths that the files have now, as those change with a switch. */
export function fitTo(contents: Contents, pack: Pack): Contents {
  const now = new Map(pack.files.map((f) => [keyOf(f.path), f.path]));
  const path = (old: string) => now.get(keyOf(old)) ?? old;
  return {
    ...contents,
    in_use: contents.in_use.map(path),
    groups: contents.groups.map((group) => ({ ...group, paths: group.paths.map(path) })),
    added: Object.fromEntries(Object.entries(contents.added).map(([old, at]) => [path(old), at])),
    yours: contents.yours?.map(path),
  };
}

/** Whether the game uses a file. For resource packs, its own settings say that. */
export const isUsed = (file: PackFile, contents: Contents | null) =>
  isOn(file) &&
  (contents === null || kindOf(file) !== "resourcepack" || contents.in_use.includes(file.path));

const byName = (a: PackFile, b: PackFile) =>
  a.title.localeCompare(b.title, undefined, { numeric: true });

function compare(sort: Sort, contents: Contents | null) {
  const added = (file: PackFile) => contents?.added[file.path] ?? 0;
  return (a: PackFile, b: PackFile) => {
    if (sort === "added") return added(b) - added(a) || byName(a, b);
    if (sort === "size") return b.size - a.size || byName(a, b);
    return byName(a, b);
  };
}

/** The files to show, in order. */
export function arrange(
  files: PackFile[],
  contents: Contents | null,
  { text, filter, sort }: { text: string; filter: Filter; sort: Sort },
) {
  const passes = {
    all: () => true,
    off: (file: PackFile) => !isUsed(file, contents),
    needed: (file: PackFile) => file.automatic,
    own: (file: PackFile) => !file.project_id,
    yours: (file: PackFile) => contents?.yours?.includes(file.path) ?? false,
  }[filter];
  return files.filter((f) => matches(f, text) && passes(f)).sort(compare(sort, contents));
}

/** Resource packs that are used come first, in the order in which the game uses them. */
export function byUse(files: PackFile[], contents: Contents | null) {
  const place = (file: PackFile) => {
    const at = contents?.in_use.indexOf(file.path) ?? -1;
    return at < 0 ? Number.MAX_SAFE_INTEGER : at;
  };
  return [...files].sort((a, b) => place(a) - place(b));
}

/** The paths with one of them moved up or down. */
export function moved(paths: string[], path: string, by: -1 | 1) {
  const from = paths.indexOf(path);
  const to = from + by;
  if (from < 0 || to < 0 || to >= paths.length) return paths;
  const next = [...paths];
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}

/** Everything in a pack as text, to send to someone. */
export function asText(pack: Pack, contents: Contents | null) {
  const loader = [loaderNames[pack.loader], pack.loader_version].filter(Boolean).join(" ");
  const parts = [`${pack.name}\nMinecraft ${pack.minecraft}, ${loader}`];
  const all = arrange(pack.files, contents, { text: "", filter: "all", sort: "name" });
  for (const kind of [...allKinds, null]) {
    const files = all.filter((f) => kindOf(f) === kind);
    if (!files.length) continue;
    const lines = files.map((f) => {
      const version = f.version_number ? ` ${f.version_number}` : "";
      return `- ${f.title}${version}${isUsed(f, contents) ? "" : " (switched off)"}`;
    });
    const title = kind ? kinds[kind].title : "Other files";
    parts.push([`${title} (${files.length})`, ...lines].join("\n"));
  }
  return `${parts.join("\n\n")}\n`;
}
