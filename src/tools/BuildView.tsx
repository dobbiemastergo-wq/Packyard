import { useEffect, useRef } from "react";
import * as THREE from "three";
import { blockColour } from "./blockColours";
import { visible, type Build } from "./builds";

/** The build in 3D: drag to turn it, and use the wheel to come closer. */
export function BuildView({ build, layers }: { build: Build; layers: number }) {
  const box = useRef<HTMLDivElement>(null);
  // Kept when the layers change, so that the view doesn't jump.
  const look = useRef({ turn: 0.7, tilt: 0.6, far: 1 });

  useEffect(() => {
    const element = box.current!;
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    } catch {
      element.textContent = "This PC can't draw in 3D.";
      return;
    }
    renderer.setPixelRatio(window.devicePixelRatio);
    element.append(renderer.domElement);

    const scene = new THREE.Scene();
    scene.add(new THREE.AmbientLight(0xffffff, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(0.5, 1, 0.3);
    scene.add(sun);
    const blocks = visible(build, layers);
    const cube = new THREE.BoxGeometry(1, 1, 1);
    const material = new THREE.MeshLambertMaterial();
    const mesh = new THREE.InstancedMesh(cube, material, blocks.length);
    const [wide, high, long] = build.size;
    const place = new THREE.Matrix4();
    const colour = new THREE.Color();
    blocks.forEach(([x, y, z, block], i) => {
      mesh.setMatrixAt(i, place.makeTranslation(x - wide / 2 + 0.5, y - high / 2 + 0.5, z - long / 2 + 0.5));
      mesh.setColorAt(i, colour.set(blockColour(build.palette[block])));
    });
    scene.add(mesh);

    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 10000);
    const draw = () => {
      const { turn, tilt, far } = look.current;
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
      look.current.turn -= (e.clientX - from[0]) / 120;
      look.current.tilt = Math.min(1.5, Math.max(-1.5, look.current.tilt + (e.clientY - from[1]) / 120));
      from = [e.clientX, e.clientY];
      draw();
    };
    canvas.onpointerup = () => (from = undefined);
    canvas.onwheel = (e) => {
      look.current.far = Math.min(3, Math.max(0.2, look.current.far * (e.deltaY > 0 ? 1.15 : 1 / 1.15)));
      draw();
    };

    return () => {
      observer.disconnect();
      mesh.dispose();
      cube.dispose();
      material.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      canvas.remove();
    };
  }, [build, layers]);

  return <div className="build-view" ref={box} />;
}
