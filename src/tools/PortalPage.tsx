import { useState } from "react";
import { across, finds, other, reach, type Dimension, type Spot } from "./portals";
import { ToolHead } from "./ToolHead";

const names: Record<Dimension, string> = { overworld: "Overworld", nether: "Nether" };
type Typed = { x: string; y: string; z: string };
const empty: Typed = { x: "", y: "", z: "" };

function read(typed: Typed): Spot | null {
  if (typed.x.trim() === "" || typed.z.trim() === "") return null;
  const spot = { x: Number(typed.x), y: typed.y.trim() === "" ? 64 : Number(typed.y), z: Number(typed.z) };
  return Object.values(spot).every(Number.isFinite) ? spot : null;
}

function Fields(props: { of: string; value: Typed; onChange: (value: Typed) => void }) {
  return (
    <div className="tool-options">
      {(["x", "y", "z"] as const).map((key) => (
        <label key={key}>
          {key.toUpperCase()}
          <input
            type="number"
            aria-label={`${key.toUpperCase()} of ${props.of}`}
            value={props.value[key]}
            onChange={(e) => props.onChange({ ...props.value, [key]: e.target.value })}
          />
        </label>
      ))}
    </div>
  );
}

export function Portals(props: { onBack: () => void }) {
  const [from, setFrom] = useState<Dimension>("overworld");
  const [first, setFirst] = useState(empty);
  const [second, setSecond] = useState(empty);
  const to = other(from);
  const one = read(first);
  const two = read(second);
  const aim = one && across(from, one);

  return (
    <main>
      <ToolHead title="Nether portals" onBack={props.onBack} />
      <section className="tool-panel">
        <h2>Your portal</h2>
        <div className="tool-options">
          <div className="seed-box">
            {(["overworld", "nether"] as const).map((d) => (
              <button key={d} aria-pressed={from === d} onClick={() => (setFrom(d), setFirst(empty), setSecond(empty))}>
                {names[d]}
              </button>
            ))}
          </div>
        </div>
        <Fields of="your portal" value={first} onChange={setFirst} />
        <p className="seed-hint">In the game, F3 shows where you are.</p>
      </section>
      {one && aim && (
        <>
          <section className="tool-panel">
            <h2>Build the other one in the {names[to]}</h2>
            <p className="tool-answer">
              X {aim.x}, Y {aim.y}, Z {aim.z}
            </p>
            <p className="seed-hint">
              Up to {reach(to)} blocks to the side still works, if no other portal is nearer.
            </p>
          </section>
          <section className="tool-panel">
            <h2>Already have one in the {names[to]}?</h2>
            <Fields of="the other portal" value={second} onChange={setSecond} />
            {two && (
              <ul className="tool-checks">
                <Check name={`${names[from]} to ${names[to]}`} works={finds(from, one, two)} />
                <Check name={`${names[to]} to ${names[from]}`} works={finds(to, two, one)} />
              </ul>
            )}
          </section>
        </>
      )}
    </main>
  );
}

function Check(props: { name: string; works: boolean }) {
  return (
    <li>
      <b>{props.name}:</b> {props.works ? "leads there" : "too far away, so it won't lead there"}
    </li>
  );
}
