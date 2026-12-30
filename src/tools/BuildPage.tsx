import { lazy, Suspense, useState } from "react";
import { amount, blockName, chooseBuild, type Build } from "./builds";
import { ToolHead } from "./ToolHead";

// The 3D parts are large, so they load when there is a build to draw.
const BuildView = lazy(() => import("./BuildView"));

/** Looking at a build, or at what it takes. Both are about the same file. */
export function BuildPage(props: {
  show: "preview" | "materials";
  build: Build | null;
  onBuild: (build: Build) => void;
  onShow: (show: "preview" | "materials") => void;
  onBack: () => void;
  onError: (error: unknown) => void;
}) {
  const { show, build } = props;
  const [opening, setOpening] = useState(false);
  const [layers, setLayers] = useState(Infinity);
  const open = () => {
    setOpening(true);
    chooseBuild()
      .then((chosen) => {
        if (!chosen) return;
        setLayers(Infinity);
        props.onBuild(chosen);
      })
      .catch(props.onError)
      .finally(() => setOpening(false));
  };
  const high = build?.size[1] ?? 0;
  const shown = Math.min(layers, high);

  return (
    <main>
      <ToolHead title={show === "preview" ? "Schematic preview" : "Material list"} onBack={props.onBack} />
      <div className="tool-options">
        <button className={build ? undefined : "primary"} disabled={opening} onClick={open}>
          {opening ? "Opening..." : "Open a file"}
        </button>
        {build ? (
          <>
            <b>{build.name}</b>
            <span>
              {build.size[0]} wide, {build.size[1]} high, {build.size[2]} long
            </span>
            <button className="quiet" onClick={() => props.onShow(show === "preview" ? "materials" : "preview")}>
              {show === "preview" ? "What it takes" : "Look at it"}
            </button>
          </>
        ) : (
          <span className="seed-hint">From Litematica, WorldEdit or a structure block (.litematic, .schem, .nbt).</span>
        )}
      </div>
      {build && show === "preview" && !build.blocks.length && <p>This build is too big to draw. The list of what it takes still works.</p>}
      {build && show === "preview" && build.blocks.length > 0 && (
        <>
          <div className="tool-options">
            <label>
              Layers shown
              <input type="range" min={1} max={high} value={shown} onChange={(e) => setLayers(Number(e.target.value))} />
            </label>
            <span>
              {shown} of {high}
            </span>
          </div>
          <Suspense fallback={<div className="build-view" />}>
            <BuildView build={build} layers={shown} />
          </Suspense>
        </>
      )}
      {build && show === "materials" && <Materials key={`${build.name} ${build.size.join("x")}`} build={build} />}
    </main>
  );
}

/** What a build takes, with a tick for what has been collected. Ticks are kept for the next time. */
function Materials({ build }: { build: Build }) {
  const key = `materials-ticked ${build.name} ${build.size.join("x")}`;
  const [ticked, setTicked] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "[]");
    } catch {
      return [];
    }
  });
  const keep = (now: string[]) => {
    localStorage.setItem(key, JSON.stringify(now));
    setTicked(now);
  };
  const done = build.materials.filter((m) => ticked.includes(m.item)).length;
  return (
    <section className="tool-panel">
      <div className="all-none">
        <span>
          {done} of {build.materials.length} collected
        </span>
        {done > 0 && (
          <button className="quiet" onClick={() => keep([])}>
            Clear ticks
          </button>
        )}
      </div>
      <table className="materials">
        <thead>
          <tr>
            <th>Item</th>
            <th>How many</th>
            <th>To carry</th>
          </tr>
        </thead>
        <tbody>
          {build.materials.map((m) => {
            const has = ticked.includes(m.item);
            return (
              <tr key={m.item} className={has ? "done" : undefined}>
                <td>
                  <label className="check">
                    <input type="checkbox" checked={has} onChange={() => keep(has ? ticked.filter((i) => i !== m.item) : [...ticked, m.item])} />
                    {blockName(m.item)}
                  </label>
                </td>
                <td>{m.count}</td>
                <td>{amount(m.count, m.stack)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}
