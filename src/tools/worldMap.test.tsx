// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { WorldMapPage } from "./WorldMapPage";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

async function open(world: object) {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  // jsdom draws nothing.
  HTMLCanvasElement.prototype.getContext = (() => ({ drawImage() {} })) as never;
  invoke.mockImplementation(async (command: string) => (command === "seed_worlds" ? [world] : {}));
  const box = document.body.appendChild(document.createElement("div"));
  const root = createRoot(box);
  await act(async () => root.render(<WorldMapPage onBack={() => {}} onError={() => {}} />));
  return { box, root };
}

it("shows where the player last died, in the dimension it was", async () => {
  const death = { dimension: "nether", x: 40, y: 31, z: -8 };
  const { box, root } = await open({ pack_id: "a", pack_name: "A", folder: "w", name: "W", player: null, death });
  expect(box.querySelector(".died")).toBeNull();
  const go = [...box.querySelectorAll("button")].find((b) => b.textContent!.startsWith("Last death"))!;
  expect(go.textContent).toBe("Last death: 40, 31, -8 · Nether");
  await act(async () => go.click());
  expect(box.querySelector('[aria-pressed="true"]')!.textContent).toBe("Nether");
  // The box has no size here, so its corner is the middle of the map, which is now the death.
  const marker = box.querySelector(".died")!.parentElement!;
  expect([marker.style.left, marker.style.top]).toEqual(["0px", "0px"]);
  act(() => root.unmount());
});

it("says where a right-clicked point is, here and in the Nether", async () => {
  const player = { dimension: "overworld", x: 800, z: -160 };
  const { box, root } = await open({ pack_id: "a", pack_name: "A", folder: "w", name: "W", player, death: null });

  // The box has no size here, so its corner is the middle of the map.
  const canvas = box.querySelector("canvas")!;
  await act(async () => void canvas.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));

  expect(box.querySelector(".popup")!.textContent).toContain("X 800, Z -160");
  expect(box.querySelector(".popup")!.textContent).toContain("Nether: X 100, Z -20");
  await act(async () => (box.querySelector('[aria-label="Close"]') as HTMLButtonElement).click());
  expect(box.querySelector(".popup")).toBeNull();
  act(() => root.unmount());
});
