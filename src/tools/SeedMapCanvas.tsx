import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Own, Place, Point, View } from "./api";
import { CELLS, paint, Tiles } from "./tiles";
import { scaleFor } from "./words";

export interface Camera {
  x: number;
  z: number;
  /** Blocks in one pixel. */
  zoom: number;
}

export const CLOSEST = 0.5;
export const FURTHEST = 128;

export interface Size {
  width: number;
  height: number;
}

interface Props {
  view: View;
  /** A world of the player's, which shows as it really is where it was explored. */
  world: Own;
  /** Its chunks, to draw a line around. */
  explored: Point[];
  camera: Camera;
  onCamera: (camera: Camera) => void;
  onSize: (size: Size) => void;
  /** The colour of each biome by its number. */
  colours: string[];
  /** Grey out all other biomes. */
  only: number | null;
  slime: Point[];
  /** The points of a planned trip, to draw a line through. */
  route?: Point[];
  markers: { key: string; at: Point; place?: Place; content: ReactNode }[];
  /** The block and biome under the mouse. */
  onPoint: (at: Point, biome: number | undefined) => void;
  /** A point that was right-clicked. */
  onPick: (at: Point) => void;
  /** A click on the map, beside anything open on it. */
  onAway: () => void;
  children: ReactNode;
}

/**
 * The line around the chunks, as straight pieces: where each starts, whether it lies flat, and
 * how many chunks long it is. In one piece per side, so that the dashes run on past a chunk.
 */
export function edgesOf(chunks: Point[]): [Point, boolean, number][] {
  const has = new Set(chunks.map(([x, z]) => `${x} ${z}`));
  const flat: Point[] = [];
  const upright: Point[] = [];
  for (const [x, z] of chunks) {
    if (!has.has(`${x} ${z - 1}`)) flat.push([x, z]);
    if (!has.has(`${x} ${z + 1}`)) flat.push([x, z + 1]);
    if (!has.has(`${x - 1} ${z}`)) upright.push([x, z]);
    if (!has.has(`${x + 1} ${z}`)) upright.push([x + 1, z]);
  }
  const edges: [Point, boolean, number][] = [];
  const join = (sides: Point[], lies: boolean) => {
    const along = lies ? 0 : 1;
    const across = 1 - along;
    sides.sort((a, b) => a[across] - b[across] || a[along] - b[along]);
    let last: [Point, boolean, number] | undefined;
    for (const side of sides) {
      if (last && side[across] === last[0][across] && side[along] === last[0][along] + last[2]) last[2]++;
      else edges.push((last = [side, lies, 1]));
    }
  };
  join(flat, true);
  join(upright, false);
  return edges;
}

