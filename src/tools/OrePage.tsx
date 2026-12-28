import { useEffect, useState } from "react";
import { oreData, oreVersions } from "./api";
import { bestHeight, ores, type Best, type Place } from "./ores";
import { ToolHead } from "./ToolHead";

const overworld = [
  ["normal", "Most places"],
  ["mountains", "Mountains"],
  ["badlands", "Badlands"],
  ["dripstone", "Dripstone caves"],
];
const nether = [
  ["nether", "Most places"],
  ["deltas", "Basalt deltas"],
];
/** Where to look for an ore that isn't everywhere. */
const only: Record<string, string> = { emerald: "Mountains only" };

export function OrePage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [versions, setVersions] = useState<string[]>([]);
  const [version, setVersion] = useState("");
  const [places, setPlaces] = useState<Place[]>([]);
  const [above, setAbove] = useState("normal");
  const [below, setBelow] = useState("nether");
  const [lava, setLava] = useState(true);
  const [wanted, setWanted] = useState<Record<string, number>>({ diamond: 100 });
  const { onError } = props;

  useEffect(() => {
    oreVersions().then((all) => {
      setVersions(all);
      setVersion(all[0] ?? "");
    }, onError);
  }, []);
  useEffect(() => {
    if (!version) return;
    let current = true;
    setPlaces([]);
    oreData(version).then(
      (found) => current && setPlaces(found),
      (error) => current && onError(error),
    );
    return () => {
      current = false;
    };
  }, [version]);

  const tick = (ore: string) =>
    setWanted((all) => {
      const next = { ...all };
      if (next[ore] === undefined) next[ore] = 100;
      else delete next[ore];
      return next;
    });

  const dimensions = [
    { title: "Overworld", list: ores.overworld, spots: overworld, spot: above, onSpot: setAbove },
    { title: "Nether", list: ores.nether, spots: nether, spot: below, onSpot: setBelow },
  ];

  return (
    <main>
      <ToolHead title="Mining heights" onBack={props.onBack} />
      <div className="tool-options">
        <label>
          Minecraft version
          <select value={version} onChange={(e) => setVersion(e.target.value)}>
            {versions.map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
        <label className="check">
          <input type="checkbox" checked={lava} onChange={(e) => setLava(e.target.checked)} />
          Stay above lava
        </label>
      </div>
      {dimensions.map((d) => {
        const place = places.find((p) => p.key === d.spot);
        const picked = d.list.filter(([ore]) => wanted[ore] !== undefined);
        const here = picked.filter(([ore]) => place?.ores[ore]);
        const total = here.reduce((sum, [ore]) => sum + wanted[ore], 0);
        const asked = here.map(([ore]): [string, number] => [ore, wanted[ore]]);
        const best = place ? bestHeight(place, asked, lava) : null;
        const free = place && lava ? bestHeight(place, asked, false) : null;
        return (
          <section key={d.title} className="tool-panel" aria-label={d.title}>
            <div className="ore-head">
              <h2>{d.title}</h2>
              <div className="seed-box">
                {d.spots.map(([key, name]) => (
                  <button key={key} aria-pressed={d.spot === key} onClick={() => d.onSpot(key)}>
                    {name}
                  </button>
                ))}
              </div>
            </div>
            <div className="wants">
              {d.list.map(([ore, name]) => (
                <button key={ore} className="ore-chip" aria-pressed={wanted[ore] !== undefined} onClick={() => tick(ore)}>
                  {name}
                </button>
              ))}
            </div>
            {picked.map(([ore, name]) =>
              place && !place.ores[ore] ? (
                <p key={ore} className="seed-hint">
                  No {name.toLowerCase()} here. {only[ore]}.
                </p>
              ) : (
                <label key={ore} className="ore-weight">
                  <span>{name}</span>
                  <input
                    type="range"
                    min={5}
                    max={100}
                    step={5}
                    aria-label={`How much ${name.toLowerCase()} matters`}
                    value={wanted[ore]}
                    onChange={(e) => setWanted({ ...wanted, [ore]: Number(e.target.value) })}
                  />
                  <b>{total ? Math.round((wanted[ore] / total) * 100) : 0}%</b>
                </label>
              ),
            )}
            {best && (
              <>
                <p className="tool-answer">Mine at Y {best.y}</p>
                <Curve best={best} />
                <ul className="tool-checks ore-results">
                  {best.parts.map((p) => (
                    <li key={p.ore}>
                      <span>{d.list.find(([ore]) => ore === p.ore)?.[1]}</span>
                      <b>{Math.round(p.part * 100)}%</b>
                      <small>{p.own === best.y ? "its best height" : `of its best, at Y ${p.own}`}</small>
                    </li>
                  ))}
                </ul>
                {free && free.y < best.low && (
                  <p className="seed-hint">
                    Without the lava limit the best is Y {free.y}. Watch your step down there.
                  </p>
                )}
              </>
            )}
          </section>
        );
      })}
      <p className="seed-hint">
        Y is where your feet are, as F3 shows it, in a two high tunnel. The percentages compare each ore with its own best
        height.
      </p>
    </main>
  );
}

/** How good each height is, lowest on the left. */
function Curve({ best }: { best: Best }) {
  const last = best.curve.length - 1;
  const top = Math.max(...best.curve) || 1;
  const at = (i: number) => (i / last) * 1000;
  const line = best.curve.map((v, i) => `${at(i)},${78 - (v / top) * 74}`).join(" ");
  return (
    <figure className="ore-curve">
      <svg viewBox="0 0 1000 80" preserveAspectRatio="none" role="img" aria-label={`Best at Y ${best.y}`}>
        <polygon points={`0,80 ${line} 1000,80`} />
        <polyline points={line} />
        <line x1={at(best.y - best.low)} x2={at(best.y - best.low)} y1={0} y2={80} />
      </svg>
      <figcaption>
        <span>Y {best.low}</span>
        <span>Y {best.low + last}</span>
      </figcaption>
    </figure>
  );
}
