import { useEffect, useState } from "react";
import type { ExpectPack } from "../App";
import type { Loader } from "../api";
import { downloads } from "../downloads/downloads";
import { createPackWith, type Following, type Item, whichFit } from "./api";
import { startedNotice } from "./words";

/** Makes a new pack with these in it. It goes on whatever page is open. */
export function startPack(
  expectPack: ExpectPack,
  name: string,
  minecraft: string,
  loader: Loader,
  items: readonly Item[],
  loaderVersion?: string,
  following?: Following,
) {
  const arrived = expectPack();
  downloads.run({
    label: `Making ${name.trim()}`,
    work: (onStep) => createPackWith(name, minecraft, loader, items, onStep, loaderVersion, following),
    done: (made) => arrived(made.pack, startedNotice(made)),
  });
}

/** Which of these work with a Minecraft version and mod loader. Null while that isn't known. */
export function useFit(items: readonly Item[], minecraft: string, loader: Loader) {
  const [found, setFound] = useState<{ key: string; fit: ReadonlySet<string> } | null>(null);
  const [error, setError] = useState<{ key: string; text: string } | null>(null);
  const key = [minecraft, loader, ...items.map((i) => i.project_id)].join(" ");
  useEffect(() => {
    if (!minecraft || !items.length) return;
    let current = true;
    whichFit(items, minecraft, loader).then(
      (ids) => current && setFound({ key, fit: new Set(ids) }),
      (e) => current && setError({ key, text: String(e) }),
    );
    return () => {
      current = false;
    };
  }, [key]);
  return {
    fit: found?.key === key ? found.fit : null,
    error: error?.key === key ? error.text : null,
  };
}
