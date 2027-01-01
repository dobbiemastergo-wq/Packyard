import { useEffect, useRef, useState } from "react";
import { Glyph } from "../icons";
import { Dialog } from "../ui";
import { type MapInfo, seedFind, seedInfo, type Want } from "./api";
import { biomeName, structureNames } from "./words";

const distances = [500, 1000, 2000];

/** Searches for a seed that has what is chosen near spawn. */
export function FindSeed(props: {
  minecraft: string;
  onFound: (seed: string) => void;
  onClose: () => void;
  onError: (error: unknown) => void;
}) {
  const [info, setInfo] = useState<MapInfo | null>();
  const [wants, setWants] = useState<{ name: string; want: Want }[]>([]);
  const [within, setWithin] = useState(distances[0]);
  /** How many seeds were looked at, while searching. */
  const [tried, setTried] = useState<number>();
  /** Which search is wanted; an older one stops. */
  const searching = useRef(0);

  useEffect(() => {
    seedInfo(props.minecraft).then(setInfo, props.onError);
  }, [props.minecraft]);
  // Closing stops the search.
  useEffect(
    () => () => {
      searching.current++;
    },
    [],
  );

  const choices: { name: string; want: Want }[] = [
    ...(info?.structures.filter((s) => s.dimension === "overworld") ?? []).map((s) => ({
      name: structureNames[s.kind],
      want: { structure: s.kind },
    })),
    ...(info?.biomes.filter((b) => b.dimension === "overworld") ?? [])
      .map((b) => ({ name: biomeName(b.key), want: { biome: b.id } }))
      .sort((a, b) => a.name.localeCompare(b.name)),
  ];

  async function search() {
    const mine = ++searching.current;
    let all = 0;
    setTried(0);
    try {
      while (mine === searching.current) {
        const found = await seedFind(
          props.minecraft,
          wants.map((w) => w.want),
          within,
        );
        if (mine !== searching.current) return;
        if (found.seed) return props.onFound(found.seed);
        all += found.tried;
        setTried(all);
      }
    } catch (error) {
      setTried(undefined);
      props.onError(error);
    }
  }
  const stop = () => {
    searching.current++;
    setTried(undefined);
  };
  const busy = tried !== undefined;

  return (
    <Dialog title="Find a seed" onClose={props.onClose}>
      {info === null ? (
        <p>Packyard can't work out Minecraft {props.minecraft} worlds yet.</p>
      ) : (
        <>
          <p>What has to be near spawn, in Minecraft {props.minecraft}?</p>
          <select
            aria-label="Add something"
            value=""
            disabled={busy}
            onChange={(e) => {
              const chosen = choices.find((c) => c.name === e.target.value);
              if (chosen && !wants.some((w) => w.name === chosen.name)) setWants([...wants, chosen]);
            }}
          >
            <option value="">Add a structure or biome…</option>
            {choices.map((c) => (
              <option key={c.name}>{c.name}</option>
            ))}
          </select>
          <div className="wants">
            {wants.map((w) => (
              <button key={w.name} disabled={busy} aria-label={`Remove ${w.name}`} onClick={() => setWants(wants.filter((o) => o !== w))}>
                {w.name}
                <Glyph name="cross" />
              </button>
            ))}
          </div>
          <label className="within">
            Within
            <select value={within} disabled={busy} onChange={(e) => setWithin(Number(e.target.value))}>
              {distances.map((d) => (
                <option key={d} value={d}>
                  {d} blocks
                </option>
              ))}
            </select>
          </label>
          {busy && <p role="status">Searching… {tried.toLocaleString("en")} seeds tried. Rare things can take long.</p>}
        </>
      )}
      <div className="buttons" data-keep={busy || wants.length > 0 || undefined}>
        <button onClick={busy ? stop : props.onClose}>{busy ? "Stop" : "Close"}</button>
        {info !== null && (
          <button className="primary" disabled={busy || !wants.length} onClick={() => void search()}>
            Search
          </button>
        )}
      </div>
    </Dialog>
  );
}
