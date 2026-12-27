// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, test, vi } from "vitest";
import type { Pack } from "../api";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
import { KeyClashes } from "./KeyClashes";

const use = (id: string, title: string) => ({ id, name: `Open ${title}`, title, icon_url: null });
const keys = {
  clashes: [{ key: "key.keyboard.m", uses: [use("key.map", "Map"), use("key.radio", "Radio")] }],
  used: ["key.keyboard.e", "key.keyboard.m"],
};

test("gives one of two mods a key that is free", async () => {
  localStorage.clear();
  const box = document.body.appendChild(document.createElement("div"));
  const onKeys = vi.fn();
  const root = createRoot(box);
  const show = () =>
    act(async () =>
      root.render(<KeyClashes pack={{ id: "p" } as Pack} keys={keys} onKeys={onKeys} />),
    );
  const button = (text: string) =>
    [...box.querySelectorAll("button")].find((b) => b.textContent === text)!;
  const press = (code: string) =>
    act(async () => {
      const event = new KeyboardEvent("keydown", { code, bubbles: true });
      document.activeElement!.dispatchEvent(event);
    });
  await show();
  await act(async () => button("Change key").click());
  await press("KeyE");
  expect(box.textContent).toContain("E is in use, try another");
  expect(invoke).not.toHaveBeenCalled();
  invoke.mockResolvedValue({ clashes: [], used: [] });
  await press("KeyK");
  const change = { id: "p", name: "key.map", from: "key.keyboard.m", to: "key.keyboard.k" };
  expect(invoke).toHaveBeenCalledWith("change_key", change);
  expect(onKeys).toHaveBeenCalledWith({ clashes: [], used: [] });

  await act(async () => button("Leave it").click());
  await show();
  expect(box.textContent).toBe("");
});
