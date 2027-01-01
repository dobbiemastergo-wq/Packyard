import { expect, test } from "vitest";
import { ready } from "./NewsPage";
import { behind } from "./versions";

test("finds the packs on an older release", () => {
  const packs = ["26.4", "26.3", "1.21.1", "26w14craftmine"].map((minecraft) => ({ minecraft }));
  const found = behind(packs, ["26.4", "26.3", "1.21.1"]);
  expect(found.map((p) => p.minecraft)).toEqual(["26.3", "1.21.1"]);
});

test("counts the mods that aren't ready", () => {
  const mod = { title: "", icon_url: null, from: null, to: null, reasons: [], missing: null };
  expect(ready({ mods: [{ ...mod, fate: "works" }] })).toBe("Its mods are ready");
  expect(ready({ mods: [{ ...mod, fate: "left_out" }] })).toBe("1 mod isn't ready yet");
});
