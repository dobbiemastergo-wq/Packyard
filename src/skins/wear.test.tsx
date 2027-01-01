// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import type { Account, AccountList } from "../accounts/api";
import { loadAccounts } from "../accounts/accounts";
import { Capes } from "./Capes";
import { useWear } from "./useWear";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const ann = (worn: string | null): AccountList => ({
  accounts: [
    {
      id: "a",
      name: "Ann",
      arms: "classic",
      skin: null,
      capes: ["Migrator", "Vanilla"].map((name) => ({ id: name, name, image: null, worn: name === worn })),
      problem: null,
    },
  ],
  current: "a",
});

function Page(props: { onNotice: () => void; onError: () => void; onKept: () => void }) {
  const wear = useWear(props);
  if (!wear.account) return null;
  return (
    <>
      <Capes account={wear.account as Account} onError={props.onError} />
      <button id="wear" onClick={() => void wear.put("Knight", "png", "slim")} />
    </>
  );
}

it("wears a skin and switches capes", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  let list = ann("Migrator");
  invoke.mockImplementation(async (command: string, about?: { cape: string | null }) => {
    if (command === "worn_skin") return null;
    if (command === "wear_cape") list = ann(about!.cape);
    return list;
  });
  const box = document.createElement("div");
  const root = createRoot(box);
  const [onNotice, onError, onKept] = [vi.fn(), vi.fn(), vi.fn()];
  await act(async () => root.render(<Page {...{ onNotice, onError, onKept }} />));
  await act(loadAccounts);
  const chosen = () => box.querySelector('[aria-pressed="true"]')!.textContent;
  const press = (text: string) =>
    act(async () => [...box.querySelectorAll("button")].find((b) => b.textContent === text)!.click());
  expect(chosen()).toBe("Migrator");
  await press("Vanilla");
  expect(chosen()).toBe("Vanilla");
  await press("None");
  expect(chosen()).toBe("None");
  expect(invoke).toHaveBeenLastCalledWith("wear_cape", { id: "a", cape: null });

  await act(async () => box.querySelector<HTMLElement>("#wear")!.click());
  expect(invoke).toHaveBeenLastCalledWith("wear_skin", { id: "a", png: "png", arms: "slim" });
  expect(onNotice.mock.lastCall![0].text).toContain("Ann wears Knight now");
  expect(onKept).not.toHaveBeenCalled();
  invoke.mockRejectedValueOnce("The server is busy");
  await act(async () => box.querySelector<HTMLElement>("#wear")!.click());
  expect(onError).toHaveBeenCalledWith("The server is busy");
  act(() => root.unmount());
});
