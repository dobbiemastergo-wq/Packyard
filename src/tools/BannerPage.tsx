import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import {
  canDraw,
  drawFlag,
  drawShield,
  drawStanding,
  dyes,
  giveBanner,
  giveShield,
  hasPattern,
  materials,
  most,
  patterns,
  readDesign,
  textureNames,
  type Design,
  type Layer,
  type Pixels,
  type Textures,
} from "./banner";
import { CopyLine } from "./CopyLine";
import { dataUrl } from "./dataUrl";
import { ToolHead } from "./ToolHead";

const kept = "packyard.banner";

const itemNames = [
  "item/stick",
  "item/paper",
  "item/iron_ingot",
  "block/oak_planks",
  ...Object.keys(dyes).flatMap((colour) => [`item/${colour}_dye`, `block/${colour}_wool`]),
  ...Object.values(patterns).flatMap((p) => (p.item ? [`item/${p.item.id}_banner_pattern`] : [])),
];

interface Game {
  textures: Textures;
  /** The pictures of items, as addresses. */
  icons: Record<string, string>;
}

async function load(): Promise<Game> {
  const files = await invoke<Record<string, number[]>>("game_textures", { names: [...textureNames, ...itemNames] });
  const game: Game = { textures: new Map(), icons: {} };
  await Promise.all(
    Object.entries(files).map(async ([name, bytes]) => {
      const url = await dataUrl(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
      if (itemNames.includes(name)) {
        game.icons[name] = url;
        return;
      }
      const picture = new Image();
      picture.src = url;
      await picture.decode();
      const canvas = document.createElement("canvas");
      canvas.width = picture.width;
      canvas.height = picture.height;
      const context = canvas.getContext("2d")!;
      context.drawImage(picture, 0, 0);
      game.textures.set(name, context.getImageData(0, 0, picture.width, picture.height));
    }),
  );
  return game;
}

function address({ width, height, data }: Pixels): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  canvas.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
  return canvas.toDataURL();
}

/** A picture of the game's pixels, each shown as a square of `zoom` by `zoom`. */
function Shown({ pixels, zoom, label = "" }: { pixels: Pixels; zoom: number; label?: string }) {
  const url = useMemo(() => address(pixels), [pixels]);
  return <img className="pixels" src={url} width={pixels.width * zoom} height={pixels.height * zoom} alt={label} />;
}

function Dyes(props: { label: string; value: string; icons: Game["icons"]; onChange: (colour: string) => void }) {
  return (
    <div className="dye-row" role="group" aria-label={props.label}>
      {Object.entries(dyes).map(([key, dye]) => (
        <button key={key} title={dye.name} aria-label={dye.name} aria-pressed={props.value === key} onClick={() => props.onChange(key)}>
          {props.icons[`item/${key}_dye`] ? (
            <img className="pixels" src={props.icons[`item/${key}_dye`]} width={32} height={32} alt="" />
          ) : (
            <i style={{ background: `rgb(${dye.rgb})` }} />
          )}
        </button>
      ))}
    </div>
  );
}

function Slot({ name, url, children }: { name?: string; url?: string; children?: ReactNode }) {
  return (
    <span className="slot" title={name}>
      {url ? <img src={url} alt={name} /> : children}
    </span>
  );
}

const Slots = ({ across, children }: { across: number; children: ReactNode }) => (
  <span className="slots" style={{ "--across": across } as CSSProperties}>
    {children}
  </span>
);

function Step(props: { slots: ReactNode; result: ReactNode; children: ReactNode }) {
  return (
    <div className="craft-step">
      {props.slots}
      <span className="craft-arrow" aria-hidden="true">
        →
      </span>
      {props.result}
      <p>{props.children}</p>
    </div>
  );
}

