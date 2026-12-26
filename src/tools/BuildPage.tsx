import { useState } from "react";
import { amount, blockName, chooseBuild, type Build } from "./builds";
import { BuildView } from "./BuildView";
import { ToolHead } from "./ToolHead";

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
          <BuildView build={build} layers={shown} />
        </>
      )}
      {build && show === "materials" && (
        <section className="tool-panel">
          <table className="materials">
            <thead>
              <tr>
                <th>Item</th>
                <th>How many</th>
                <th>To carry</th>
              </tr>
            </thead>
            <tbody>
              {build.materials.map((m) => (
                <tr key={m.item}>
                  <td>{blockName(m.item)}</td>
                  <td>{m.count}</td>
                  <td>{amount(m.count, m.stack)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </main>
  );
}
