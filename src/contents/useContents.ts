import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Pack } from "../api";
import * as api from "./api";
import { fitTo } from "./arrange";

/** What was found last, by pack, so that a list that opens again doesn't change right after. */
const known = new Map<string, api.Contents>();

/** Read again when the pack changes and when the player comes back, maybe from the game. */
export function useContents(pack: Pack, onError: (error: unknown) => void) {
  const { id } = pack;
  const [found, setFound] = useState(() => known.get(id) ?? null);
  const [failed, setFailed] = useState(false);
  const newest = useRef<Promise<void>>(undefined);
  const refresh = useCallback(() => {
    async function read(): Promise<void> {
      try {
        const contents = await api.contents(id);
        // An older answer can come later than a newer one.
        if (newest.current !== mine) return newest.current;
        known.set(id, contents);
        setFound(contents);
      } catch (error) {
        setFailed(true);
        onError(error);
      }
    }
    const mine = read();
    newest.current = mine;
    return mine;
  }, [id, onError]);
  useEffect(() => {
    void refresh();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [pack, refresh]);
  // Asked apart, because it can take Modrinth, and the list doesn't wait for it.
  const [yours, setYours] = useState<string[] | null>(null);
  useEffect(() => {
    let current = true;
    api.addedByYou(id).then(
      (paths) => current && setYours(paths),
      // Offline, it just isn't shown.
      () => {},
    );
    return () => void (current = false);
  }, [pack, id]);
  const contents = useMemo(
    () => found && fitTo({ ...found, yours }, pack),
    [found, yours, pack],
  );
  return { contents, ready: found !== null || failed, refresh };
}
