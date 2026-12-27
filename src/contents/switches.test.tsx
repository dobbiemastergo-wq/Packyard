// @vitest-environment jsdom
import { act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { keepFiles, type Pack, type PackFile } from "../api";
import { keyOf } from "../contentApi";
import { PackContents } from "../PackContents";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

const file = (path: string, title: string): PackFile => ({
  path,
  title,
  version_number: "1",
  project_id: title,
  version_id: title,
  icon_url: null,
  size: 1,
  automatic: false,
  dependencies: [],
});
const names = Array.from({ length: 200 }, (_, i) => `Mod ${i}`);

/** What the app has saved. Each switch waits until the test lets it go on. */
let saved: Pack;
let inUse: string[];
let waiting: { run: () => void; fail: () => void }[];
const errors: unknown[] = [];

const answers: Record<string, (args: never) => unknown> = {
  contents: () => ({
    in_use: inUse,
    groups: [{ name: "Building", paths: pathsOf("Mod 3", "Mod 4") }],
    added: {},
    schematics: null,
  }),
  shader_mod: () => ({ state: "ready" }),
  added_by_you: () => null,
  switch_files: ({ paths, on }: { paths: string[]; on: boolean }) =>
    new Promise((resolve, reject) => {
      const run = () => {
        if (!paths.every((path) => saved.files.some((f) => f.path === path))) {
          return reject("That file isn't in this pack");
        }
        const looks = paths.filter((path) => path.startsWith("resourcepacks/"));
        inUse = [...(on ? looks : []), ...inUse.filter((path) => !looks.includes(path))];
        const files = saved.files.map((f) =>
          paths.includes(f.path) && !looks.includes(f.path)
            ? { ...f, path: keyOf(f.path) + (on ? "" : ".disabled") }
            : f,
        );
        saved = { ...saved, files };
        resolve({ pack: structuredClone(saved), also: [] });
      };
      waiting.push({ run, fail: () => reject("It didn't work") });
    }),
};
const pathsOf = (...titles: string[]) =>
  saved.files.filter((f) => titles.includes(f.title)).map((f) => f.path);

const fail = (error: unknown) => void errors.push(error);
function Page() {
  const [pack, setPack] = useState(saved);
  const nothing = () => {};
  return (
    <PackContents
      pack={pack}
      tools={null}
      more={() => null}
      onChange={(next) => setPack((old) => keepFiles(old, next))}
      onRemove={nothing}
      onRemoveMany={nothing}
      onOpen={nothing}
      onFind={nothing}
      onFindBroken={nothing}
      onNotice={nothing}
      onError={fail}
    />
  );
}

let root: Root;
const box = () => document.querySelector<HTMLElement>("#box")!;
const toggle = (title: string) =>
  box().querySelector<HTMLInputElement>(`[aria-label="Use ${title}"]`)!;
const settle = () => act(() => new Promise<void>((resolve) => setTimeout(resolve)));
const flip = (title: string) => act(async () => toggle(title).click());
async function goOn(how: "run" | "fail" = "run") {
  waiting.shift()![how]();
  await settle();
}

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  invoke.mockImplementation(async (command: string, args: never) => answers[command]?.(args));
  errors.length = 0;
  waiting = [];
  inUse = ["resourcepacks/a.zip"];
  saved = {
    id: crypto.randomUUID(),
    name: "Pack",
    version: "1",
    minecraft: "1.21.1",
    loader: "fabric",
    loader_version: "1",
    files: [
      ...names.map((name) => file(`mods/${name}.jar`, name)),
      file("resourcepacks/a.zip", "Look A"),
      file("resourcepacks/b.zip", "Look B"),
    ],
  };
  document.body.innerHTML = '<div id="box"></div>';
  root = createRoot(box());
  await act(async () => root.render(<Page />));
  await settle();
});
afterEach(() => act(async () => root.unmount()));

