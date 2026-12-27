// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import type { Pack } from "./api";
import { PlayButton } from "./PlayButton";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

const pack: Pack = {
  id: "p",
  name: "Frozen",
  version: "1",
  minecraft: "1.21.1",
  loader: "fabric",
  loader_version: "0.16.14",
  files: [],
};

it("offers to force close only a game that didn't close", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  invoke.mockImplementation(async (command: string) => {
    if (command === "playing") return ["p"];
    if (command === "stop") return false;
  });
  const box = document.createElement("div");
  document.body.append(box);
  const root = createRoot(box);
  const nothing = () => {};
  await act(async () => root.render(<PlayButton pack={pack} onNotice={nothing} onError={nothing} />));
  const button = (text: string) =>
    [...box.querySelectorAll("button")].find((b) => b.textContent === text)!;

  expect(box.textContent).not.toContain("Force close");
  await act(async () => button("Stop").click());
  expect(box.textContent).toContain("anything it hasn't saved is lost");
  expect(invoke).not.toHaveBeenCalledWith("force_stop", expect.anything());
  await act(async () => button("Force close").click());
  expect(invoke).toHaveBeenCalledWith("force_stop", { id: "p" });
  act(() => root.unmount());
});
