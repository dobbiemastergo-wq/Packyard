import type { Notice } from "../App";
import { accountsNow, inUse, signIn } from "./accounts";

const MISSING = /^The Minecraft Launcher (isn't installed|hasn't been set up yet)\./;

/**
 * For when playing needs the official launcher and it can't be used: offers to play
 * without it. Returns null for any other error.
 */
export function noLauncher(
  error: string,
  on: { notice: (notice: Notice) => void; setting: () => void },
): Notice | null {
  const what = MISSING.exec(error)?.[0];
  if (!what) return null;
  // Someone who is signed in only gets here by choosing the launcher in the settings.
  if (inUse(accountsNow())) {
    return {
      text: `${what} Packyard can start the game itself.`,
      bad: true,
      action: { text: "Change setting", run: on.setting },
    };
  }
  const run = async () => {
    // It shows how signing in goes, and what went wrong with it.
    document.getElementById("accounts")?.showPopover?.();
    await signIn();
    const account = inUse(accountsNow());
    if (account) on.notice({ text: `Signed in as ${account.name}. Press Play to start.` });
  };
  return {
    text: `${what} Sign in with Microsoft to play without it.`,
    bad: true,
    action: { text: "Sign in", run: () => void run() },
  };
}
