import {
  BufferGeometry,
  Color,
  DataTexture,
  DoubleSide,
  Float32BufferAttribute,
  Group,
  LineBasicMaterial,
  LineLoop,
  LineSegments,
  Mesh,
  MeshBasicMaterial,
  PerspectiveCamera,
  Raycaster,
  Scene,
  SRGBColorSpace,
  Vector2,
  WebGLRenderer,
} from "three";
import type { Arms } from "./api";
import {
  type Face,
  type FaceName,
  type Layer,
  faces as boxFaces,
  layout,
  type Part,
  type PartName,
  pointOn,
  SIZE,
  type Spot,
  spotsOf,
  type Vec,
} from "./layout";
import type { Pixels } from "./pixels";

/** How much of its light each side gets, so that the shape stays readable. */
const light: Record<FaceName, number> = {
  top: 1,
  front: 0.96,
  back: 0.96,
  right: 0.8,
  left: 0.8,
  bottom: 0.62,
};
/** The height each part turns around when the player walks. */
const joints: Record<PartName, number> = {
  head: 24,
  body: 24,
  rightArm: 22,
  leftArm: 22,
  rightLeg: 12,
  leftLeg: 12,
};
const FARTHEST = 78;
const NEAREST = 18;

interface Piece {
  part: Part;
  mesh: Mesh<BufferGeometry, MeshBasicMaterial>;
  grid: LineSegments<BufferGeometry, LineBasicMaterial>;
}

export interface Visible {
  parts: ReadonlySet<PartName>;
  outer: boolean;
  /** The layer to draw pixel lines on. */
  grid: Layer | null;
}

