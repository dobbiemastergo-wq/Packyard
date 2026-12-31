import { type PointerEvent, useCallback, useEffect, useRef, useState } from "react";
import { Glyph } from "../icons";
import { ColourPicker } from "../ColourPicker";
import * as api from "./api";
import { drawFlat, pickFlat } from "./flat";
import { type Layer, type PartName, partNames, type Spot } from "./layout";
import {
  apply,
  type Brush,
  type Colour,
  colourAt,
  coloursOf,
  fromHex,
  type Pixels,
  toHex,
  type Tool,
} from "./pixels";
import { decode, encode } from "./png";
import { SkinScene } from "./scene";
import { fill } from "./SkinView";
import type { Wear } from "./useWear";

const tools: { tool: Tool; label: string; key: string }[] = [
  { tool: "draw", label: "Draw", key: "b" },
  { tool: "fill", label: "Fill", key: "g" },
  { tool: "pick", label: "Pick colour", key: "i" },
  { tool: "erase", label: "Erase", key: "e" },
  { tool: "lighten", label: "Lighten", key: "l" },
  { tool: "darken", label: "Darken", key: "d" },
];
const palette = [
  "#ffffff", "#b9bec4", "#6b7378", "#1d1f24",
  "#a33a3b", "#d9703f", "#e3bf4b", "#5d8f45",
  "#2f6f7e", "#6fb7d6", "#33508b", "#5e3a80",
  "#c96a93", "#e8b48c", "#8d5b3e", "#4a2f22",
];
const partLabels: Record<PartName, string> = {
  head: "Head",
  body: "Body",
  rightArm: "Right arm",
  leftArm: "Left arm",
  rightLeg: "Right leg",
  leftLeg: "Left leg",
};
const MOST_UNDO = 200;

interface Work {
  /** Every state of the image, oldest first, and which one is showing. */
  states: Pixels[];
  at: number;
}

