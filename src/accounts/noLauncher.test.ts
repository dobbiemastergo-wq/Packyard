import { expect, it, vi } from "vitest";
import type { Notice } from "../App";
import { loadAccounts } from "./accounts";
import { noLauncher } from "./noLauncher";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const missing =
  "The Minecraft Launcher isn't installed. Get it from minecraft.net/download, open it, sign in, close it, then press Play here again.";
const account = { id: "a", name: "Alex", arms: "wide", skin: null, capes: [], problem: null };
const list = { accounts: [account], current: "a" };

it("offers to play without a missing launcher", async () => {
  const shown: Notice[] = [];
  const setting = vi.fn();
  const on = { notice: (notice: Notice) => shown.push(notice), setting };
  vi.stubGlobal("document", { getElementById: () => null });
  expect(noLauncher("Something else went wrong", on)).toBeNull();

  const offer = noLauncher(missing, on)!;
  expect(offer.text).toBe(
    "The Minecraft Launcher isn't installed. Sign in with Microsoft to play without it.",
  );
  expect(offer.action?.text).toBe("Sign in");
  invoke.mockResolvedValue(list);
  offer.action!.run();
  await vi.waitFor(() => expect(shown[0]?.text).toBe("Signed in as Alex. Press Play to start."));
  expect(invoke).toHaveBeenCalledWith("sign_in");

  await loadAccounts();
  const signedIn = noLauncher(missing, on)!;
  expect(signedIn.action?.text).toBe("Change setting");
  signedIn.action!.run();
  expect(setting).toHaveBeenCalled();
});
