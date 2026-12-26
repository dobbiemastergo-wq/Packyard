import { useEffect, useState } from "react";
import { type Loader, loaderNames, loaderVersions } from "./api";

/**
 * The exact loader version that was picked. "" is the recommended one. A pick only
 * counts for the Minecraft version and loader that it was made for.
 */
export function useLoaderVersion(minecraft: string, loader: Loader, fallback = "") {
  const [picked, setPicked] = useState({ key: "", version: "" });
  const key = `${minecraft} ${loader}`;
  const version = picked.key === key ? picked.version : fallback;
  return [version, (version: string) => setPicked({ key, version })] as const;
}

/** Chooses which version of the mod loader a pack gets. */
export function LoaderVersion(props: {
  minecraft: string;
  loader: Loader;
  value: string;
  /** What the pack has now, which is always in the list. */
  current?: string;
  onChange: (version: string) => void;
}) {
  const { minecraft, loader, current } = props;
  const key = `${minecraft} ${loader}`;
  const [found, setFound] = useState<{ key: string; versions: string[] } | null>(null);

  useEffect(() => {
    if (!minecraft || loader === "vanilla") return;
    let wanted = true;
    // Without the list, the recommended one still works.
    loaderVersions(minecraft, loader).then(
      (versions) => wanted && setFound({ key, versions }),
      () => {},
    );
    return () => {
      wanted = false;
    };
  }, [key]);

  if (!minecraft || loader === "vanilla") return null;
  const all = found?.key === key ? found.versions : [];
  const listed = current && !all.includes(current) ? [current, ...all] : all;

  return (
    <label className="loader-version">
      {loaderNames[loader]} version
      <select value={props.value} onChange={(e) => props.onChange(e.target.value)}>
        <option value="">Recommended</option>
        {listed.map((v) => (
          <option key={v} value={v}>
            {v === current ? `${v} (now)` : v}
          </option>
        ))}
      </select>
    </label>
  );
}
