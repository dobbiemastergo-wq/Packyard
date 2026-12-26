import { useCallback, useEffect, useState } from "react";
import * as api from "../api";

const KEY = "seen minecraft";

/** The packs on an older release. `versions` has the releases, newest first. */
export const behind = <P extends { minecraft: string }>(packs: P[], versions: string[]) =>
  packs.filter((pack) => versions.indexOf(pack.minecraft) > 0);

/** The releases, and whether one came out that the player hasn't heard of. */
export function useReleases() {
  const [versions, setVersions] = useState<string[]>([]);
  const [fresh, setFresh] = useState(false);

  useEffect(() => {
    api.minecraftVersions().then(
      (found) => {
        setVersions(found);
        const seen = localStorage.getItem(KEY);
        // The first time there is nothing to compare with.
        if (!seen && found[0]) localStorage.setItem(KEY, found[0]);
        setFresh(Boolean(seen) && seen !== found[0] && found.length > 0);
      },
      // Without internet there is no news either.
      () => {},
    );
  }, []);

  const seen = useCallback(() => {
    if (versions[0]) localStorage.setItem(KEY, versions[0]);
    setFresh(false);
  }, [versions]);

  return { versions, fresh, seen };
}
