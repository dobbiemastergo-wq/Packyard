import { invoke } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { seedExplored, seedWorlds, type Dimension, type Point, type SeedWorld } from "./api";
import { blockColour } from "./blockColours";
import { blockName } from "./builds";
import { dataUrl } from "./dataUrl";
import { SpotPopup } from "./SpotPopup";
import { ToolHead } from "./ToolHead";
import { pictureOf } from "./worldPicture";

/** Cells on each side of a tile, as the app's core cuts them. */
const CELLS = 128;
/** Blocks in a pixel, from close up to far away. */
const zooms = [0.25, 0.5, 1, 2, 4];
const dimensions: [Dimension, string][] = [
  ["overworld", "Overworld"],
  ["nether", "Nether"],
  ["end", "End"],
];

type Tile = { palette: string[]; blocks: number[]; heights: number[]; picture: HTMLCanvasElement };

/** Colours a tile, darker where the land goes down to the north and lighter where it goes up. */
function paint(tile: Omit<Tile, "picture">): HTMLCanvasElement {
  const picture = document.createElement("canvas");
  picture.width = picture.height = CELLS;
  const context = picture.getContext("2d")!;
  const colours = tile.palette.map(blockColour);
  tile.blocks.forEach((block, i) => {
    if (!block) return;
    const x = i % CELLS;
    const z = Math.floor(i / CELLS);
    context.fillStyle = colours[block];
    context.fillRect(x, z, 1, 1);
    const north = i - CELLS;
    if (north < 0 || !tile.blocks[north] || tile.heights[north] === tile.heights[i]) return;
    context.fillStyle = tile.heights[i] > tile.heights[north] ? "rgb(255 255 255 / 0.18)" : "rgb(0 0 0 / 0.22)";
    context.fillRect(x, z, 1, 1);
  });
  return picture;
}

