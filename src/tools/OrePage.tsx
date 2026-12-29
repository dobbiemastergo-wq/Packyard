import { useEffect, useState } from "react";
import { oreData, oreVersions } from "./api";
import { bestHeight, offMix, ores, splitHeights, type Best, type Place } from "./ores";
import { ToolHead } from "./ToolHead";
import { useGlide } from "./useGlide";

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
                    aria-label={`How much ${name.toLowerCase()} you want`}
                    value={wanted[ore]}
                    onChange={(e) => setWanted({ ...wanted, [ore]: Number(e.target.value) })}
                  />
                  <b>{total ? Math.round((wanted[ore] / total) * 100) : 0}%</b>
                </label>
              ),
            )}
            {best && <Answer best={best} names={d.list} free={free} />}
          </section>
        );
      })}
      <p className="seed-hint">
        Y is where your feet are, as F3 shows it, in a two high tunnel. The sliders set the mix you want, and more than that of
        an ore is extra. The numbers are roughly how much ore 100 blocks of that tunnel dig through and pass.
      </p>
    </main>
  );
}

/** How finely the graph is drawn. */
const POINTS = 120;

/** The height to mine at, and why. All of it moves to what is picked next. */
function Answer({ best, names, free }: { best: Best; names: readonly (readonly [string, string])[]; free: Best | null }) {
  const [y] = useGlide([best.y], best.low + best.curve.length);
  // The bars compare the ores with each other.
  const most = Math.max(...best.parts.map((p) => p.amount)) || 1;
  const split = splitHeights(best);
  const off = split ? null : offMix(best);
  const called = (ore: string) => names.find(([key]) => key === ore)?.[1].toLowerCase() ?? ore;
  return (
    <>
      <p className="tool-answer">Mine at Y {Math.round(y)}</p>
      <Curve best={best} />
      <ul className="tool-checks ore-results">
        {best.parts.map((p) => (
          <Part key={p.ore} name={names.find(([ore]) => ore === p.ore)?.[1]} amount={p.amount} most={most} />
        ))}
      </ul>
      {split && (
        <p className="seed-hint">
          For more of this mix, split your tunnel: dig {percent(split.heights[0].time)}% at Y {split.heights[0].y} and{" "}
          {100 - percent(split.heights[0].time)}% at Y {split.heights[1].y}. That averages{" "}
          {best.parts.map((p, i) => `${shownAs(split.amounts[i])} ${called(p.ore)}`).join(" and ")} per 100 blocks.
        </p>
      )}
      {off && (
        <p className="seed-hint">
          No height worth mining gives this mix. This one gets you the most {called(off.least)}, so leave the extra{" "}
          {off.extra.map(called).join(" and ")} once you have enough.
        </p>
      )}
      {free && free.y < best.low && (
        <p className="seed-hint">Without the lava limit the best is Y {free.y}. Watch your step down there.</p>
      )}
    </>
  );
}

/** A part of the tunnel, in a hundred. */
const percent = (time: number) => Math.round(time * 100);

/** Ore per 100 blocks, with as many digits as say something. */
const shownAs = (amount: number) => amount.toFixed(amount < 1 ? 2 : amount < 10 ? 1 : 0);

function Part(props: { name?: string; amount: number; most: number }) {
  const [amount, part] = useGlide([props.amount, props.amount / props.most]);
  return (
    <li>
      <span>{props.name}</span>
      <i style={{ "--part": part } as React.CSSProperties} />
      <b>{shownAs(amount)}</b>
      <small>per 100 blocks</small>
    </li>
  );
}

/** How good each height is, lowest on the left. */
function Curve({ best }: { best: Best }) {
  const last = best.curve.length - 1;
  const top = Math.max(...best.curve) || 1;
  // As many points for every range of heights, so that one shape can turn into another.
  const points = Array.from({ length: POINTS + 1 }, (_, i) => best.curve[Math.round((i / POINTS) * last)] / top);
  const [at, ...shape] = useGlide([(best.y - best.low) / last, ...points]);
  const line = shape.map((v, i) => `${(i / POINTS) * 1000},${78 - v * 74}`).join(" ");
  return (
    <figure className="ore-curve">
      <svg viewBox="0 0 1000 80" preserveAspectRatio="none" role="img" aria-label={`Best at Y ${best.y}`}>
        <polygon points={`0,80 ${line} 1000,80`} />
        <polyline points={line} />
        <line x1={at * 1000} x2={at * 1000} y1={0} y2={80} />
      </svg>
      <figcaption>
        <span>Y {best.low}</span>
        <span>Y {best.low + last}</span>
      </figcaption>
    </figure>
  );
}