/** One of the colours in styles.css. */
export const themeColour = (name: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/**
 * Draws a player with a skin, and finds which pixel is under the mouse. It
 * brings its own canvas, because a canvas can't be drawn on again after `dispose`.
 */
export class SkinScene {
  readonly canvas = document.createElement("canvas");
  private renderer = new WebGLRenderer({ canvas: this.canvas, alpha: true });
  private scene = new Scene();
  private camera = new PerspectiveCamera(30, 1, 1, 200);
  private player = new Group();
  private limbs = new Map<PartName, Group>();
  private pieces: Piece[] = [];
  private texture = new DataTexture(new Uint8Array(SIZE * SIZE * 4), SIZE, SIZE);
  private base = new MeshBasicMaterial({ map: this.texture, vertexColors: true });
  private outer = new MeshBasicMaterial({
    map: this.texture,
    vertexColors: true,
    side: DoubleSide,
    transparent: true,
    alphaTest: 0.01,
  });
  private lines = new LineBasicMaterial({ color: 0x000000, transparent: true, opacity: 0.4 });
  private outline = new LineLoop(
    new BufferGeometry(),
    new LineBasicMaterial({ color: new Color(themeColour("--mark")), depthTest: false }),
  );
  private raycaster = new Raycaster();
  private arms: Arms | null = null;
  private capeTexture = new DataTexture(new Uint8Array(SIZE * SIZE * 4), SIZE, SIZE);
  private cape: Mesh<BufferGeometry, MeshBasicMaterial> | null = null;

  private yaw = 0.5;
  private pitch = 0.12;
  private distance = FARTHEST;
  private pan = new Vector2();

  constructor() {
    this.texture.colorSpace = SRGBColorSpace;
    this.capeTexture.colorSpace = SRGBColorSpace;
    this.outline.renderOrder = 1;
    this.scene.add(this.player);
  }

  setSkin(pixels: Pixels, arms: Arms) {
    if (arms !== this.arms) {
      this.arms = arms;
      this.clear();
      for (const part of layout(arms)) this.add(part);
      if (this.cape) this.player.add(this.cape);
    }
    (this.texture.image.data as Uint8Array).set(pixels);
    this.texture.needsUpdate = true;
  }

  /** Hangs a cape on the player's back, or takes it off. */
  setCape(pixels: Pixels | null) {
    if (pixels && !this.cape) {
      const part: Part = {
        name: "body",
        layer: "base",
        size: [10, 16, 1],
        centre: [0, 0, 0],
        faces: boxFaces([0, 0], [10, 16, 1]),
      };
      const material = new MeshBasicMaterial({ map: this.capeTexture, vertexColors: true });
      this.cape = new Mesh(boxGeometry(part), material);
      // Its outside faces backwards, and it hangs a little away from the legs.
      // Turned around first, then tipped, so that the bottom swings backwards.
      this.cape.rotation.set(-0.15, Math.PI, 0, "YXZ");
      this.cape.position.set(0, 16.2, -3.8);
      this.player.add(this.cape);
    }
    if (this.cape) this.cape.visible = pixels !== null;
    if (pixels) {
      (this.capeTexture.image.data as Uint8Array).set(pixels);
      this.capeTexture.needsUpdate = true;
    }
  }

  setVisible({ parts, outer, grid }: Visible) {
    for (const { part, mesh, grid: lines } of this.pieces) {
      mesh.visible = parts.has(part.name) && (part.layer === "base" || outer);
      lines.visible = part.layer === grid;
    }
  }

  /**
   * Draws at twice the size and lets the browser shrink it. WebGL's own edge
   * smoothing would pick up colours from outside a face's part of the image.
   */
  setSize(width: number, height: number, density: number) {
    this.renderer.setPixelRatio(density * 2);
    this.renderer.setSize(width, height, false);
    this.camera.aspect = width / height;
  }

  /** Swings the arms and legs. `swing` goes from -1 to 1; 0 stands still. */
  pose(swing: number) {
    const turn = (name: PartName, angle: number) => {
      const limb = this.limbs.get(name);
      if (limb) limb.rotation.x = angle;
    };
    turn("rightArm", swing * 0.5);
    turn("leftArm", -swing * 0.5);
    turn("rightLeg", -swing * 0.5);
    turn("leftLeg", swing * 0.5);
  }

  /** Turns the player to an exact angle: 0 faces the camera. */
  face(yaw: number) {
    this.yaw = yaw;
  }

  rotate(across: number, down: number) {
    this.yaw += across * 0.01;
    this.pitch = Math.min(1.5, Math.max(-1.5, this.pitch + down * 0.01));
  }

  /** Zooms by a factor while keeping the point under the mouse in place. */
  zoom(factor: number, clientX: number, clientY: number) {
    const before = this.distance;
    this.distance = Math.min(FARTHEST, Math.max(NEAREST, before * factor));
    const mouse = this.toScreen(clientX, clientY);
    const half = Math.tan((this.camera.fov * Math.PI) / 360) * (before - this.distance);
    this.pan.x += mouse.x * half * this.camera.aspect;
    this.pan.y += mouse.y * half;
    // Fully zoomed out, the player is always back in the middle.
    const room = (FARTHEST - this.distance) / (FARTHEST - NEAREST);
    this.pan.x = Math.min(10 * room, Math.max(-10 * room, this.pan.x));
    this.pan.y = Math.min(17 * room, Math.max(-17 * room, this.pan.y));
  }

  render() {
    this.place();
    this.renderer.render(this.scene, this.camera);
  }

  /** The pixel of a layer at a place on the screen. */
  pick(clientX: number, clientY: number, layer: Layer): Spot | undefined {
    this.place();
    this.scene.updateMatrixWorld();
    this.camera.updateMatrixWorld();
    this.raycaster.setFromCamera(this.toScreen(clientX, clientY), this.camera);
    const meshes = this.pieces.filter((p) => p.mesh.visible && p.part.layer === layer);
    const hit = this.raycaster.intersectObjects(
      meshes.map((p) => p.mesh),
      false,
    )[0];
    if (!hit?.uv || !this.arms) return undefined;
    const x = Math.floor(hit.uv.x * SIZE);
    const y = Math.floor(hit.uv.y * SIZE);
    return spotsOf(this.arms)[y * SIZE + x];
  }

  /** Marks the pixel under the mouse. */
  mark(spot: Spot | undefined) {
    this.outline.removeFromParent();
    const piece = spot && this.pieces.find((p) => p.part === spot.part);
    if (!piece) return;
    const { face, column, row } = spot;
    const corners = [
      pointOn(face, column, row),
      pointOn(face, column + 1, row),
      pointOn(face, column + 1, row + 1),
      pointOn(face, column, row + 1),
    ];
    this.outline.geometry.dispose();
    this.outline.geometry = lineGeometry(corners);
    piece.mesh.add(this.outline);
  }

  dispose() {
    this.canvas.remove();
    this.clear();
    this.cape?.geometry.dispose();
    this.cape?.material.dispose();
    this.capeTexture.dispose();
    this.outline.geometry.dispose();
    for (const item of [this.texture, this.base, this.outer, this.lines, this.outline.material]) {
      item.dispose();
    }
    this.renderer.dispose();
    // Browsers only allow a few of these at once, so don't wait for the clean-up.
    this.renderer.forceContextLoss();
  }

  private place() {
    this.player.rotation.y = this.yaw;
    const { pitch, distance, pan, camera } = this;
    camera.position.set(0, 16 + Math.sin(pitch) * distance, Math.cos(pitch) * distance);
    camera.lookAt(0, 16, 0);
    camera.translateX(pan.x);
    camera.translateY(pan.y);
    camera.updateProjectionMatrix();
  }

  private toScreen(clientX: number, clientY: number) {
    const area = this.canvas.getBoundingClientRect();
    return new Vector2(
      ((clientX - area.left) / area.width) * 2 - 1,
      1 - ((clientY - area.top) / area.height) * 2,
    );
  }

  private clear() {
    this.outline.removeFromParent();
    for (const { mesh, grid } of this.pieces) {
      mesh.geometry.dispose();
      grid.geometry.dispose();
    }
    this.pieces = [];
    this.limbs.clear();
    this.player.clear();
  }

  private add(part: Part) {
    let limb = this.limbs.get(part.name);
    const [x, y, z] = part.centre;
    if (!limb) {
      limb = new Group();
      limb.position.set(x, joints[part.name], z);
      this.limbs.set(part.name, limb);
      this.player.add(limb);
    }
    const mesh = new Mesh(boxGeometry(part), part.layer === "base" ? this.base : this.outer);
    mesh.position.y = y - joints[part.name];
    if (part.layer === "outer") {
      const gap = part.name === "head" ? 1 : 0.5;
      mesh.scale.set(...(part.size.map((s) => (s + gap) / s) as [number, number, number]));
    }
    const grid = new LineSegments(gridGeometry(part), this.lines);
    grid.scale.setScalar(1.003);
    grid.visible = false;
    mesh.add(grid);
    limb.add(mesh);
    this.pieces.push({ part, mesh, grid });
  }
}

const lineGeometry = (points: Vec[]) =>
  new BufferGeometry().setAttribute("position", new Float32BufferAttribute(points.flat(), 3));

/** The two triangles of each face, facing outwards. */
export function boxGeometry(part: Part) {
  const positions: Vec[] = [];
  const places: [number, number][] = [];
  const colours: number[] = [];
  const triangles: number[] = [];
  for (const face of part.faces) {
    const start = positions.length;
    for (const [column, row] of [
      [0, 0],
      [face.w, 0],
      [0, face.h],
      [face.w, face.h],
    ]) {
      positions.push(pointOn(face, column, row));
      places.push([(face.x + column) / SIZE, (face.y + row) / SIZE]);
      colours.push(light[face.name], light[face.name], light[face.name]);
    }
    const order = facesOut(face) ? [0, 1, 2, 2, 1, 3] : [0, 2, 1, 1, 2, 3];
    triangles.push(...order.map((i) => start + i));
  }
  const geometry = lineGeometry(positions);
  geometry.setAttribute("uv", new Float32BufferAttribute(places.flat(), 2));
  geometry.setAttribute("color", new Float32BufferAttribute(colours, 3));
  geometry.setIndex(triangles);
  return geometry;
}

/** Whether going across and then down is anticlockwise when seen from outside. */
const facesOut = (face: Face) => face.name === "bottom";

function gridGeometry(part: Part) {
  const points: Vec[] = [];
  for (const face of part.faces) {
    for (let column = 0; column <= face.w; column++) {
      points.push(pointOn(face, column, 0), pointOn(face, column, face.h));
    }
    for (let row = 0; row <= face.h; row++) {
      points.push(pointOn(face, 0, row), pointOn(face, face.w, row));
    }
  }
  return lineGeometry(points);
}