export function WorldMapPage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [worlds, setWorlds] = useState<SeedWorld[]>();
  const [index, setIndex] = useState(0);
  const [dimension, setDimension] = useState<Dimension>("overworld");
  const [zoom, setZoom] = useState(2);
  const [middle, setMiddle] = useState<[number, number]>([0, 0]);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [loaded, setLoaded] = useState(0);
  const [under, setUnder] = useState("");
  /** A point of the map that was right-clicked. */
  const [spot, setSpot] = useState<Point>();
  /** How far saving the picture is, in words. */
  const [saving, setSaving] = useState<string>();
  const [saved, setSaved] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const tiles = useRef(new Map<string, Tile | null>());
  const drag = useRef<{ x: number; y: number; from: [number, number] }>(undefined);
  const world = worlds?.[index];
  const death = world?.death;
  /** Where to go once the dimension has changed. */
  const goTo = useRef<[number, number]>(undefined);
  const bpp = zooms[zoom];
  const step = Math.max(1, Math.ceil(bpp));
  const span = CELLS * step;
  const key = (x: number, z: number) => `${world?.pack_id}/${world?.folder}/${dimension}/${step}/${x}/${z}`;

  useEffect(() => {
    seedWorlds().then(setWorlds, props.onError);
    // Only once.
    // eslint-disable-next-line
  }, []);
  // Starts where the player was.
  useEffect(() => {
    const at = world?.player?.dimension === dimension ? world.player : undefined;
    setMiddle(goTo.current ?? (at ? [at.x, at.z] : [0, 0]));
    goTo.current = undefined;
    setSpot(undefined);
    setSaved("");
    // Not when the worlds are read again, which would move the map.
    // eslint-disable-next-line
  }, [world?.pack_id, world?.folder, dimension]);

  // Another world or dimension is another map.
  useEffect(() => {
  }, [world?.pack_id, world?.folder, dimension]);
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setSize({ width: element.clientWidth, height: element.clientHeight }));
    observer.observe(element);
    return () => observer.disconnect();
  }, [world]);

  // Listened for here, as React's own can't keep the page from scrolling along.
  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      setZoom((z) => Math.min(zooms.length - 1, Math.max(0, z + Math.sign(e.deltaY))));
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, [world]);

  const left = middle[0] - (size.width / 2) * bpp;
  const top = middle[1] - (size.height / 2) * bpp;
  const visible: [number, number][] = [];
  if (world && size.width) {
    for (let z = Math.floor(top / span); z <= Math.floor((top + size.height * bpp) / span); z++)
      for (let x = Math.floor(left / span); x <= Math.floor((left + size.width * bpp) / span); x++) visible.push([x, z]);
  }

  // One tile at a time, the nearest to the middle first.
  useEffect(() => {
    const far = ([x, z]: [number, number]) => Math.hypot((x + 0.5) * span - middle[0], (z + 0.5) * span - middle[1]);
    const missing = visible.filter(([x, z]) => !tiles.current.has(key(x, z))).sort((a, b) => far(a) - far(b));
    if (!missing.length || [...tiles.current.values()].includes(null)) return;
    const [x, z] = missing[0];
    const name = key(x, z);
    tiles.current.set(name, null);
    invoke<Omit<Tile, "picture">>("world_tile", { pack: world!.pack_id, world: world!.folder, dimension, step, x, z }).then(
      (tile) => {
        tiles.current.set(name, { ...tile, picture: paint(tile) });
        setLoaded((n) => n + 1);
      },
      (error) => {
        tiles.current.delete(name);
        props.onError(error);
      },
    );
  });

  useLayoutEffect(() => {
    const element = canvas.current;
    if (!element) return;
    element.width = size.width;
    element.height = size.height;
    const context = element.getContext("2d")!;
    context.imageSmoothingEnabled = false;
    for (const [x, z] of visible) {
      const tile = tiles.current.get(key(x, z));
      if (!tile) continue;
      const sx = Math.floor((x * span - left) / bpp);
      const sz = Math.floor((z * span - top) / bpp);
      context.drawImage(tile.picture, sx, sz, Math.ceil(span / bpp), Math.ceil(span / bpp));
    }
  }, [loaded, size, middle, zoom, world, dimension]);

  /** The block under a point of the window. */
  const blockAt = (clientX: number, clientY: number): Point => {
    const area = box.current!.getBoundingClientRect();
    return [Math.floor(left + (clientX - area.left) * bpp), Math.floor(top + (clientY - area.top) * bpp)];
  };
  const you = world?.player?.dimension === dimension ? world.player : undefined;

  const point = (clientX: number, clientY: number) => {
    const [x, z] = blockAt(clientX, clientY);
    const tile = tiles.current.get(key(Math.floor(x / span), Math.floor(z / span)));
    const cell = (n: number) => Math.floor((((n % span) + span) % span) / step);
    const at = cell(z) * CELLS + cell(x);
    const block = tile?.blocks[at];
    setUnder(`X ${x}, Z ${z}` + (tile && block ? ` · ${blockName(tile.palette[block])} at Y ${tile.heights[at]}` : ""));
  };
  const showDeath = () => {
    if (!death) return;
    if (death.dimension === dimension) return setMiddle([death.x, death.z]);
    goTo.current = [death.x, death.z];
    setDimension(death.dimension);
  };
  /** Draws what was built or explored since, and finds a new death. */
  const refresh = () => {
    tiles.current.clear();
    setLoaded((n) => n + 1);
    seedWorlds().then((all) => {
      setWorlds(all);
      const same = all.findIndex((w) => w.pack_id === world!.pack_id && w.folder === world!.folder);
      setIndex(Math.max(0, same));
    }, props.onError);
  };
  // Where the death is in the window, when this dimension is its own.
  const grave =
    death?.dimension === dimension ? { left: (death.x - left) / bpp, top: (death.z - top) / bpp } : undefined;
  const closer = (by: number) => setZoom((z) => Math.min(zooms.length - 1, Math.max(0, z + by)));

  /** All that was explored of this dimension, as one picture. */
  async function savePicture() {
    setSaved("");
    setSaving("Saving\u2026");
    try {
      const chunks = await seedExplored([world!.pack_id, world!.folder], dimension);
      if (!chunks.length) return props.onError("Nothing of this dimension has been explored yet.");
      const made = pictureOf(chunks);
      const picture = document.createElement("canvas");
      picture.width = made.width;
      picture.height = made.height;
      const context = picture.getContext("2d")!;
      context.imageSmoothingEnabled = false;
      const size = made.span / made.bpp;
      for (const [i, [x, z]] of made.tiles.entries()) {
        setSaving(`Saving\u2026 ${Math.round((100 * i) / made.tiles.length)}%`);
        const tile = await invoke<Omit<Tile, "picture">>("world_tile", {
          pack: world!.pack_id,
          world: world!.folder,
          dimension,
          step: made.step,
          x,
          z,
        });
        context.drawImage(paint(tile), (x * made.span - made.left) / made.bpp, (z * made.span - made.top) / made.bpp, size, size);
      }
      const blob = await new Promise<Blob | null>((done) => picture.toBlob(done, "image/png"));
      if (!blob) throw "The picture is too large to make.";
      const name = await invoke<string | null>("save_world_picture", { name: `${world!.name} map`, picture: await dataUrl(blob) });
      if (name) setSaved(`Saved as ${name}`);
    } catch (error) {
      props.onError(error);
    } finally {
      setSaving(undefined);
    }
  }

  return (
    <main>
      <ToolHead title="World map" onBack={props.onBack} />
      {worlds && !worlds.length && <p>You have no worlds yet. Play one in a pack first.</p>}
      {world && (
        <>
          <div className="tool-options">
            <select aria-label="World" value={index} onChange={(e) => setIndex(Number(e.target.value))}>
              {worlds!.map((w, i) => (
                <option key={`${w.pack_id}/${w.folder}`} value={i}>
                  {w.pack_name} • {w.name}
                </option>
              ))}
            </select>
            <div className="seed-box">
              {dimensions.map(([each, name]) => (
                <button key={each} aria-pressed={dimension === each} onClick={() => setDimension(each)}>
                  {name}
                </button>
              ))}
            </div>
            <button aria-label="Zoom in" disabled={zoom === 0} onClick={() => closer(-1)}>
              +
            </button>
            <button aria-label="Zoom out" disabled={zoom === zooms.length - 1} onClick={() => closer(1)}>
              −
            </button>
            {death && (
              <button onClick={showDeath}>
                Last death: {death.x}, {death.y}, {death.z} · {dimensions.find(([each]) => each === death.dimension)![1]}
              </button>
            )}
            <button className="quiet" onClick={refresh}>
              Refresh
            </button>
            <button disabled={!!saving} onClick={() => void savePicture()}>
              {saving ?? "Save as picture"}
            </button>
            <span className="seed-hint">{under || saved || "Only places you have been are shown."}</span>
          </div>
          <div
            className="mapbox world-map"
            ref={box}
            onContextMenu={(e) => {
              if (e.target !== canvas.current) return;
              e.preventDefault();
              setSpot(blockAt(e.clientX, e.clientY));
            }}
            onPointerDown={(e) => {
              // Not on what lies on the map, nor with the right button.
              if (e.button !== 0 || e.target !== canvas.current) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              drag.current = { x: e.clientX, y: e.clientY, from: middle };
            }}
            onPointerMove={(e) => {
              const held = drag.current;
              if (held) setMiddle([held.from[0] - (e.clientX - held.x) * bpp, held.from[1] - (e.clientY - held.y) * bpp]);
              else point(e.clientX, e.clientY);
            }}
            onPointerUp={(e) => {
              const held = drag.current;
              drag.current = undefined;
              // A click that didn't drag the map puts away what was open on it.
              if (held && Math.hypot(e.clientX - held.x, e.clientY - held.y) < 4) setSpot(undefined);
            }}
          >
            <canvas ref={canvas} />
            {grave && (
              <div className="marker" style={grave}>
                <span className="died">You died here</span>
              </div>
            )}
            {spot && (
              <>
                <div className="marker" style={{ left: (spot[0] - left) / bpp, top: (spot[1] - top) / bpp }}>
                  <span className="spot" />
                </div>
                <SpotPopup
                  key={spot.join()}
                  at={spot}
                  dimension={dimension}
                  from={you ? [you.x, you.z] : [0, 0]}
                  fromWhat={you ? "you" : "the middle"}
                  onClose={() => setSpot(undefined)}
                  onError={props.onError}
                />
              </>
            )}
          </div>
        </>
      )}
    </main>
  );
}
