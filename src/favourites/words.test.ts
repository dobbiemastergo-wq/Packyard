import { expect, test } from "vitest";
import type { Pack } from "../api";
import type { Item } from "./api";
import { fitWords, startedNotice, newsText } from "./words";

const pack = { name: "Mine" } as Pack;

test("only says what matters about a new pack", () => {
  expect(startedNotice({ pack, left_out: [], notes: [] })).toEqual({
    text: "Mine was made.",
    stay: false,
  });
});

test("says what was left out, and names it once", () => {
  const left_out = [
    { title: "A", reason: "A needs B, which has no version for Fabric 1.21.1" },
    { title: "C", reason: "It is no longer on Modrinth" },
  ];
  expect(startedNotice({ pack, left_out, notes: ["D needs E."] })).toEqual({
    text: "Mine was made. Left out: A needs B, which has no version for Fabric 1.21.1. C: It is no longer on Modrinth. D needs E.",
    stay: true,
  });
});

test("keeps a long list short", () => {
  const left_out = Array.from({ length: 9 }, (_, i) => ({ title: `M${i}`, reason: "No." }));
  expect(startedNotice({ pack, left_out, notes: [] }).text).toMatch(/M3: No\. And 5 more\.$/);
});

test("says which favourites fit", () => {
  const all = ["A", "B", "C"].map((title) => ({ project_id: title, title }) as Item);
  const words = (...fit: string[]) => fitWords(all, new Set(fit), "Fabric 1.21.1");
  expect(words("A", "B", "C")).toBe("All 3 work with Fabric 1.21.1");
  expect(words("A")).toBe("1 of 3 work with Fabric 1.21.1. Not B, C.");
  expect(words()).toBe("None of them work with Fabric 1.21.1");
  expect(fitWords(all, null, "")).toBe("Checking which ones fit…");
});

test("says what was added to a followed collection", () => {
  const item = { project_id: "a", kind: "mod" as const, title: "Sodium", icon_url: null };
  expect(newsText("Cosy", [item])).toBe("Sodium was added to the collection Cosy.");
  expect(newsText("Cosy", [item, item])).toBe("2 things were added to the collection Cosy.");
});