it("leaves every other row alone when one mod is switched", async () => {
  const row = toggle("Mod 100").closest("li")!;
  const rows = [...box().querySelectorAll("li")];
  expect(rows).toHaveLength(202);
  const touched = new Set<Node>();
  const watcher = new MutationObserver((changes) => {
    for (const { target } of changes) {
      const its = (target instanceof Element ? target : target.parentElement)?.closest("li, ul");
      if (its && its !== row) touched.add(its);
    }
  });
  watcher.observe(box(), { subtree: true, childList: true, attributes: true, characterData: true });

  await flip("Mod 100");
  // Right away, while the app is still busy with it.
  expect(waiting).toHaveLength(1);
  expect(toggle("Mod 100").checked).toBe(false);
  expect(box().querySelectorAll('[role="switch"]:disabled')).toHaveLength(0);
  await goOn();
  expect(pathsOf("Mod 100")).toEqual(["mods/Mod 100.jar.disabled"]);
  expect(toggle("Mod 100").checked).toBe(false);
  expect(touched.size).toBe(0);
  // The same rows in the same place, also the one that was switched.
  expect([...box().querySelectorAll("li")].every((li, i) => li === rows[i])).toBe(true);
  watcher.disconnect();
});

it("takes switches that quickly follow each other", async () => {
  for (const title of ["Mod 1", "Mod 2", "Mod 1", "Look B"]) await flip(title);
  const shown = () => ["Mod 1", "Mod 2", "Look B"].map((title) => toggle(title).checked);
  for (let left = 4; left > 0; left--) {
    expect(shown()).toEqual([true, false, true]);
    // One at a time, so that each finds the file under the name it has by then.
    expect(waiting).toHaveLength(1);
    await goOn();
  }
  expect(shown()).toEqual([true, false, true]);
  expect(pathsOf("Mod 1", "Mod 2")).toEqual(["mods/Mod 1.jar", "mods/Mod 2.jar.disabled"]);
  expect(errors).toEqual([]);
});

it("keeps a mod in its group while it is switched", async () => {
  const group = () => toggle("Mod 3").closest("section")?.getAttribute("aria-label");
  expect(group()).toBe("Building");
  await flip("Mod 3");
  invoke.mockImplementation(async (command: string, args: never) =>
    command === "contents" ? new Promise(() => {}) : answers[command]?.(args),
  );
  // The app has renamed the file, and hasn't said yet what is in which group.
  await goOn();
  expect(group()).toBe("Building");
});

it("puts a switch back when it couldn't be saved", async () => {
  await flip("Mod 1");
  await goOn("fail");
  expect(toggle("Mod 1").checked).toBe(true);
  expect(errors).toEqual(["It didn't work"]);
});

const press = (name: string) =>
  act(async () =>
    [...box().querySelectorAll("button")].find((b) => b.textContent === name)!.click(),
  );
const pick = (title: string, shiftKey = false) =>
  act(async () => {
    const select = box().querySelector(`[aria-label="Select ${title}"]`)!;
    select.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey }));
  });
const selected = () => box().querySelector('[role="status"]')?.textContent;

it("switches the selected mods off together", async () => {
  await press("Select");
  // Which mods are on stays visible, and flipping one doesn't select it.
  expect(toggle("Mod 1").checked).toBe(true);
  await flip("Mod 20");
  await goOn();
  expect(toggle("Mod 20").checked).toBe(false);
  expect(selected()).toBe("0 selected");
  await pick("Mod 1");
  // With Shift, everything from there on.
  await pick("Mod 12", true);
  // By name, so 1, 2 up to 12. Mod 3 and 4 are in the group above.
  expect(selected()).toBe("10 selected");
  await press("Switch off");
  expect(waiting).toHaveLength(1);
  await goOn();
  expect(saved.files.filter((f) => f.path.endsWith(".disabled"))).toHaveLength(11);
  expect(toggle("Mod 1").checked).toBe(false);
  expect(selected()).toBe("10 selected");
  await press("Done");
  expect(toggle("Mod 1").checked).toBe(false);
});
