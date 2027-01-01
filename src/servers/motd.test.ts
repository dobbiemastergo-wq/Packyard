import { expect, test } from "vitest";
import { lines, runs } from "./motd";

const six = () => 6;

test("reads colors and marks from codes", () => {
  expect(runs("§aHi §lyou§r!")).toEqual([
    { color: "#55ff55", text: "Hi " },
    { color: "#55ff55", bold: true, text: "you" },
    { text: "!" },
  ]);
  expect(runs("§x§F§F§0§0§8§8pink")).toEqual([{ color: "#ff0088", text: "pink" }]);
  // A color ends what came before it.
  expect(runs("§lA§cB")).toEqual([
    { bold: true, text: "A" },
    { color: "#ff5555", text: "B" },
  ]);
});

test("reads the game's own kind of colored text", () => {
  const about = { text: "", color: "gold", extra: ["One ", { text: "two", color: "#123456", italic: true }] };
  expect(runs(about)).toEqual([
    { color: "#ffaa00", text: "One " },
    { color: "#123456", italic: true, text: "two" },
  ]);
  expect(runs(null)).toEqual([]);
  expect(runs({ translate: "a.key" })).toEqual([{ text: "a.key" }]);
});

test("keeps two lines and breaks long ones between words", () => {
  const text = (all: { text: string }[][]) => all.map((line) => line.map((r) => r.text).join(""));
  expect(text(lines(runs("one\ntwo\nthree"), six))).toEqual(["one", "two"]);
  expect(text(lines(runs("aaa bbb ccc"), six, 48))).toEqual(["aaa bbb", "ccc"]);
  expect(text(lines(runs("abcdefghij"), six, 24))).toEqual(["abcd", "efgh"]);
  expect(text(lines(runs("    middle"), six))).toEqual(["    middle"]);
});
