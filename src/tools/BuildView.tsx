import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { redrawn } from "../motion";
import type { Build } from "./builds";
import { buildMeshes, loadLook, type Look } from "./buildMesh";
import type { Models } from "./models";

/** The build in 3D: drag to turn it, and use the wheel to come closer. */
export function BuildView({ build, layers }: { build: Build; layers: number }) {
  const box = useRef<HTMLDivElement>(null);
  // Kept when the layers change, so that the view doesn't jump.
  const view = useRef({ turn: 0.7, tilt: 0.6, far: 1 });
  const [look, setLook] = useState<{ of: Build; look: Look }>();

  useEffect(() => {
    let old = false;
    const names = [...new Set(build.palette.slice(1))];
    invoke<Models>("block_models", { blocks: names })
      // Without the game, the blocks show in plain colours.
      .catch((): Models => ({ states: {}, models: {}, textures: {} }))
      .then((models) => loadLook(build, models))
      .then((found) => !old && setLook({ of: build, look: found }));
    return () => {
      old = true;
    };
  }, [build]);

  useEffect(() => {
    if (look?.of !== build) return;
    const element = box.current!;
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    } catch {
      element.textContent = "This PC can't draw in 3D.";
      return;
    }
    renderer.setPixelRatio(window.devicePixelRatio);
    // The pictures go to the screen as they are.
    renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    element.append(renderer.domElement);
    redrawn(element);

    const scene = new THREE.Scene();
    const meshes = buildMeshes(build, layers, look.look);
    scene.add(...meshes.all);

    const [wide, high, long] = build.size;
    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 10000);
    const draw = () => {
      const { turn, tilt, far } = view.current;
      const away = Math.hypot(wide, high, long) * 1.6 * far;
      camera.position.set(away * Math.cos(tilt) * Math.sin(turn), away * Math.sin(tilt), away * Math.cos(tilt) * Math.cos(turn));
      camera.lookAt(0, 0, 0);
      renderer.render(scene, camera);
    };
    const observer = new ResizeObserver(() => {
      renderer.setSize(element.clientWidth, element.clientHeight);
      camera.aspect = element.clientWidth / element.clientHeight;
      camera.updateProjectionMatrix();
      draw();
    });
    observer.observe(element);

    const canvas = renderer.domElement;
    let from: [number, number] | undefined;
    canvas.onpointerdown = (e) => {
      from = [e.clientX, e.clientY];
      canvas.setPointerCapture(e.pointerId);
    };
    canvas.onpointermove = (e) => {
      if (!from) return;
      view.current.turn -= (e.clientX - from[0]) / 120;
      view.current.tilt = Math.min(1.5, Math.max(-1.5, view.current.tilt + (e.clientY - from[1]) / 120));
      from = [e.clientX, e.clientY];
      draw();
    };
    canvas.onpointerup = () => (from = undefined);
    // Added like this, the page doesn't scroll along.
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      view.current.far = Math.min(3, Math.max(0.2, view.current.far * (e.deltaY > 0 ? 1.15 : 1 / 1.15)));
      draw();
    };
    canvas.addEventListener("wheel", wheel, { passive: false });

    return () => {
      observer.disconnect();
      meshes.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      canvas.remove();
    };
  }, [build, layers, look]);

  return <div className="build-view" ref={box} />;
}
