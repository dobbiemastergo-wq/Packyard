// @vitest-environment jsdom
import { beforeEach, expect, it, vi } from "vitest";
import type { Account } from "../accounts/api";
import type { Skin } from "./api";
import { addWorn, keepWorn, likeThis } from "./keepWorn";
import { blank, sameLook } from "./pixels";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
// An image here is the brightness of all its pixels, as there is no canvas.
vi.mock("./png", () => ({
  decode: async ({ png }: { png: string }) => {
    if (png === "broken") throw new Error("That file isn't an image");
    return blank().fill(Number(png));
  },
  encode: (pixels: Uint8ClampedArray) => String(pixels[0]),
}));

const ann = { id: "a", name: "Ann" } as Account;
const skin = (name: string, png: string): Skin => ({ id: name, name, png, arms: "slim" });
let skins: Skin[] = [];
let worn: object | null = null;

beforeEach(() => {
  localStorage.clear();
  invoke.mockReset().mockImplementation(async (command: string, about: object) => {
    if (command === "worn_skin") return worn;
    if (command === "list_skins") return { skins, unreadable: [] };
    return { ...about, id: "new" };
  });
  worn = { name: "Ann", arms: "slim", png: "200" };
});

it("saves the skin that is worn, under a free name", async () => {
  skins = [skin("Knight", "90"), skin("Broken", "broken")];
  expect(await keepWorn(ann)).toMatchObject({ name: "Ann's skin", arms: "slim", png: "200" });
  skins = [skin("Ann's skin", "90"), skin("Ann's skin 2", "80")];
  expect(await keepWorn(ann)).toMatchObject({ name: "Ann's skin 3" });
});

it("saves nothing that is there already, or if there is nothing", async () => {
  skins = [skin("Broken", "broken"), skin("Mine", "200")];
  expect(await keepWorn(ann)).toBeNull();
  worn = null;
  skins = [];
  expect(await keepWorn(ann)).toBeNull();
  expect(invoke).not.toHaveBeenCalledWith("save_skin", expect.anything());
});

it("adds it once by itself, and not again after it was deleted", async () => {
  skins = [];
  const save = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (command: string, about: Skin) => {
    const answer = await save(command, about);
    if (command === "save_skin") skins = [...skins, answer as Skin];
    return answer;
  });
  const both = await Promise.all([addWorn(ann), addWorn(ann)]);
  expect(both.map((kept) => kept?.name)).toEqual(["Ann's skin", undefined]);
  skins = [];
  expect(await addWorn(ann)).toBeNull();
  // Before it is replaced, it is saved after all.
  expect(await keepWorn(ann)).toMatchObject({ png: "200" });
  worn = { name: "Ann", arms: "slim", png: "50" };
  expect(await addWorn(ann)).toMatchObject({ png: "50" });
  // One that the player saved and deleted comes back.
  skins = [];
  worn = { name: "Ann", arms: "slim", png: "70" };
  expect(await addWorn(ann)).toMatchObject({ png: "70" });
});

it("finds the skins that are worn", async () => {
  const slim = skin("Mine", "200");
  const all = [slim, { ...slim, id: "other arms", arms: "classic" as const }, skin("Other", "90")];
  expect(await likeThis(slim, all)).toEqual([slim]);
});

it("sees through tiny differences and hidden colours", () => {
  const [a, b] = [blank(), blank()];
  a.set([100, 100, 100, 255, 90, 90, 90, 0]);
  b.set([101, 99, 100, 255, 0, 0, 0, 0]);
  expect(sameLook(a, b)).toBe(true);
  b[0] = 110;
  expect(sameLook(a, b)).toBe(false);
  b[0] = 100;
  b[3] = 0;
  expect(sameLook(a, b)).toBe(false);
});
