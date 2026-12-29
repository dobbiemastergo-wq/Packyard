import { useCallback, useEffect, useState } from "react";
import type { Pack } from "../api";
import { size } from "../history/words";
import * as api from "./api";
import "./storage.css";

function partsOf(pack: api.StoredPack) {
  const rest = pack.size - pack.mods - pack.worlds - pack.backups_size;
  return [
    { name: "Mods", size: pack.mods, kind: "mods" },
    { name: "Worlds", size: pack.worlds, kind: "worlds" },
    { name: "Backups", size: pack.backups_size, kind: "backups" },
    { name: "Other", size: Math.max(0, rest), kind: "other" },
  ].filter((part) => part.size > 0);
}

function Bar({ pack }: { pack: api.StoredPack }) {
  return (
    <div className="stored-bar" aria-hidden>
      {partsOf(pack).map((part) => (
        <span key={part.kind} className={`part-${part.kind}`} style={{ flexGrow: part.size }} />
      ))}
    </div>
  );
}

/** What the colours of the bar mean. */
export function Legend({ pack }: { pack: api.StoredPack }) {
  return (
    <ul className="stored-parts">
      {partsOf(pack).map((part) => (
        <li key={part.kind} className={`part-${part.kind}`}>
          {part.name} {size(part.size)}
        </li>
      ))}
    </ul>
  );
}

/** What the space of a pack goes to: a bar, and what its colours mean. */
export function Parts({ pack }: { pack: api.StoredPack }) {
  return (
    <>
      <Bar pack={pack} />
      <Legend pack={pack} />
    </>
  );
}

/** How much space a pack takes, for its own page. */
export function useStoredPack(pack: Pack, tab: string) {
  const [stored, setStored] = useState<api.StoredPack | null>(null);
  const measure = useCallback(() => {
    let old = false;
    // Without a size the page works just as well, so a problem is not worth a message.
    api.packStorage(pack.id).then((now) => old || setStored(now), () => {});
    return () => {
      old = true;
    };
  }, [pack.id]);
  // Worlds and backups come and go on the tabs, and while the game runs.
  useEffect(measure, [measure, pack, tab]);
  useEffect(() => {
    window.addEventListener("focus", measure);
    return () => window.removeEventListener("focus", measure);
  }, [measure]);

  return stored;
}

/** The size, its bar and what the colours mean. */
export function PackSize({ stored }: { stored: api.StoredPack | null }) {
  return (
    <div className="pack-size">
      {/* A pack with nothing in it yet has nothing worth showing. */}
      {stored && (stored.size >= 1024 * 1024 || partsOf(stored).some((part) => part.kind !== "other")) && (
        <>
          <strong>{size(stored.size)}</strong>
          <Parts pack={stored} />
        </>
      )}
    </div>
  );
}
