import { getCurrentWindow } from "@tauri-apps/api/window";

export type Theme = "dark" | "light" | "system";
type Shown = "dark" | "light";
export type TextSize = "normal" | "large" | "larger";

export const textSizes: { size: TextSize; name: string; scale: number }[] = [
  { size: "normal", name: "Normal", scale: 1 },
  { size: "large", name: "Large", scale: 1.12 },
  { size: "larger", name: "Larger", scale: 1.25 },
];

export interface Look {
  theme: Theme;
  /** What buttons and highlights are coloured with, such as `#ffcf5a`. */
  colour: string;
  /** How large the text is. */
  size: TextSize;
}

export const colours = [
  { name: "Yellow", colour: "#ffcf5a" },
  { name: "Green", colour: "#9bdc6b" },
  { name: "Teal", colour: "#5cd6c0" },
  { name: "Blue", colour: "#7fb9ff" },
  { name: "Purple", colour: "#bda2ff" },
  { name: "Pink", colour: "#f79bdc" },
];

const usual: Look = { theme: "dark", colour: colours[0].colour, size: "normal" };

/** How strongly text has to stand out from what is behind it. */
const READABLE = 4.5;

const channels = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));

function mix(from: string, to: string, part: number) {
  const other = channels(to);
  const mixed = channels(from).map((c, i) => Math.round(c + (other[i] - c) * part));
  return `#${mixed.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}

function brightness(hex: string) {
  const [r, g, b] = channels(hex).map((c) => {
    const part = c / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** From 1 for the same brightness to 21 for black on white. */
export function contrast(a: string, b: string) {
  const [dark, light] = [brightness(a), brightness(b)].sort((x, y) => x - y);
  return (light + 0.05) / (dark + 0.05);
}

/** Text on the accent colour, and the accent colour for lines and text on `backgrounds`. */
export function accentColours(accent: string, backgrounds: string[], shown: Shown) {
  const onAccent =
    [mix(accent, "#000000", 0.85), "#ffffff"].find((c) => contrast(c, accent) >= READABLE) ??
    "#000000";
  const away = shown === "light" ? "#000000" : "#ffffff";
  let mark = accent;
  for (let part = 0.05; part <= 1; part += 0.05) {
    if (backgrounds.every((back) => contrast(mark, back) >= READABLE)) break;
    mark = mix(accent, away, part);
  }
  return { onAccent, mark };
}

export function readLook(saved: string | null): Look & { shown?: Shown } {
  try {
    const look = JSON.parse(saved ?? "{}");
    return {
      theme: ["dark", "light", "system"].includes(look.theme) ? look.theme : usual.theme,
      colour: /^#[0-9a-f]{6}$/i.test(look.colour) ? look.colour : usual.colour,
      size: textSizes.some((t) => t.size === look.size) ? look.size : usual.size,
      shown: look.shown === "light" ? "light" : "dark",
    };
  } catch {
    return usual;
  }
}

const KEY = "look";
export const savedLook = () => readLook(localStorage.getItem(KEY));

function show(look: Look, shown: Shown) {
  const page = document.documentElement;
  page.dataset.theme = shown;
  const colour = (name: string) => getComputedStyle(page).getPropertyValue(name).trim();
  const backgrounds = ["--back", "--surface", "--raised"].map(colour);
  const { onAccent, mark } = accentColours(look.colour, backgrounds, shown);
  page.style.setProperty("--accent", look.colour);
  page.style.setProperty("--on-accent", onAccent);
  page.style.setProperty("--mark", mark);
  const { scale } = textSizes.find((t) => t.size === look.size)!;
  page.style.setProperty("--text-scale", String(scale));
  page.dataset.text = look.size;
  // Remembered, so that the next start has the right colours before Windows is asked.
  localStorage.setItem(KEY, JSON.stringify({ ...look, shown }));
}

/** Gives the window's own title bar the same theme, and finds out what Windows uses. */
async function matchWindow() {
  const window = getCurrentWindow();
  const { theme } = savedLook();
  await window.setTheme(theme === "system" ? null : theme);
  if (theme !== "system") return;
  const windows = await window.theme();
  const now = savedLook();
  if (now.theme === "system") show(now, windows === "light" ? "light" : "dark");
}

export function changeLook(look: Look) {
  const before = savedLook();
  show(look, look.theme === "system" ? (before.shown ?? "dark") : look.theme);
  // Without it only the title bar stays as it was.
  if (look.theme !== before.theme) matchWindow().catch(console.error);
}

/** Shows the saved look, and follows Windows when the player wants that. */
export function startLook() {
  const look = savedLook();
  show(look, look.theme === "system" ? (look.shown ?? "dark") : look.theme);
  matchWindow().catch(console.error);
  getCurrentWindow()
    .onThemeChanged(({ payload }) => {
      const now = savedLook();
      if (now.theme === "system") show(now, payload);
    })
    .catch(console.error);
}
