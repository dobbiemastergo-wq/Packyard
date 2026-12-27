// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { WorldMapPage } from "./WorldMapPage";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

it("says where a right-clicked point is, here and in the Nether", async () => {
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
  const world = { pack_id: "a", pack_name: "A", folder: "w", name: "W", player: { dimension: "overworld", x: 800, z: -160 } };
  invoke.mockImplementation(async (command: string) => (command === "seed_worlds" ? [world] : {}));
  const box = document.body.appendChild(document.createElement("div"));
  const root = createRoot(box);
  await act(async () => root.render(<WorldMapPage onBack={() => {}} onError={() => {}} />));

  // The box has no size here, so its corner is the middle of the map.
  const canvas = box.querySelector("canvas")!;
  await act(async () => void canvas.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));

  expect(box.querySelector(".popup")!.textContent).toContain("X 800, Z -160");
  expect(box.querySelector(".popup")!.textContent).toContain("Nether: X 100, Z -20");
  await act(async () => (box.querySelector('[aria-label="Close"]') as HTMLButtonElement).click());
  expect(box.querySelector(".popup")).toBeNull();
  act(() => root.unmount());
});