export function Editor(props: {
  skin: api.Skin;
  wear: Wear;
  onSaved: (skin: api.Skin) => void;
  onBack: () => void;
  onError: (error: unknown) => void;
}) {
  const { skin, onSaved, onError } = props;
  const { arms } = skin;
  const [work, setWork] = useState<Work | null>(null);
  const [view, setView] = useState<"model" | "flat">("model");
  const [layer, setLayer] = useState<Layer>("base");
  const [parts, setParts] = useState<ReadonlySet<PartName>>(new Set(partNames));
  const [grid, setGrid] = useState(true);
  const [brush, setBrush] = useState<Brush>({
    tool: "draw",
    colour: fromHex("#a33a3b"),
    size: 1,
    mirror: false,
  });
  const saving = useSaving(skin, onSaved, onError);

  // Read only once: after that, this editor is what changes the image.
  const first = useRef(skin);
  useEffect(() => {
    decode(first.current).then((pixels) => setWork({ states: [pixels], at: 0 }), onError);
  }, [onError]);

  const show = useCallback(
    (next: Work) => {
      setWork(next);
      saving.save(next.states[next.at]);
    },
    [saving.save],
  );

  const step = useCallback(
    (by: number) => {
      if (work?.states[work.at + by]) show({ ...work, at: work.at + by });
    },
    [work, show],
  );

  function add(pixels: Pixels) {
    if (!work) return;
    const states = [...work.states.slice(0, work.at + 1), pixels].slice(-MOST_UNDO);
    show({ states, at: states.length - 1 });
  }

  const choose = useCallback((tool: Tool) => {
    setBrush((b) => ({ ...b, tool }));
    if (tool === "erase") setLayer("outer");
  }, []);

  useEffect(() => {
    function press(event: KeyboardEvent) {
      if (event.target instanceof HTMLInputElement && event.target.type === "text") return;
      const key = event.key.toLowerCase();
      if (event.ctrlKey && (key === "z" || key === "y")) {
        event.preventDefault();
        step(key === "y" || event.shiftKey ? 1 : -1);
      } else if (!event.ctrlKey && !event.altKey && !event.metaKey) {
        const found = tools.find((t) => t.key === key);
        if (found) choose(found.tool);
      }
    }
    addEventListener("keydown", press);
    return () => removeEventListener("keydown", press);
  }, [step, choose]);

  if (!work) return null;
  const pixels = work.states[work.at];
  const original = work.states[0];

  return (
    <>
      <div className="editor-head">
        <button className="quiet" data-back onClick={props.onBack}>
          <Glyph name="back" />
          Your skins
        </button>
        <h1>{skin.name}</h1>
        <div className="buttons">
          <span className="saved" role="status">
            {saving.state}
          </span>
          <button onClick={() => step(-1)} disabled={work.at === 0} title="Undo (Ctrl+Z)">
            <Glyph name="undo" />
            Undo
          </button>
          <button
            onClick={() => step(1)}
            disabled={work.at === work.states.length - 1}
            title="Redo (Ctrl+Y)"
          >
            <Glyph name="redo" />
            Redo
          </button>
          {props.wear.account && (
            <button
              className="primary"
              disabled={props.wear.busy}
              onClick={() => void props.wear.put(skin.name, encode(pixels), skin.arms)}
            >
              {props.wear.busy ? "Putting it on…" : "Wear it"}
            </button>
          )}
        </div>
      </div>
      <div className="editor">
        <div className="stage">
          <div className="skin-row">
            <Switch
              label="View"
              value={view}
              options={{ model: "3D", flat: "Flat" }}
              onChange={setView}
            />
            <label className="check">
              <input type="checkbox" checked={grid} onChange={(e) => setGrid(e.target.checked)} />
              Pixel lines
            </label>
          </div>
          <Surface
            key={view}
            flat={view === "flat"}
            pixels={pixels}
            arms={arms}
            layer={layer}
            parts={parts}
            grid={grid}
            brush={brush}
            onPick={(colour) => setBrush((b) => ({ ...b, colour, tool: "draw" }))}
            onStroke={add}
          />
          <p className="hint">
            {view === "model"
              ? "Drag on the player to paint, or beside it to turn. The right mouse button always turns. Scroll to zoom."
              : "This is the skin file itself. The faded parts belong to the other layer."}
          </p>
        </div>
        <div className="panel">
          <section>
            <h2>Layer</h2>
            <Switch
              label="Layer"
              value={layer}
              options={{ base: "Skin", outer: "Outer layer" }}
              onChange={(next) => {
                setLayer(next);
                if (next === "base" && brush.tool === "erase") choose("draw");
              }}
            />
            <p className="hint">
              {layer === "base"
                ? "The body itself. The outer layer is hidden while you paint it."
                : "Sits just above the skin, for hair, hats, jackets and sleeves."}
            </p>
          </section>
          <section>
            <h2>Tool</h2>
            <div className="tools">
              {tools.map(({ tool, label, key }) => (
                <button
                  key={tool}
                  aria-pressed={brush.tool === tool}
                  title={`${label} (${key.toUpperCase()})`}
                  onClick={() => choose(tool)}
                >
                  <Glyph name={tool} />
                  {label}
                </button>
              ))}
            </div>
            <div className="skin-row">
              <span>Brush size</span>
              <Switch
                label="Brush size"
                value={String(brush.size) as "1" | "2" | "3"}
                options={{ 1: "1", 2: "2", 3: "3" }}
                onChange={(size) => setBrush({ ...brush, size: Number(size) })}
              />
            </div>
            <label className="check">
              <input
                type="checkbox"
                checked={brush.mirror}
                onChange={(e) => setBrush({ ...brush, mirror: e.target.checked })}
              />
              Paint both sides at once
            </label>
          </section>
          <Colours
            colour={brush.colour}
            used={coloursOf(pixels, arms, 12)}
            onChoose={(colour) =>
              setBrush((b) => ({
                ...b,
                colour,
                tool: b.tool === "fill" || b.tool === "draw" ? b.tool : "draw",
              }))
            }
          />
          {view === "model" && (
            <section>
              <h2>Show</h2>
              <div className="figure">
                {partNames.map((part) => (
                  <button
                    key={part}
                    className={part}
                    aria-label={partLabels[part]}
                    title={partLabels[part]}
                    aria-pressed={parts.has(part)}
                    onClick={() => {
                      const next = new Set(parts);
                      if (!next.delete(part)) next.add(part);
                      setParts(next);
                    }}
                  />
                ))}
              </div>
              <p className="hint">Hide a part to reach what is behind it.</p>
            </section>
          )}
          <button
            className="quiet"
            disabled={pixels === original}
            onClick={() => add(original)}
            title="Goes back to how the skin was when you opened it. You can undo this."
          >
            Reset my changes
          </button>
        </div>
      </div>
    </>
  );
}

/** Saves after every change. While one save runs, only the newest image waits. */
function useSaving(
  skin: api.Skin,
  onSaved: (skin: api.Skin) => void,
  onError: (error: unknown) => void,
) {
  const [state, setState] = useState("");
  const waiting = useRef<Pixels | null>(null);
  const busy = useRef(false);
  const { id, name, arms } = skin;

  const save = useCallback(
    async (pixels: Pixels) => {
      waiting.current = pixels;
      if (busy.current) return;
      busy.current = true;
      setState("Saving…");
      try {
        while (waiting.current) {
          const next: Pixels = waiting.current;
          waiting.current = null;
          onSaved(await api.saveSkin(id, name, arms, encode(next)));
        }
        setState("Saved");
      } catch (error) {
        setState("Not saved");
        onError(error);
      } finally {
        busy.current = false;
      }
    },
    [id, name, arms, onSaved, onError],
  );
  return { save, state };
}

function Switch<T extends string>(props: {
  label: string;
  value: T;
  options: Record<T, string>;
  onChange: (value: T) => void;
}) {
  return (
    <div className="switch" role="group" aria-label={props.label}>
      {(Object.keys(props.options) as T[]).map((key) => (
        <button key={key} aria-pressed={props.value === key} onClick={() => props.onChange(key)}>
          {props.options[key]}
        </button>
      ))}
    </div>
  );
}

