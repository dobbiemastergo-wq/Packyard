import { expect, test } from "vitest";
import type { Backup } from "../updateApi";
import type { Cause, Crash, CrashMod } from "./api";
import { explanation, fixes, headline } from "./words";

const mod = (title: string, updated = false): CrashMod => ({
  path: `mods/${title}.jar`,
  title,
  updated,
});
const undo = { id: "1", changes: [] as Backup["changes"] } as Backup;
const crash = (cause: Cause, some: Partial<Crash> = {}): Crash => ({
  at: 1,
  reached_menu: false,
  reset: null,
  cause,
  details: "",
  undo: null,
  ...some,
});
const best = (c: Crash) => fixes(c).map((fix) => fix.do);

test("tells when it crashed", () => {
  expect(headline(crash({ kind: "unknown" }))).toBe("Minecraft couldn't start");
  expect(headline(crash({ kind: "unknown" }, { reached_menu: true }))).toBe("Minecraft crashed");
});

test("blames a mod that was named, and switches it off", () => {
  const named = crash({ kind: "mods", mods: [mod("A"), mod("B"), mod("C")] });
  expect(explanation(named)).toBe("The most likely cause is A. It could also be B or C.");
  expect(best(named)).toEqual(["off", "find"]);
});

test("undoes the update first when that brought the mod", () => {
  const updated = crash({ kind: "mods", mods: [mod("A", true)] }, { undo });
  expect(explanation(updated)).toBe(
    "The most likely cause is A, which was part of the last update.",
  );
  expect(best(updated)).toEqual(["undo", "off", "find"]);
  expect(best(crash({ kind: "mods", mods: [mod("A")] }, { undo }))).toEqual(["off", "undo", "find"]);
});

test("says so when it isn't sure", () => {
  const unsure = crash({ kind: "unsure", mods: [mod("A"), mod("B")] });
  expect(explanation(unsure)).toBe(
    "The crash doesn't say which mod did it. A and B were busy at that moment, but that doesn't have to be the cause.",
  );
  expect(best(unsure)).toEqual(["find", "off"]);
  expect(best(crash({ kind: "unknown" }))).toEqual(["find"]);
});

test("gives more memory only when there is more", () => {
  expect(fixes(crash({ kind: "memory", now: 4, more: 6 }))).toEqual([{ do: "memory", memory: 6 }]);
  const full = crash({ kind: "memory", now: 4, more: null });
  expect(best(full)).toEqual(["settings"]);
  expect(explanation(full)).toContain("no more to give");
});

test("adds a missing mod, or switches it on when it is only off", () => {
  const text = "A needs b 2.0 or newer, which isn't in this pack.";
  const missing = { kind: "missing", text, id: "b", by: "mods/A.jar" } as const;
  const gone = crash({ ...missing, off: null });
  expect(explanation(gone)).toBe(text);
  expect(best(gone)).toEqual(["add"]);
  const off = crash({ ...missing, off: mod("B") });
  expect(explanation(off)).toBe("A needs b 2.0 or newer. B is switched off.");
  expect(best(off)).toEqual(["on"]);
});

test("looks for updates when mods don't fit together", () => {
  const texts = ["A needs B 2.0. This pack has 1.0."];
  expect(best(crash({ kind: "misfit", texts, off: mod("A") }))).toEqual(["updates", "off"]);
  expect(explanation(crash({ kind: "misfit", texts: [], off: null }))).toContain("The error says");
});

test("offers a reset first when a mod can't read its settings", () => {
  const cause = { kind: "mods" as const, mods: [mod("A")] };
  const broken = crash(cause, { reset: mod("A") });
  expect(explanation(broken)).toMatch("A couldn't read its settings.");
  expect(best(broken)).toEqual(["reset", "off", "find"]);
});

test("calls it a version change when that came last", () => {
  const moved = { ...undo, changes: [{ path: null, title: "Minecraft", from: "26.3", to: "1.21.1" }] };
  const updated = crash({ kind: "mods", mods: [mod("A", true)] }, { undo: moved });
  expect(explanation(updated)).toBe(
    "The most likely cause is A, which was part of the version change.",
  );
});
