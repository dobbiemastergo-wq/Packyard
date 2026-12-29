import { dataUrl } from "./dataUrl";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { amount, blockName } from "./builds";
import { makeArt, needed, place, tallest, type Picture, type Shape } from "./mapArt";
import { choose, mapBlocks, mapColours, presets, type Kind, type Preset } from "./mapBlocks";
import { ToolHead } from "./ToolHead";
import { redrawn } from "../motion";

const sizes = [1, 2, 3, 4];
const tiers = ["farm", "survival", "rare"];

/** The middle of the picture, cut to the shape of the maps. */
function fit(image: HTMLImageElement, width: number, height: number): Picture {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const scale = Math.max(width / image.width, height / image.height);
  context.drawImage(image, (width - image.width * scale) / 2, (height - image.height * scale) / 2, image.width * scale, image.height * scale);
  return context.getImageData(0, 0, width, height);
}

export function MapArtPage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [image, setImage] = useState<{ element: HTMLImageElement; name: string }>();
  const [across, setAcross] = useState(1);
  const [down, setDown] = useState(1);
  const [kind, setKind] = useState<Kind>("carpet");
  const [shape, setShape] = useState<Shape>("flat");
  const [preset, setPreset] = useState<Preset>("farm");
  const [off, setOff] = useState<ReadonlySet<string>>(new Set());
  const [smooth, setSmooth] = useState(true);
  const [saved, setSaved] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const picker = useRef<HTMLInputElement>(null);

  // Every carpet is wool or moss, so there is nothing to pick between.
  const tier = kind === "carpet" ? "farm" : preset;
  const chosen = useMemo(() => choose(tier, kind, off), [tier, kind, off]);
  const art = useMemo(
    () => image && makeArt(fit(image.element, across * 128, down * 128), chosen, shape, smooth),
    [image, across, down, chosen, shape, smooth],
  );
  const placed = useMemo(() => art && chosen.length > 0 && place(art, chosen, kind), [art, chosen, kind]);

  useEffect(() => setSaved(false), [placed]);
  useEffect(() => {
    if (!art || !canvas.current) return;
    canvas.current.width = art.width;
    canvas.current.height = art.height;
    canvas.current.getContext("2d")!.putImageData(new ImageData(art.looks, art.width, art.height), 0, 0);
    redrawn(canvas.current);
  }, [art]);

  const open = (file: File | undefined) => {
    if (!file) return;
    const element = new Image();
    element.onload = () => setImage({ element, name: file.name.replace(/\.[^.]*$/, "") });
    element.onerror = () => props.onError("That file isn't a picture");
    dataUrl(file).then((url) => (element.src = url), props.onError);
  };
  const save = () => {
    if (!placed || !image) return;
    invoke<boolean>("save_build", { name: image.name, ...placed }).then(setSaved, props.onError);
  };

  // Every block that the preset and the kind could use, to tick off.
  const possible = mapBlocks.filter((b) => tiers.indexOf(b.tier) <= tiers.indexOf(tier) && !!b.carpet === (kind === "carpet"));
  const toggle = (state: string) => {
    const next = new Set(off);
    if (!next.delete(state)) next.add(state);
    setOff(next);
  };

  return (
    <main>
      <ToolHead title="Map art" onBack={props.onBack} />
      <div className="tool-options">
        <button className={image ? undefined : "primary"} onClick={() => picker.current?.click()}>
          Open a picture
        </button>
        <input ref={picker} type="file" accept="image/*" hidden onChange={(e) => open(e.target.files?.[0])} />
        {(["across", "down"] as const).map((side) => (
          <label key={side}>
            Maps {side}
            <select
              className="narrow"
              value={side === "across" ? across : down}
              onChange={(e) => (side === "across" ? setAcross : setDown)(Number(e.target.value))}
            >
              {sizes.map((n) => (
                <option key={n}>{n}</option>
              ))}
            </select>
          </label>
        ))}
      </div>
      <div className="tool-options">
        <div className="seed-box">
          <button aria-pressed={kind === "carpet"} onClick={() => setKind("carpet")}>
            Carpet
          </button>
          <button aria-pressed={kind === "blocks"} onClick={() => setKind("blocks")}>
            Blocks
          </button>
        </div>
        <div className="seed-box">
          <button aria-pressed={shape === "flat"} onClick={() => setShape("flat")}>
            Flat
          </button>
          <button aria-pressed={shape === "stepped"} onClick={() => setShape("stepped")}>
            Stepped, more shades
          </button>
        </div>
        <label className="check">
          <input type="checkbox" checked={smooth} onChange={() => setSmooth(!smooth)} />
          Mix colours
        </label>
      </div>
      <div className="tool-options">
        <div className="seed-box">
          {presets.map(([key, name]) => (
            <button key={key} aria-pressed={tier === key} disabled={kind === "carpet"} onClick={() => setPreset(key)}>
              {name}
            </button>
          ))}
        </div>
        <span className="seed-hint">
          {kind === "carpet" ? "Only for Blocks: every carpet is easy to farm." : presets.find((p) => p[0] === tier)![2]}
        </span>
      </div>
      <details className="tool-panel">
        <summary>{chosen.length} colours. Choose the blocks</summary>
        <div className="block-ticks">
          {possible.map((b) => (
            <label className="check" key={b.state}>
              <input type="checkbox" checked={!off.has(b.state)} onChange={() => toggle(b.state)} />
              <i style={{ background: `rgb(${mapColours[b.colour].join(" ")})` }} />
              {blockName(b.state.replace(/\[.*/, ""))}
            </label>
          ))}
        </div>
      </details>
      {!chosen.length && <p>Tick at least one block.</p>}
      {art && placed && (
        <div className="art-split">
          <canvas ref={canvas} className="map-preview" aria-label="How it looks on the map" />
          <section className="tool-panel">
            <h2>What it takes</h2>
            {placed.size[1] > tallest && <p>Too steep to fit in a world. Use fewer maps down, or flat.</p>}
            <table className="materials">
              <tbody>
                {needed(placed).map(([state, count]) => (
                  <tr key={state}>
                    <td>{blockName(state)}</td>
                    <td>{count}</td>
                    <td>{amount(count, 64)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="seed-hint">
              {placed.size[0]} wide, {placed.size[1]} high, {placed.size[2]} long, with a row of {blockName("cobblestone").toLowerCase()} to the north.
              The top of the picture points north. To fill the {across * down === 1 ? "map" : "maps"} exactly, put the
              north-west corner of the schematic at an X of 64 and a Z of 63, or any number of 128s from there.
            </p>
            <button className={saved ? undefined : "primary"} onClick={save}>
              {saved ? "Saved" : "Save as a schematic"}
            </button>
          </section>
        </div>
      )}
    </main>
  );
}
