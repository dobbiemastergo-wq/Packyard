import { useState } from "react";
import { dyes, give, most, patterns, type Layer } from "./banner";
import { CopyLine } from "./CopyLine";
import { ToolHead } from "./ToolHead";

function Banner({ base, layers }: { base: string; layers: Layer[] }) {
  return (
    <svg className="banner" viewBox="0 0 20 40" role="img" aria-label="Your banner">
      <rect width="20" height="40" fill={dyes[base].colour} />
      {layers.map((layer, i) => {
        const { path, fade } = patterns[layer.pattern];
        const colour = dyes[layer.colour].colour;
        if (path) return <path key={i} d={path} fill={colour} fillRule="evenodd" />;
        return (
          <g key={i}>
            <linearGradient id={`fade-${i}`} x1="0" x2="0" y1={fade === "down" ? "0" : "1"} y2={fade === "down" ? "1" : "0"}>
              <stop offset="0" stopColor={colour} />
              <stop offset="1" stopColor={colour} stopOpacity="0" />
            </linearGradient>
            <rect width="20" height="40" fill={`url(#fade-${i})`} />
          </g>
        );
      })}
    </svg>
  );
}

function Dye(props: { label: string; value: string; onChange: (value: string) => void }) {
  return (
    <select aria-label={props.label} value={props.value} onChange={(e) => props.onChange(e.target.value)}>
      {Object.entries(dyes).map(([key, dye]) => (
        <option key={key} value={key}>
          {dye.name}
        </option>
      ))}
    </select>
  );
}

export function BannerPage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [base, setBase] = useState("white");
  const [layers, setLayers] = useState<Layer[]>([]);
  const change = (at: number, part: Partial<Layer>) => setLayers(layers.map((l, i) => (i === at ? { ...l, ...part } : l)));

  return (
    <main>
      <ToolHead title="Banner designer" onBack={props.onBack} />
      <div className="banner-split">
        <Banner base={base} layers={layers} />
        <div>
          <section className="tool-panel">
            <div className="tool-options">
              <label>
                Banner
                <Dye label="Banner colour" value={base} onChange={setBase} />
              </label>
            </div>
            {layers.map((layer, i) => (
              <div className="tool-options" key={i}>
                <select aria-label={`Pattern ${i + 1}`} value={layer.pattern} onChange={(e) => change(i, { pattern: e.target.value })}>
                  {Object.entries(patterns).map(([key, pattern]) => (
                    <option key={key} value={key}>
                      {pattern.name}
                    </option>
                  ))}
                </select>
                <Dye label={`Colour of pattern ${i + 1}`} value={layer.colour} onChange={(colour) => change(i, { colour })} />
                <button className="quiet" onClick={() => setLayers(layers.filter((_, at) => at !== i))}>
                  Remove
                </button>
              </div>
            ))}
            {layers.length < most && (
              <button onClick={() => setLayers([...layers, { pattern: "stripe_bottom", colour: base === "black" ? "white" : "black" }])}>
                Add a pattern
              </button>
            )}
          </section>
          <section className="tool-panel">
            <h2>How to make it</h2>
            <ol className="anvil-steps">
              <li>Craft a {dyes[base].name.toLowerCase()} banner: six {dyes[base].name.toLowerCase()} wool above a stick.</li>
              {layers.map((layer, i) => (
                <li key={i}>
                  In a loom, add {dyes[layer.colour].name.toLowerCase()} dye and pick "{patterns[layer.pattern].name}".
                </li>
              ))}
            </ol>
          </section>
          <h2 className="tool-group">Or with cheats, from 1.20.5</h2>
          <CopyLine text={give(base, layers)} onError={props.onError} />
        </div>
      </div>
    </main>
  );
}