function Recipe({ design, game }: { design: Design; game: Game }) {
  const { textures, icons } = game;
  const { base, layers } = design;
  const colour = (key: string) => dyes[key].name.toLowerCase();
  const wool = <Slot name={`${dyes[base].name} wool`} url={icons[`block/${base}_wool`]} />;
  const stick = <Slot name="Stick" url={icons["item/stick"]} />;
  const planks = <Slot name="Planks" url={icons["block/oak_planks"]} />;
  const iron = <Slot name="Iron ingot" url={icons["item/iron_ingot"]} />;
  const empty = <Slot />;
  const flag = (count: number) => <Shown pixels={drawFlag(textures, { base, layers: layers.slice(0, count) })} zoom={2} />;
  const need = materials(design);
  const list = [
    `6 ${colour(need.wool.colour)} wool`,
    "1 stick",
    ...need.dyes.map((d) => `${d.count} ${colour(d.colour)} dye`),
    ...need.items.map((item) => item.name),
  ];
  return (
    <section className="tool-panel">
      <h2>How to make it</h2>
      <p>You need {list.join(", ")}. For the shield, also 6 planks and an iron ingot.</p>
      <Step
        slots={
          <Slots across={3}>
            {wool}
            {wool}
            {wool}
            {wool}
            {wool}
            {wool}
            {empty}
            {stick}
            {empty}
          </Slots>
        }
        result={<Slot>{flag(0)}</Slot>}
      >
        In a crafting table, make a {colour(base)} banner.
      </Step>
      {layers.map((layer, i) => {
        const { name, item } = patterns[layer.pattern];
        return (
          <Step
            key={i}
            slots={
              <Slots across={3}>
                <Slot name="Your banner">{flag(i)}</Slot>
                <Slot name={`${dyes[layer.colour].name} dye`} url={icons[`item/${layer.colour}_dye`]} />
                {item ? <Slot name={item.name} url={icons[`item/${item.id}_banner_pattern`] ?? icons["item/paper"]} /> : empty}
              </Slots>
            }
            result={<Slot>{flag(i + 1)}</Slot>}
          >
            In a loom, add {colour(layer.colour)} dye and pick "{name}".
            {item && (
              <small>
                Needs the {item.name}, which you keep. {item.how}
              </small>
            )}
          </Step>
        );
      })}
      <Step
        slots={
          <Slots across={3}>
            {planks}
            {iron}
            {planks}
            {planks}
            {planks}
            {planks}
            {empty}
            {planks}
            {empty}
          </Slots>
        }
        result={
          <Slot name="Shield">
            <Shown pixels={drawShield(textures, null)} zoom={1} />
          </Slot>
        }
      >
        Make a shield.
      </Step>
      <Step
        slots={
          <Slots across={2}>
            <Slot name="Shield">
              <Shown pixels={drawShield(textures, null)} zoom={1} />
            </Slot>
            <Slot name="Your banner">{flag(layers.length)}</Slot>
          </Slots>
        }
        result={
          <Slot name="Shield with your design">
            <Shown pixels={drawShield(textures, design)} zoom={1} />
          </Slot>
        }
      >
        Put both in the crafting grid.
        <small>The banner is used up. To keep one, copy it first: put it in the grid with a blank {colour(base)} banner.</small>
      </Step>
    </section>
  );
}