/** The map itself: drag to move it, and use the wheel to zoom. */
export function SeedMapCanvas(props: Props) {
  const { view, world, explored, camera, colours, only, slime } = props;
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState<Size>({ width: 0, height: 0 });
  const [drawn, setDrawn] = useState(0);
  const tiles = useMemo(() => new Tiles(() => setDrawn((n) => n + 1)), []);
  const drag = useRef<{ x: number; y: number; camera: Camera }>(undefined);
  const scale = scaleFor(camera.zoom);
  const span = CELLS * scale;

  const toScreen = ([x, z]: Point): Point => [
    size.width / 2 + (x - camera.x) / camera.zoom,
    size.height / 2 + (z - camera.z) / camera.zoom,
  ];
  const toWorld = (px: number, py: number): Point => [
    Math.floor(camera.x + (px - size.width / 2) * camera.zoom),
    Math.floor(camera.z + (py - size.height / 2) * camera.zoom),
  ];

  useLayoutEffect(() => {
    const element = box.current!;
    const observer = new ResizeObserver(() => {
      const now = { width: element.clientWidth, height: element.clientHeight };
      setSize(now);
      props.onSize(now);
    });
    observer.observe(element);
    return () => observer.disconnect();
    // Only once, as `onSize` only stores what it gets.
    // eslint-disable-next-line
  }, []);

  const edges = useMemo(() => edgesOf(explored), [explored]);

  /** The tiles on screen, the ones in the middle first. */
  const visible = () => {
    const [left, top] = toWorld(0, 0);
    const [right, bottom] = toWorld(size.width, size.height);
    const all: Point[] = [];
    for (let z = Math.floor(top / span); z <= Math.floor(bottom / span); z++)
      for (let x = Math.floor(left / span); x <= Math.floor(right / span); x++) all.push([x, z]);
    const far = ([x, z]: Point) => Math.hypot((x + 0.5) * span - camera.x, (z + 0.5) * span - camera.z);
    return all.sort((a, b) => far(a) - far(b));
  };

  // Another world or dimension is another map.
  useEffect(() => {
    if (size.width) tiles.want(view, world, scale, visible());
  });

  useLayoutEffect(() => {
    const context = canvas.current!.getContext("2d")!;
    const ratio = window.devicePixelRatio || 1;
    canvas.current!.width = size.width * ratio;
    canvas.current!.height = size.height * ratio;
    context.scale(ratio, ratio);
    context.imageSmoothingEnabled = false;
    for (const [x, z] of visible()) {
      const tile = tiles.get(view, world, scale, x, z);
      if (!tile) continue;
      const [left, top] = toScreen([x * span, z * span]);
      const [right, bottom] = toScreen([(x + 1) * span, (z + 1) * span]);
      // Rounded, so that no lines show between tiles.
      context.drawImage(
        paint(tile, colours, only),
        Math.floor(left),
        Math.floor(top),
        Math.ceil(right) - Math.floor(left),
        Math.ceil(bottom) - Math.floor(top),
      );
    }
    context.fillStyle = "rgb(90 200 80 / 0.4)";
    context.strokeStyle = "rgb(20 80 20 / 0.9)";
    for (const [x, z] of slime) {
      const [left, top] = toScreen([x * 16, z * 16]);
      const side = 16 / camera.zoom;
      context.fillRect(left, top, side, side);
      context.strokeRect(left, top, side, side);
    }
    drawEdge(context);
    drawRoute(context);
  }, [view, camera, size, colours, only, slime, explored, drawn, props.route?.join()]);

  /** A line with a dark edge, so that it shows on any biome. */
  function drawRoute(context: CanvasRenderingContext2D) {
    if (!props.route) return;
    context.beginPath();
    for (const point of props.route) context.lineTo(...toScreen(point));
    context.lineJoin = "round";
    for (const [width, colour] of [[6, "black"], [3, "white"]] as const) {
      context.lineWidth = width;
      context.strokeStyle = colour;
      context.stroke();
    }
  }

  /** A dashed line where the chunks of the world end. */
  function drawEdge(context: CanvasRenderingContext2D) {
    const side = 16 / camera.zoom;
    context.beginPath();
    for (const [[x, z], flat, long] of edges) {
      const [left, top] = toScreen([x * 16, z * 16]);
      const right = left + (flat ? long * side : 0);
      const bottom = top + (flat ? 0 : long * side);
      if (right < 0 || bottom < 0 || left > size.width || top > size.height) continue;
      context.moveTo(left, top);
      context.lineTo(right, bottom);
    }
    context.setLineDash([6, 4]);
    context.lineWidth = 1.5;
    context.strokeStyle = "white";
    context.stroke();
    context.setLineDash([]);
  }

  function zoom(by: number, px: number, py: number) {
    const to = Math.min(Math.max(camera.zoom * by, CLOSEST), FURTHEST);
    // What is under the mouse stays there.
    const change = camera.zoom - to;
    props.onCamera({
      zoom: to,
      x: camera.x + (px - size.width / 2) * change,
      z: camera.z + (py - size.height / 2) * change,
    });
  }

  const zoomNow = useRef(zoom);
  zoomNow.current = zoom;
  useEffect(() => {
    const element = box.current!;
    const wheel = (e: WheelEvent) => {
      // Not while scrolling in something that lies on the map.
      if (e.target !== canvas.current) return;
      e.preventDefault();
      const { left, top } = element.getBoundingClientRect();
      zoomNow.current(e.deltaY > 0 ? 1.25 : 0.8, e.clientX - left, e.clientY - top);
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, []);

  function point(px: number, py: number) {
    const [x, z] = toWorld(px, py);
    const tile = tiles.get(view, world, scale, Math.floor(x / span), Math.floor(z / span));
    const cell = (at: number) => Math.floor((at - Math.floor(at / span) * span) / scale);
    props.onPoint([x, z], tile?.ids[cell(z) * CELLS + cell(x)]);
  }

  return (
    <div className="mapbox" ref={box}>
      <canvas
        ref={canvas}
        tabIndex={0}
        aria-label="Map. Move with the arrow keys, zoom with plus and minus."
        onContextMenu={(e) => {
          e.preventDefault();
          props.onPick(toWorld(e.nativeEvent.offsetX, e.nativeEvent.offsetY));
        }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, y: e.clientY, camera };
        }}
        onPointerUp={(e) => {
          const from = drag.current;
          drag.current = undefined;
          // A click that didn't drag the map puts away what was open on it.
          if (from && Math.hypot(e.clientX - from.x, e.clientY - from.y) < 4) props.onAway();
        }}
        onPointerMove={(e) => {
          const from = drag.current;
          if (from) {
            props.onCamera({
              zoom: from.camera.zoom,
              x: from.camera.x - (e.clientX - from.x) * from.camera.zoom,
              z: from.camera.z - (e.clientY - from.y) * from.camera.zoom,
            });
          } else {
            point(e.nativeEvent.offsetX, e.nativeEvent.offsetY);
          }
        }}
        onKeyDown={(e) => {
          const step = 80 * camera.zoom;
          const moves: Record<string, Point> = {
            ArrowLeft: [-step, 0],
            ArrowRight: [step, 0],
            ArrowUp: [0, -step],
            ArrowDown: [0, step],
          };
          const move = moves[e.key];
          if (move) props.onCamera({ ...camera, x: camera.x + move[0], z: camera.z + move[1] });
          else if (e.key === "+" || e.key === "=") zoom(0.8, size.width / 2, size.height / 2);
          else if (e.key === "-") zoom(1.25, size.width / 2, size.height / 2);
          else return;
          e.preventDefault();
        }}
      />
      {props.markers.map((marker) => {
        const [left, top] = toScreen(marker.at);
        const inside = left > -20 && top > -20 && left < size.width + 20 && top < size.height + 20;
        return (
          inside && (
            <div key={marker.key} className="marker" style={{ left, top }}>
              {marker.content}
            </div>
          )
        );
      })}
      {props.children}
    </div>
  );
}
