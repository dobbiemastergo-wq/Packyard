export const dyes: Record<string, { name: string; colour: string }> = {
  white: { name: "White", colour: "#f9fffe" },
  light_gray: { name: "Light gray", colour: "#9d9d97" },
  gray: { name: "Gray", colour: "#474f52" },
  black: { name: "Black", colour: "#1d1d21" },
  brown: { name: "Brown", colour: "#835432" },
  red: { name: "Red", colour: "#b02e26" },
  orange: { name: "Orange", colour: "#f9801d" },
  yellow: { name: "Yellow", colour: "#fed83d" },
  lime: { name: "Lime", colour: "#80c71f" },
  green: { name: "Green", colour: "#5e7c16" },
  cyan: { name: "Cyan", colour: "#169c9c" },
  light_blue: { name: "Light blue", colour: "#3ab3da" },
  blue: { name: "Blue", colour: "#3c44aa" },
  purple: { name: "Purple", colour: "#8932b8" },
  magenta: { name: "Magenta", colour: "#c74ebd" },
  pink: { name: "Pink", colour: "#f38baa" },
};

const rect = (x: number, y: number, w: number, h: number) => `M${x} ${y}h${w}v${h}h${-w}z`;
const poly = (points: string) => `M${points}z`;

/** The patterns that need no pattern item, drawn on a banner of 20 by 40, seen from the front. */
export const patterns: Record<string, { name: string; path?: string; fade?: "down" | "up" }> = {
  stripe_bottom: { name: "Bottom stripe", path: rect(0, 27, 20, 13) },
  stripe_top: { name: "Top stripe", path: rect(0, 0, 20, 13) },
  stripe_left: { name: "Left stripe", path: rect(0, 0, 7, 40) },
  stripe_right: { name: "Right stripe", path: rect(13, 0, 7, 40) },
  stripe_center: { name: "Middle stripe, upright", path: rect(7, 0, 6, 40) },
  stripe_middle: { name: "Middle stripe, across", path: rect(0, 16, 20, 8) },
  stripe_downright: { name: "Slash from top left", path: poly("0 0 5 0 20 30 20 40 15 40 0 10") },
  stripe_downleft: { name: "Slash from top right", path: poly("20 0 15 0 0 30 0 40 5 40 20 10") },
  small_stripes: { name: "Thin stripes", path: [2, 7, 12, 17].map((x) => rect(x, 0, 2, 40)).join("") },
  cross: { name: "Diagonal cross", path: poly("0 0 4 0 10 14 16 0 20 0 20 6 13 20 20 34 20 40 16 40 10 26 4 40 0 40 0 34 7 20 0 6") },
  straight_cross: { name: "Cross", path: poly("8 0 12 0 12 17 20 17 20 23 12 23 12 40 8 40 8 23 0 23 0 17 8 17") },
  half_vertical: { name: "Left half", path: rect(0, 0, 10, 40) },
  half_vertical_right: { name: "Right half", path: rect(10, 0, 10, 40) },
  half_horizontal: { name: "Top half", path: rect(0, 0, 20, 20) },
  half_horizontal_bottom: { name: "Bottom half", path: rect(0, 20, 20, 20) },
  diagonal_left: { name: "Top left corner half", path: poly("0 0 20 0 0 40") },
  diagonal_right: { name: "Top right corner half", path: poly("0 0 20 0 20 40") },
  diagonal_up_left: { name: "Bottom left corner half", path: poly("0 0 20 40 0 40") },
  diagonal_up_right: { name: "Bottom right corner half", path: poly("20 0 20 40 0 40") },
  square_top_left: { name: "Top left square", path: rect(0, 0, 10, 14) },
  square_top_right: { name: "Top right square", path: rect(10, 0, 10, 14) },
  square_bottom_left: { name: "Bottom left square", path: rect(0, 26, 10, 14) },
  square_bottom_right: { name: "Bottom right square", path: rect(10, 26, 10, 14) },
  triangle_bottom: { name: "Bottom triangle", path: poly("0 40 10 20 20 40") },
  triangle_top: { name: "Top triangle", path: poly("0 0 10 20 20 0") },
  triangles_bottom: { name: "Bottom teeth", path: poly("0 40 0 35 3 40 5 35 8 40 10 35 13 40 15 35 18 40 20 35 20 40") },
  triangles_top: { name: "Top teeth", path: poly("0 0 0 5 3 0 5 5 8 0 10 5 13 0 15 5 18 0 20 5 20 0") },
  circle: { name: "Circle", path: "M4 20a6 6 0 1 0 12 0a6 6 0 1 0 -12 0z" },
  rhombus: { name: "Diamond", path: poly("10 9 17 20 10 31 3 20") },
  border: { name: "Border", path: rect(0, 0, 20, 40) + "M2 2v36h16v-36z" },
  gradient: { name: "Fade from the top", fade: "down" },
  gradient_up: { name: "Fade from the bottom", fade: "up" },
};

export type Layer = { pattern: string; colour: string };

/** As many as the loom puts on one banner. */
export const most = 6;

export const give = (base: string, layers: Layer[]) =>
  `/give @p minecraft:${base}_banner` +
  (layers.length
    ? `[banner_patterns=[${layers.map((l) => `{pattern:"minecraft:${l.pattern}",color:"${l.colour}"}`).join(",")}]]`
    : "");
