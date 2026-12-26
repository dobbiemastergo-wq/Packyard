import { useMemo, useState } from "react";
import { biggest, blocksIn, layers, stacks, type Fill, type Shape } from "./shapes";
import { ToolHead } from "./ToolHead";

const shapes: [Shape, string][] = [
  ["circle", "Circle"],
  ["dome", "Dome"],
  ["sphere", "Sphere"],
];

const size = (text: string) => Math.min(biggest, Math.max(1, Math.floor(Number(text)) || 1));

export function Circles(props: { onBack: () => void }) {
  const [shape, setShape] = useState<Shape>("circle");
  const [fill, setFill] = useState<Fill>("outline");
  const [width, setWidth] = useState("21");
  const [depth, setDepth] = useState("");
  const [at, setAt] = useState(0);

  const wide = size(width);
  const deep = depth === "" ? wide : size(depth);
  const all = useMemo(() => layers(shape, wide, deep, fill), [shape, wide, deep, fill]);
  const layer = Math.min(at, all.length - 1);
  const rows = all[layer];
  const long = rows.length;
  const total = useMemo(() => all.reduce((sum, l) => sum + blocksIn(l), 0), [all]);

  return (
    <main>
      <ToolHead title="Circles and domes" onBack={props.onBack} />
      <div className="tool-options">
        <div className="seed-box">
          {shapes.map(([key, name]) => (
            <button key={key} aria-pressed={shape === key} onClick={() => (setShape(key), setAt(0))}>
              {name}
            </button>
          ))}
        </div>
        <label>
          Width
          <input type="number" min={1} max={biggest} value={width} onChange={(e) => setWidth(e.target.value)} />
        </label>
        {shape === "circle" && (
          <label>
            Length
            <input type="number" min={1} max={biggest} placeholder={String(wide)} value={depth} onChange={(e) => setDepth(e.target.value)} />
          </label>
        )}
        <div className="seed-box">
          <button aria-pressed={fill === "outline"} onClick={() => setFill("outline")}>
            Outline
          </button>
          <button aria-pressed={fill === "filled"} onClick={() => setFill("filled")}>
            Filled
          </button>
        </div>
      </div>
      {all.length > 1 && (
        <div className="tool-options">
          <button disabled={layer === 0} onClick={() => setAt(layer - 1)}>
            Lower
          </button>
          <input type="range" aria-label="Layer" min={1} max={all.length} value={layer + 1} onChange={(e) => setAt(Number(e.target.value) - 1)} />
          <button disabled={layer === all.length - 1} onClick={() => setAt(layer + 1)}>
            Higher
          </button>
          <span>
            Layer {layer + 1} of {all.length}
          </span>
        </div>
      )}
      <p>
        {all.length > 1 ? `${stacks(blocksIn(rows))} on this layer, ${stacks(total)} in all` : stacks(total)}
      </p>
      <svg className="shape" viewBox={`0 0 ${wide} ${long}`} role="img" aria-label={`Layer ${layer + 1}, seen from above`}>
        {rows.flatMap((row, z) =>
          row.map((block, x) => (block ? <rect key={`${x},${z}`} className="on" x={x + 0.05} y={z + 0.05} width={0.9} height={0.9} /> : null)),
        )}
        {Array.from({ length: wide + 1 }, (_, x) => (
          <line key={`x${x}`} className={x * 2 === wide ? "middle" : undefined} x1={x} x2={x} y1={0} y2={long} />
        ))}
        {Array.from({ length: long + 1 }, (_, z) => (
          <line key={`z${z}`} className={z * 2 === long ? "middle" : undefined} x1={0} x2={wide} y1={z} y2={z} />
        ))}
      </svg>
    </main>
  );
}
