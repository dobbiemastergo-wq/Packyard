import type { Crash, CrashMod } from "./api";

export type Fix =
  | { do: "undo" | "add" | "updates" | "find" | "settings" }
  | { do: "memory"; memory: number }
  | { do: "on" | "off" | "reset"; mod: CrashMod };

const list = (type: Intl.ListFormatType, titles: string[]) =>
  new Intl.ListFormat("en-GB", { type }).format(titles);

const titles = (mods: CrashMod[]) => mods.map((m) => m.title);

export const headline = (crash: Crash) =>
  crash.reached_menu ? "Minecraft crashed" : "Minecraft couldn't start";

/** Whether the change before this crash was one of the Minecraft version. */
export const movedVersion = ({ undo }: Crash) =>
  undo?.changes.some((c) => c.path === null && c.title === "Minecraft") ?? false;

export function explanation(crash: Crash): string {
  const { cause, reset } = crash;
  if (reset) {
    return `${reset.title} couldn't read its settings. Resetting them should help, and they are backed up first.`;
  }
  switch (cause.kind) {
    case "memory":
      return `It ran out of memory. This pack may use ${cause.now} GB.${
        cause.more
          ? ""
          : " This PC has no more to give, but fewer mods or a shorter render distance can help."
      }`;
    case "pc_memory":
      return "This PC ran out of memory. Close other programs, then play again.";
    case "java":
      return "This pack uses a Java that is too old for one of its mods.";
    case "graphics":
      return "The most likely cause is the graphics driver. Update the one for your graphics card, then play again.";
    case "java_crash":
      return "Java itself crashed, without saying why. It can be a mod, the graphics driver or too little memory.";
    case "missing":
      return cause.off
        ? `${cause.text.replace(", which isn't in this pack.", ".")} ${cause.off.title} is switched off.`
        : cause.text;
    case "misfit":
      return cause.texts.join(" ") || "Some mods don't fit together. The error says which.";
    case "mods": {
      const [first, ...others] = cause.mods;
      const change = movedVersion(crash) ? "version change" : "last update";
      const updated = first.updated ? `, which was part of the ${change}` : "";
      const more = others.length ? ` It could also be ${list("disjunction", titles(others))}.` : "";
      return `The most likely cause is ${first.title}${updated}.${more}`;
    }
    case "unsure": {
      const was = cause.mods.length === 1 ? "was" : "were";
      return `The crash doesn't say which mod did it. ${list("conjunction", titles(cause.mods))} ${was} busy at that moment, but that doesn't have to be the cause.`;
    }
    case "unknown":
      return "The crash doesn't say what went wrong.";
  }
}

/** What the player can do about it, the best first. */
export function fixes(crash: Crash): Fix[] {
  const rest = others(crash);
  return crash.reset ? [{ do: "reset", mod: crash.reset }, ...rest] : rest;
}

function others({ cause, undo }: Crash): Fix[] {
  const undoing: Fix[] = undo ? [{ do: "undo" }] : [];
  switch (cause.kind) {
    case "memory":
      return [cause.more ? { do: "memory", memory: cause.more } : { do: "settings" }];
    case "pc_memory":
    case "java":
      return [{ do: "settings" }];
    case "graphics":
      return undoing;
    case "java_crash":
      return [...undoing, { do: "find" }, { do: "settings" }];
    case "missing":
      return [cause.off ? { do: "on", mod: cause.off } : { do: "add" }, ...undoing];
    case "misfit":
      return [
        ...undoing,
        { do: "updates" },
        cause.off ? { do: "off", mod: cause.off } : { do: "find" },
      ];
    case "mods": {
      const off: Fix = { do: "off", mod: cause.mods[0] };
      const order: Fix[] = cause.mods[0].updated ? [...undoing, off] : [off, ...undoing];
      return [...order, { do: "find" }];
    }
    case "unsure":
      return [...undoing, { do: "find" }, { do: "off", mod: cause.mods[0] }];
    case "unknown":
      return [...undoing, { do: "find" }];
  }
}
