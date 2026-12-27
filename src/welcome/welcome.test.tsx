// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useWelcome, Welcome } from "./Welcome";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

const theirs = [
  { app: "modrinth", folder: "a", name: "Alpha", minecraft: "1.21", loader: "fabric" },
  { app: "modrinth", folder: "b", name: "Beta", minecraft: "1.20", loader: "fabric" },
  { app: "prism", folder: "c", name: "Odd", minecraft: "1.7", loader: null },
];

let root: Root;
let box: HTMLElement;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  invoke.mockReset();
  invoke.mockImplementation(async (command: string) =>
    command === "other_packs" ? theirs : {},
  );
  box = document.body.appendChild(document.createElement("div"));
  root = createRoot(box);
});

afterEach(() => {
  act(() => root.unmount());
  box.remove();
});

const button = (name: string) =>
  [...box.querySelectorAll("button")].find((b) => b.textContent === name)!;

function Page({ packs }: { packs: number }) {
  const welcome = useWelcome(packs);
  if (!welcome.offered) return <p>{welcome.looking ? "looking" : "library"}</p>;
  return (
    <Welcome packs={welcome.offered} expectPack={() => async () => {}} onDone={welcome.done} />
  );
}

const show = (packs: number) => act(async () => root.render(<Page packs={packs} />));
const copied = () =>
  invoke.mock.calls.filter(([command]) => command === "bring_over").map(([, a]) => a.folder);

it("imports only the chosen packs, and asks once", async () => {
  await show(0);
  await act(async () => box.querySelectorAll("input")[1].click());
  await act(async () => button("Import 1 pack").click());
  expect(copied()).toEqual(["b"]);
  expect(box.textContent).toBe("library");
});

it("can select all it is able to copy", async () => {
  await show(0);
  await act(async () => button("Select all").click());
  expect(button("Import 2 packs").disabled).toBe(false);
});

it("copies nothing when starting fresh", async () => {
  await show(0);
  await act(async () => button("Start fresh").click());
  expect(copied()).toEqual([]);
  expect(localStorage.getItem("welcomed")).not.toBeNull();
});

it("is not for someone who has packs, also after deleting them all", async () => {
  await show(2);
  await show(0);
  expect(box.textContent).toBe("library");
  expect(invoke).not.toHaveBeenCalled();
});
