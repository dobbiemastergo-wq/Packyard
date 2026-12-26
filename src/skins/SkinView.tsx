import { useEffect, useRef, useState } from "react";
import type { Arms, Skin } from "./api";
import { partNames } from "./layout";
import type { Pixels } from "./pixels";
import { decode } from "./png";
import { SkinScene } from "./scene";

const everything = { parts: new Set(partNames), outer: true, grid: null };

/** A skin's pixels, once they are read. Keeps the old ones until then. */
export function usePixels(skin: Skin | undefined, onError: (error: unknown) => void) {
  const [read, setRead] = useState<{ pixels: Pixels; arms: Arms; id: string } | null>(null);
  useEffect(() => {
    if (!skin) return;
    let current = true;
    decode(skin).then((pixels) => {
      if (current) setRead({ pixels, arms: skin.arms, id: skin.id });
    }, onError);
    return () => {
      current = false;
    };
  }, [skin, onError]);
  return read;
}

/** Puts a scene in an element, and keeps it the same size. */
export function fill(host: HTMLElement, scene: SkinScene, onChange: () => void) {
  host.append(scene.canvas);
  const observer = new ResizeObserver(([entry]) => {
    const { width, height } = entry.contentRect;
    if (!width || !height) return;
    scene.setSize(width, height, devicePixelRatio);
    onChange();
  });
  observer.observe(host);
  return () => observer.disconnect();
}

/** A walking player that can be turned with the mouse or the arrow keys. */
export function SkinView(props: { pixels: Pixels; arms: Arms; cape?: Pixels | null }) {
  const { pixels, arms, cape = null } = props;
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<SkinScene>(null);

  useEffect(() => {
    const view = new SkinScene();
    scene.current = view;
    const still = matchMedia("(prefers-reduced-motion: reduce)");
    const stopFollowing = fill(host.current!, view, () => view.render());
    let frame = requestAnimationFrame(function draw(time) {
      view.pose(still.matches ? 0 : Math.sin(time / 320));
      view.render();
      frame = requestAnimationFrame(draw);
    });
    return () => {
      cancelAnimationFrame(frame);
      stopFollowing();
      view.dispose();
    };
  }, []);

  useEffect(() => {
    scene.current?.setSkin(pixels, arms);
    scene.current?.setVisible(everything);
  }, [pixels, arms]);

  // A cape is on the back, so turn around to show it.
  const worn = cape !== null;
  useEffect(() => {
    if (worn) scene.current?.face(Math.PI + 0.5);
  }, [worn]);
  useEffect(() => scene.current?.setCape(cape), [cape]);

  return (
    <div
      ref={host}
      className="skin-view"
      tabIndex={0}
      role="img"
      aria-label="3D preview. Drag or use the arrow keys to turn it."
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => {
        if (e.buttons) scene.current?.rotate(e.movementX, e.movementY);
      }}
      onKeyDown={(e) => {
        const turn = { ArrowLeft: [-15, 0], ArrowRight: [15, 0], ArrowUp: [0, -15], ArrowDown: [0, 15] }[e.key];
        if (!turn) return;
        e.preventDefault();
        scene.current?.rotate(turn[0], turn[1]);
      }}
    />
  );
}

/** One scene draws every small picture, because browsers allow only a few. */
let stills: SkinScene | undefined;

/** For when no page shows them any more. A next one makes a new scene. */
export function forgetStills() {
  stills?.dispose();
  stills = undefined;
}

function drawStill(target: HTMLCanvasElement, pixels: Pixels, arms: Arms) {
  const { width, height } = target;
  stills ??= new SkinScene();
  stills.setSize(width, height, 1);
  stills.setSkin(pixels, arms);
  stills.setVisible(everything);
  stills.render();
  const context = target.getContext("2d")!;
  context.clearRect(0, 0, width, height);
  // This has to happen right after drawing, before the browser clears the scene.
  context.drawImage(stills.canvas, 0, 0, width, height);
}

export function SkinPicture({ skin, onError }: { skin: Skin; onError: (e: unknown) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const read = usePixels(skin, onError);
  useEffect(() => {
    if (read) drawStill(canvas.current!, read.pixels, read.arms);
  }, [read]);
  return <canvas ref={canvas} className="skin-picture" width={240} height={320} aria-hidden />;
}
