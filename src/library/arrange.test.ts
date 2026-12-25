import { expect, it } from "vitest";
import type { Pack } from "../api";
import type { PackInfo } from "./api";
import { arrange, type Sort } from "./arrange";

const pack = (id: string, name: string, minecraft: string): Pack => ({
  id,
  name,
  minecraft,
  version: "1",
  loader: "fabric",
  loader_version: "1",
  files: [],
});
const packs = [pack("a", "Skies", "1.21.10"), pack("b", "create", "1.21.9"), pack("c", "Old", "1.7.10")];
const about = (group: string | null, last_played: number | null, created: number): PackInfo => ({
  group,
  last_played,
  created,
  worlds: 0,
  pinned: false,
});
const info = { a: about(null, 5, 1), b: about("Friends", null, 3), c: about(null, 9, 2) };
const none = { a: about(null, 5, 1), b: about(null, null, 3), c: about(null, 9, 2) };
const order = (sort: Sort) => arrange(packs, none, "", sort)[0].packs.map((p) => p.id).join("");

it("sorts packs", () => {
  expect(order("name")).toBe("bca");
  expect(order("played")).toBe("cab");
  expect(order("created")).toBe("bca");
  expect(order("minecraft")).toBe("abc");
});

it("sorts packs by how long they were played", () => {
  const sorted = arrange(packs, none, "", "time", { a: 60, c: 7200 });
  expect(sorted[0].packs.map((p) => p.id).join("")).toBe("cab");
});

it("puts packs without a group last", () => {
  expect(arrange(packs, info, "", "name").map((g) => g.name)).toEqual(["Friends", ""]);
});

it("finds packs by every word", () => {
  const find = (text: string) => arrange(packs, info, text, "name").flatMap((g) => g.packs);
  expect(find("fabric 1.21").map((p) => p.id)).toEqual(["b", "a"]);
  expect(find("friends").map((p) => p.id)).toEqual(["b"]);
  expect(find("nothing")).toEqual([]);
});

it("puts pinned packs first, also those in a group", () => {
  const pinned = { ...info, b: { ...info.b, pinned: true } };
  const groups = arrange(packs, pinned, "", "name");
  expect(groups.map((g) => g.name)).toEqual(["Pinned", ""]);
  expect(groups[0].packs.map((p) => p.id)).toEqual(["b"]);
});
