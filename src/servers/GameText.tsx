import { useEffect, useRef } from "react";
import type { GameFont, Letter } from "./gameFont";
import type { Run } from "./motd";

/** One pixel of the game is this many on the page. */
const SIZE = 2;
const LINE = 10;
const OTHER = "9px Consolas, monospace";

let measure: CanvasRenderingContext2D | null | undefined;

/** How far the next letter is, in the game's pixels. */
export function widthOf(font: GameFont) {
  return (char: string, bold: boolean) => {
    const letter = font.letters.get(char);
    if (char === " ") return bold ? 5 : 4;
    if (letter) return letter.advance + (bold ? 1 : 0);
    // A letter that the game draws from another font.
    measure ??= document.createElement("canvas").getContext("2d");
    if (measure) measure.font = OTHER;
    return Math.ceil(measure?.measureText(char).width ?? 6) + (bold ? 1 : 0);
  };
}

const darker = (color: string) =>
  `#${[1, 3, 5].map((at) => (parseInt(color.slice(at, at + 2), 16) >> 2).toString(16).padStart(2, "0")).join("")}`;

/** Letters of one color, cut out once for each picture. */
const tinted = new WeakMap<HTMLImageElement, Map<string, HTMLCanvasElement>>();

function inColor(picture: HTMLImageElement, color: string) {
  let colors = tinted.get(picture);
  if (!colors) tinted.set(picture, (colors = new Map()));
  let found = colors.get(color);
  if (!found) {
    found = document.createElement("canvas");
    found.width = picture.width;
    found.height = picture.height;
    const context = found.getContext("2d")!;
    context.drawImage(picture, 0, 0);
    context.globalCompositeOperation = "source-in";
    context.fillStyle = color;
    context.fillRect(0, 0, found.width, found.height);
    // Servers can use any color, so this can't be kept for all of them.
    if (colors.size < 64) colors.set(color, found);
  }
  return found;
}

/** Another letter of the same width, for text that keeps changing. */
function scrambled(font: GameFont, letter: Letter, alike: Map<number, Letter[]>) {
  if (!alike.size) {
    for (const [char, other] of font.letters) {
      if (char > "~") continue;
      alike.set(other.advance, [...(alike.get(other.advance) ?? []), other]);
    }
  }
  const all = alike.get(letter.advance) ?? [letter];
  return all[Math.floor(Math.random() * all.length)];
}

function paint(
  canvas: HTMLCanvasElement,
  font: GameFont,
  rows: Run[][],
  plain: string,
  scale: number,
  alike: Map<number, Letter[]>,
) {
  const context = canvas.getContext("2d");
  if (!context) return;
  const width = widthOf(font);
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, canvas.width, canvas.height);
  context.imageSmoothingEnabled = false;
  rows.forEach((row, index) => {
    let x = 0;
    const base = index * LINE + 7;
    for (const run of row) {
      const color = run.color ?? plain;
      for (const char of run.text) {
        const advance = width(char, !!run.bold);
        const found = font.letters.get(char);
        const letter = found && run.obfuscated ? scrambled(font, found, alike) : found;
        // The shadow first, one pixel down and to the side.
        for (const [shift, ink] of [[1, darker(color)], [0, color]] as const) {
          context.setTransform(scale, 0, 0, scale, 0, 0);
          context.translate(x + shift, base + shift);
          if (run.italic) context.transform(1, 0, -0.2, 1, 0, 0);
          context.fillStyle = ink;
          for (let twice = 0; twice <= (run.bold ? 1 : 0); twice++) {
            if (letter) {
              context.drawImage(
                inColor(letter.picture, ink),
                ...letter.cut,
                twice, -letter.ascent, letter.width, letter.height,
              );
            } else if (char !== " ") {
              context.font = OTHER;
              context.fillText(char, twice, 0);
            }
          }
          context.setTransform(scale, 0, 0, scale, 0, 0);
          if (run.strikethrough) context.fillRect(x + shift, base - 3 + shift, advance, 1);
          if (run.underlined) context.fillRect(x + shift, base + 1 + shift, advance, 1);
        }
        x += advance;
      }
    }
  });
}

const still = () => !window.matchMedia?.("(prefers-reduced-motion: no-preference)").matches;

/** Lines of colored text, in the game's letters when they are there. */
export function GameText(props: {
  font: GameFont | null;
  rows: Run[][];
  /** The color of letters that have none of their own. */
  color: string;
  label?: string;
}) {
  const { font, rows, color } = props;
  const canvas = useRef<HTMLCanvasElement>(null);
  const label = props.label ?? rows.map((row) => row.map((run) => run.text).join("")).join("\n");
  const wide = font
    ? Math.max(1, ...rows.map((row) => {
        const width = widthOf(font);
        return row.reduce(
          (sum, run) => sum + [...run.text].reduce((more, char) => more + width(char, !!run.bold), 0),
          0,
        );
      })) + 1
    : 0;
  const high = rows.length * LINE;
  // A whole number of the screen's pixels for each of the game's, or the letters blur.
  const ratio = window.devicePixelRatio || 1;
  const scale = Math.max(1, Math.round(SIZE * ratio));

  useEffect(() => {
    const element = canvas.current;
    if (!element || !font) return;
    const alike = new Map<number, Letter[]>();
    const draw = () => paint(element, font, rows, color, scale, alike);
    draw();
    if (still() || !rows.some((row) => row.some((run) => run.obfuscated))) return;
    const timer = window.setInterval(() => document.hidden || draw(), 80);
    return () => window.clearInterval(timer);
  });

  if (!font) {
    return (
      <span className="game-text">
        {rows.map((row, index) => (
          <span key={index}>
            {row.map((run, i) => (
              <span
                key={i}
                style={{
                  color: run.color ?? color,
                  fontWeight: run.bold ? 700 : undefined,
                  fontStyle: run.italic ? "italic" : undefined,
                  textDecoration: [run.underlined && "underline", run.strikethrough && "line-through"]
                    .filter(Boolean)
                    .join(" "),
                }}
              >
                {run.text}
              </span>
            ))}
          </span>
        ))}
      </span>
    );
  }
  return (
    <canvas
      ref={canvas}
      className="game-text"
      role="img"
      aria-label={label}
      width={wide * scale}
      height={high * scale}
      style={{ width: (wide * scale) / ratio }}
    />
  );
}
