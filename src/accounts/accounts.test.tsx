// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { AccountButton } from "./AccountButton";
import type { Account, AccountList } from "./api";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const account = (id: string, name: string): Account => ({
  id,
  name,
  arms: "classic",
  skin: null,
  capes: [],
  problem: null,
});
const [ann, bob] = [account("a", "Ann"), account("b", "Bob")];

it("signs in, switches and signs out", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  let saved: AccountList = { accounts: [], current: null };
  let browser: { done: (list: AccountList) => void; fail: (error: string) => void }[] = [];
  invoke.mockImplementation(async (command: string, about?: { id: string }) => {
    if (command === "sign_in") {
      return new Promise((done, fail) => browser.push({ done, fail }));
    }
    if (command === "choose_account") saved = { ...saved, current: about!.id };
    if (command === "sign_out") {
      const accounts = saved.accounts.filter((a) => a.id !== about!.id);
      saved = { accounts, current: accounts[0]?.id ?? null };
    }
    return saved;
  });
  const box = document.createElement("div");
  document.body.append(box);
  const root = createRoot(box);
  const onError = vi.fn();
  await act(async () => root.render(<AccountButton onError={onError} />));
  const toggled = Object.assign(new Event("toggle"), { newState: "open" });
  await act(async () => void box.querySelector("section")!.dispatchEvent(toggled));
  const press = (text: string) =>
    act(async () =>
      [...box.querySelectorAll("button")]
        .find((b) => (b.getAttribute("aria-label") ?? b.textContent) === text)!
        .click(),
    );
  const top = () => box.querySelector(".account-button")!.textContent;
  expect(top()).toBe("Sign in");

  // The page was closed and opened again. Only the last one counts.
  await press("Sign in with Microsoft");
  await press("Open the page again");
  await act(async () => browser[0]!.fail("This was cancelled"));
  expect(box.textContent).toContain("in your browser");
  await act(async () => browser[1]!.fail("This account has no game"));
  expect(box.querySelector('[role="alert"]')!.textContent).toBe("This account has no game");

  await press("Sign in with Microsoft");
  expect(box.querySelector('[role="alert"]')).toBeNull();
  saved = { accounts: [ann, bob], current: "b" };
  await act(async () => browser[2]!.done(saved));
  expect(top()).toBe("Bob");

  await act(async () => box.querySelector<HTMLElement>(".choose")!.click());
  expect(top()).toBe("Ann");
  await press("Sign out: Ann");
  expect(top()).toBe("Bob");

  await press("Add another account");
  await press("Cancel");
  expect(invoke).toHaveBeenCalledWith("cancel_sign_in");
  await act(async () => browser[3]!.fail("This was cancelled"));
  expect(box.querySelector('[role="alert"]')).toBeNull();
  // It keeps what it shows while it closes, or it would shrink before it has slid away.
  const closed = Object.assign(new Event("toggle"), { newState: "closed" });
  await act(async () => void box.querySelector("section")!.dispatchEvent(closed));
  expect(box.querySelector("section h2")).not.toBeNull();
  expect(onError).not.toHaveBeenCalled();
  act(() => root.unmount());
});
