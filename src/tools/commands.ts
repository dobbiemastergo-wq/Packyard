/** How commands are written changed twice. */
export type Format = "new" | "mid" | "old";

export const formats: [Format, string][] = [
  ["new", "1.21.5 and newer"],
  ["mid", "1.20.5 to 1.21.4"],
  ["old", "1.20.4 and older"],
];

/** "Diamond sword" and "diamond_sword" are both minecraft:diamond_sword. Null when it can't be an id. */
export function id(typed: string): string | null {
  const text = typed.trim().toLowerCase().replaceAll(" ", "_");
  const full = text.includes(":") ? text : `minecraft:${text}`;
  return /^[a-z0-9_.-]+:[a-z0-9_./-]+$/.test(full) ? full : null;
}

const quoted = (text: string, mark: '"' | "'") => mark + text.replaceAll("\\", "\\\\").replaceAll(mark, `\\${mark}`) + mark;

/** A name, as the version wants it written. */
const written = (name: string, format: Format) =>
  format === "new" ? quoted(name, '"') : quoted(JSON.stringify({ text: name }), "'");

export type Give = {
  target: string;
  item: string;
  count: number;
  name: string;
  enchantments: { key: string; level: number }[];
  unbreakable: boolean;
};

export function give(wanted: Give, format: Format): string | null {
  const item = id(wanted.item);
  if (!item) return null;
  const { name, enchantments, unbreakable } = wanted;
  const parts: string[] = [];
  if (format === "old") {
    if (enchantments.length) {
      parts.push(`Enchantments:[${enchantments.map((e) => `{id:"minecraft:${e.key}",lvl:${e.level}s}`).join(",")}]`);
    }
    if (name) parts.push(`display:{Name:${written(name, format)}}`);
    if (unbreakable) parts.push("Unbreakable:1b");
  } else {
    if (enchantments.length) {
      const list = enchantments.map((e) => `"minecraft:${e.key}":${e.level}`).join(",");
      parts.push(format === "new" ? `enchantments={${list}}` : `enchantments={levels:{${list}}}`);
    }
    if (name) parts.push(`custom_name=${written(name, format)}`);
    if (unbreakable) parts.push("unbreakable={}");
  }
  const extra = !parts.length ? "" : format === "old" ? `{${parts.join(",")}}` : `[${parts.join(",")}]`;
  return `/give ${wanted.target} ${item}${extra} ${wanted.count}`;
}

export const marks = [
  ["NoAI", "Stands still"],
  ["Silent", "Makes no sound"],
  ["Invulnerable", "Can't be hurt"],
  ["Glowing", "Glows"],
  ["PersistenceRequired", "Never despawns"],
] as const;

export type Summon = { mob: string; name: string; marks: string[]; baby: boolean };

export function summon(wanted: Summon, format: Format): string | null {
  const mob = id(wanted.mob);
  if (!mob) return null;
  const parts: string[] = [];
  if (wanted.name) parts.push(`CustomName:${written(wanted.name, format)}`, "CustomNameVisible:1b");
  parts.push(...wanted.marks.map((mark) => `${mark}:1b`));
  // Zombies and their kind have their own word for it, animals count their age up to 0.
  if (wanted.baby) parts.push(/zombi|husk|drowned|zoglin|piglin$/.test(mob) ? "IsBaby:1b" : "Age:-24000");
  return `/summon ${mob} ~ ~ ~${parts.length ? ` {${parts.join(",")}}` : ""}`;
}

/** What fits in the chat box. A command block takes more. */
export const chatLimit = 256;