export function BannerPage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [game, setGame] = useState<Game | null>(null);
  const [design, setDesign] = useState(() => readDesign(localStorage.getItem(kept)));
  const [dye, setDye] = useState(design.base === "black" ? "white" : "black");
  const [chosen, setChosen] = useState<number | null>(null);
  const { onError } = props;
  const { base, layers } = design;

  useEffect(() => {
    load().then(setGame, onError);
  }, [onError]);
  useEffect(() => localStorage.setItem(kept, JSON.stringify(design)), [design]);

  const head = <ToolHead title="Banner designer" onBack={props.onBack} />;
  if (!game || !canDraw(game.textures))
    return (
      <main>
        {head}
        <p>{game ? "Play Minecraft once on this computer. The designer draws with its pictures." : "Loading…"}</p>
      </main>
    );
  const { textures, icons } = game;

  const setLayers = (next: Layer[]) => setDesign({ base, layers: next });
  const change = (at: number, part: Partial<Layer>) => setLayers(layers.map((l, i) => (i === at ? { ...l, ...part } : l)));
  const move = (at: number, by: number) => {
    const next = [...layers];
    [next[at], next[at + by]] = [next[at + by], next[at]];
    setLayers(next);
    setChosen(null);
  };
  const editing = chosen === null ? undefined : layers[chosen];
  const colour = editing?.colour ?? dye;
  const pick = (pattern: string) => {
    if (chosen !== null && editing) change(chosen, { pattern });
    else setLayers([...layers, { pattern, colour }]);
  };

  return (
    <main>
      {head}
      <div className="banner-split">
        <div className="tool-panel banner-shown">
          <figure>
            <Shown pixels={drawStanding(textures, design)} zoom={8} label="Your banner" />
            <figcaption>Banner</figcaption>
          </figure>
          <figure>
            <Shown pixels={drawShield(textures, design)} zoom={12} label="Your design on a shield" />
            <figcaption>Shield</figcaption>
          </figure>
        </div>
        <div>
          <section className="tool-panel">
            <h2>Banner colour</h2>
            <Dyes label="Banner colour" value={base} icons={icons} onChange={(next) => setDesign({ base: next, layers })} />
          </section>
          <section className="tool-panel">
            <h2>
              Patterns, {layers.length} of {most}
            </h2>
            {layers.length > 0 && (
              <ol className="banner-layers">
                {layers.map((layer, i) => (
                  <li key={i}>
                    <button className="quiet" aria-pressed={chosen === i} onClick={() => setChosen(chosen === i ? null : i)}>
                      <Shown pixels={drawFlag(textures, { base, layers: [layer] })} zoom={1} />
                      {dyes[layer.colour].name}: {patterns[layer.pattern].name}
                    </button>
                    <button className="quiet" aria-label={`Move pattern ${i + 1} up`} disabled={i === 0} onClick={() => move(i, -1)}>
                      ↑
                    </button>
                    <button className="quiet" aria-label={`Move pattern ${i + 1} down`} disabled={i === layers.length - 1} onClick={() => move(i, 1)}>
                      ↓
                    </button>
                    <button
                      className="quiet"
                      onClick={() => {
                        setLayers(layers.filter((_, at) => at !== i));
                        setChosen(null);
                      }}
                    >
                      Remove
                    </button>
                  </li>
                ))}
              </ol>
            )}
            {!editing && layers.length === most ? (
              <p>A loom stops at {most} patterns. Pick one above to change it.</p>
            ) : (
              <>
                <p>{editing ? `Changing pattern ${chosen! + 1}. Click it again to add another.` : "Pick a dye, then a pattern to add."}</p>
                <Dyes
                  label="Dye"
                  value={colour}
                  icons={icons}
                  onChange={(next) => {
                    setDye(next);
                    if (chosen !== null) change(chosen, { colour: next });
                  }}
                />
                <div className="pattern-grid">
                  {Object.entries(patterns)
                    .filter(([key]) => hasPattern(textures, key))
                    .map(([key, pattern]) => (
                      <button
                        key={key}
                        title={pattern.item ? `${pattern.name}, needs the ${pattern.item.name}` : pattern.name}
                        aria-label={pattern.name}
                        aria-pressed={editing?.pattern === key}
                        onClick={() => pick(key)}
                      >
                        <Shown pixels={drawFlag(textures, { base, layers: [{ pattern: key, colour }] })} zoom={2} />
                      </button>
                    ))}
                </div>
              </>
            )}
          </section>
          <Recipe design={design} game={game} />
          <h2 className="tool-group">Or with cheats, from 1.20.5</h2>
          <CopyLine text={giveBanner(design)} onError={onError} />
          <CopyLine text={giveShield(design)} onError={onError} />
        </div>
      </div>
    </main>
  );
}