function Colours(props: {
  colour: Colour;
  used: Colour[];
  onChoose: (colour: Colour) => void;
}) {
  const current = toHex(props.colour);
  const swatch = (hex: string) => (
    <button
      key={hex}
      className="swatch"
      style={{ background: hex }}
      aria-label={`Colour ${hex}`}
      title={hex}
      aria-pressed={hex === current}
      onClick={() => props.onChoose(fromHex(hex))}
    />
  );
  return (
    <section>
      <h2>Colour</h2>
      <ColourPicker
        label="Any colour"
        className="current"
        value={current}
        onChange={(hex) => props.onChoose(fromHex(hex))}
      >
        Any colour
      </ColourPicker>
      <div className="swatches">{palette.map(swatch)}</div>
      <h3>In this skin</h3>
      <div className="swatches">{props.used.map(toHex).map(swatch)}</div>
    </section>
  );
}

/** The model or the flat image, and everything the mouse does on it. */
function Surface(props: {
  flat: boolean;
  pixels: Pixels;
  arms: api.Arms;
  layer: Layer;
  parts: ReadonlySet<PartName>;
  grid: boolean;
  brush: Brush;
  onPick: (colour: Colour) => void;
  onStroke: (pixels: Pixels) => void;
}) {
  const { flat, pixels, arms, layer, parts, grid, brush } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<SkinScene>(null);
  const marked = useRef<Spot>(undefined);
  /** The image while a stroke is being drawn. */
  const stroke = useRef<{ pixels: Pixels; done: Set<number>; changed: boolean; x: number; y: number }>(
    null,
  );
  const turning = useRef(false);

  const draw = useCallback(() => {
    const image = stroke.current?.pixels ?? pixels;
    const view = scene.current;
    if (flat) {
      drawFlat(canvas.current!, image, arms, layer, grid, marked.current);
    } else if (view) {
      view.setSkin(image, arms);
      view.setVisible({ parts, outer: layer === "outer", grid: grid ? layer : null });
      view.mark(marked.current);
      view.render();
    }
  }, [flat, pixels, arms, layer, parts, grid]);
  const redraw = useRef(draw);

  useEffect(() => {
    if (flat) return;
    const view = new SkinScene();
    scene.current = view;
    const stopFollowing = fill(host.current!, view, () => redraw.current());
    // React can't stop the page from scrolling, so this one is added by hand.
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      view.zoom(Math.exp(event.deltaY * 0.0012), event.clientX, event.clientY);
      view.render();
    };
    view.canvas.addEventListener("wheel", wheel, { passive: false });
    return () => {
      stopFollowing();
      view.dispose();
      scene.current = null;
    };
  }, [flat]);

  useEffect(() => {
    redraw.current = draw;
    draw();
  }, [draw]);

  const pick = (x: number, y: number) =>
    flat ? pickFlat(canvas.current!, x, y, arms, layer) : scene.current?.pick(x, y, layer);

  /** Paints from the last place to this one, so that quick strokes have no gaps. */
  function paintTo(x: number, y: number) {
    const now = stroke.current;
    if (!now) return;
    const steps = Math.max(1, Math.ceil(Math.hypot(x - now.x, y - now.y) / 3));
    for (let i = 1; i <= steps; i++) {
      const spot = pick(now.x + ((x - now.x) * i) / steps, now.y + ((y - now.y) * i) / steps);
      if (spot && apply(now.pixels, arms, spot.index, brush, now.done)) now.changed = true;
    }
    now.x = x;
    now.y = y;
  }

  function down(event: PointerEvent<HTMLElement>) {
    if (stroke.current || turning.current) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const spot = pick(event.clientX, event.clientY);
    if (event.button !== 0 || !spot) {
      turning.current = !flat;
      return;
    }
    if (brush.tool === "pick") {
      const colour = colourAt(pixels, spot.index);
      if (colour) props.onPick(colour);
      return;
    }
    stroke.current = {
      pixels: pixels.slice(),
      done: new Set(),
      changed: false,
      x: event.clientX,
      y: event.clientY,
    };
    paintTo(event.clientX, event.clientY);
    draw();
  }

  function move(event: PointerEvent) {
    if (turning.current) {
      scene.current?.rotate(event.movementX, event.movementY);
      marked.current = undefined;
    } else {
      // Filling again wherever the mouse goes would surprise people.
      if (brush.tool !== "fill") paintTo(event.clientX, event.clientY);
      marked.current = pick(event.clientX, event.clientY);
    }
    draw();
  }

  function up() {
    turning.current = false;
    const finished = stroke.current;
    stroke.current = null;
    if (finished?.changed) props.onStroke(finished.pixels);
  }

  return (
    <div
      ref={host}
      className={flat ? "flat" : "model"}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onPointerLeave={() => {
        marked.current = undefined;
        draw();
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {flat && <canvas ref={canvas} />}
    </div>
  );
}
