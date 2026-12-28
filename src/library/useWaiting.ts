import { useEffect, useState } from "react";
import type { Pack } from "../api";
import { type Waiting, waitingUpdates } from "./api";

const FRESH = 30 * 60 * 1000;

/** What was found, and when. Kept while other pages are open. */
const known = new Map<string, { waiting: Waiting; at: number }>();

/** Packs that are being looked at, because that can take a while. */
const busy = new Map<string, Promise<Waiting>>();

function look(pack: Pack, key: string) {
  const answer = busy.get(key) ?? waitingUpdates(pack.id).finally(() => busy.delete(key));
  busy.set(key, answer);
  return answer;
}

/** Changes when something in the pack does, so an old answer isn't used then. */
const keyOf = (pack: Pack) =>
  [
    pack.id,
    pack.version,
    pack.minecraft,
    pack.loader,
    ...pack.files.map((f) => `${f.path} ${f.version_id} ${f.pinned ?? false}`),
  ].join("\n");

/** What the library found for this pack, if it looked. */
export const knownWaiting = (pack: Pack) => known.get(keyOf(pack))?.waiting ?? null;

/** Looks which packs have updates, one after the other. By the id of each pack. */
export function useWaiting(packs: Pack[]) {
  const [, setFound] = useState(0);
  useEffect(() => {
    let current = true;
    void (async () => {
      for (const pack of packs) {
        const key = keyOf(pack);
        if (Date.now() - (known.get(key)?.at ?? 0) < FRESH) continue;
        try {
          known.set(key, { waiting: await look(pack, key), at: Date.now() });
        } catch {
          // Nothing is better than a wrong number, and other packs may still work.
        }
        if (!current) return;
        setFound((n) => n + 1);
      }
    })();
    return () => {
      current = false;
    };
  }, [packs]);
  return knownWaiting;
}
