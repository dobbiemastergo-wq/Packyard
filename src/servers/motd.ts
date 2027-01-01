// A server writes its message of the day with codes after "§", or as the game's
// own kind of colored text. Both become runs of letters that look the same.

export interface Style {
  /** Such as `#55ff55`. Nothing for the color of the text around it. */
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underlined?: boolean;
  strikethrough?: boolean;
  /** Letters that keep changing. */
  obfuscated?: boolean;
}

export type Run = Style & { text: string };

const CODES: Record<string, string> = {
  0: "#000000", 1: "#0000aa", 2: "#00aa00", 3: "#00aaaa",
  4: "#aa0000", 5: "#aa00aa", 6: "#ffaa00", 7: "#aaaaaa",
  8: "#555555", 9: "#5555ff", a: "#55ff55", b: "#55ffff",
  c: "#ff5555", d: "#ff55ff", e: "#ffff55", f: "#ffffff",
};

const NAMES = [
  "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray",
  "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
];

const MARKS: Record<string, keyof Style> = {
  k: "obfuscated", l: "bold", m: "strikethrough", n: "underlined", o: "italic",
};

/** More than a list of servers can show, so that a strange server can't fill the app. */
const MOST = 600;

function colored(text: string, around: Style, into: Run[]) {
  let style = around;
  let from = 0;
  const add = (to: number) => {
    if (to > from) into.push({ ...style, text: text.slice(from, to) });
  };
  for (let i = text.indexOf("§"); i >= 0; i = text.indexOf("§", from)) {
    add(i);
    const code = text.charAt(i + 1).toLowerCase();
    from = i + 2;
    // Any color at all: §x and then six digits, each after its own §.
    const hex = /^(?:§[0-9a-f]){6}/i.exec(text.slice(from, from + 12));
    if (code === "x" && hex) {
      style = { color: `#${hex[0].replaceAll("§", "").toLowerCase()}` };
      from += 12;
    } else if (Object.hasOwn(CODES, code)) {
      // A color ends bold and the like.
      style = { color: CODES[code] };
    } else if (Object.hasOwn(MARKS, code)) {
      style = { ...style, [MARKS[code]]: true };
    } else if (code === "r") {
      style = around;
    }
  }
  add(text.length);
}

function read(part: unknown, around: Style, into: Run[], depth: number) {
  if (depth > 16 || into.length > MOST) return;
  if (typeof part === "string" || typeof part === "number") {
    colored(String(part).slice(0, MOST), around, into);
  } else if (Array.isArray(part)) {
    // The first one says how the rest looks.
    const [first, ...rest] = part as unknown[];
    const lead = typeof first === "object" && first ? style(first, around) : around;
    read(first, around, into, depth + 1);
    for (const next of rest) read(next, lead, into, depth + 1);
  } else if (typeof part === "object" && part) {
    const own = style(part, around);
    const { text, translate, extra } = part as Record<string, unknown>;
    read(text ?? translate ?? "", own, into, depth + 1);
    if (Array.isArray(extra)) for (const next of extra) read(next, own, into, depth + 1);
  }
}

function style(part: object, around: Style): Style {
  const from = part as Record<string, unknown>;
  const own: Style = { ...around };
  const color = typeof from.color === "string" ? from.color.toLowerCase() : "";
  const named = NAMES.indexOf(color);
  if (named >= 0) own.color = CODES[named.toString(16)];
  else if (/^#[0-9a-f]{6}$/.test(color)) own.color = color;
  for (const mark of Object.values(MARKS)) {
    if (typeof from[mark] === "boolean") Object.assign(own, { [mark]: from[mark] });
  }
  return own;
}

export function runs(description: unknown): Run[] {
  const found: Run[] = [];
  read(description, {}, found, 0);
  return found;
}

/**
 * Lines as the list in the game has them: at most two, broken between words where
 * they are wider than fits.
 */
export function lines(
  all: Run[],
  widthOf: (letter: string, bold: boolean) => number,
  most = 270,
  rows = 2,
): Run[][] {
  type Letter = Style & { text: string };
  const letters: Letter[] = all.flatMap((run) => [...run.text].map((text) => ({ ...run, text })));
  const found: Letter[][] = [];
  let line: Letter[] = [];
  let wide = 0;
  const end = (next: Letter[]) => {
    found.push(line);
    line = next;
    wide = next.reduce((sum, l) => sum + widthOf(l.text, !!l.bold), 0);
  };
  for (const letter of letters) {
    if (found.length >= rows) break;
    if (letter.text === "\n") {
      end([]);
      continue;
    }
    if (letter.text === "\r") continue;
    const more = widthOf(letter.text, !!letter.bold);
    if (wide + more > most && line.length) {
      const space = line.map((l) => l.text).lastIndexOf(" ");
      if (letter.text === " ") {
        end([]);
        continue;
      }
      if (space > 0) {
        const rest = line.slice(space + 1);
        line = line.slice(0, space);
        end(rest);
      } else end([]);
    }
    line.push(letter);
    wide += more;
  }
  if (line.length && found.length < rows) found.push(line);
  // Letters that look alike go together again.
  return found.slice(0, rows).map((letters) =>
    letters.reduce<Run[]>((joined, letter) => {
      const last = joined.at(-1);
      const same = last && sameStyle(last, letter);
      if (same) last.text += letter.text;
      else joined.push({ ...letter });
      return joined;
    }, []),
  );
}

const sameStyle = (a: Style, b: Style) =>
  a.color === b.color && Object.values(MARKS).every((mark) => !a[mark] === !b[mark]);
