import { useSyncExternalStore } from "react";
import { noteError } from "../noteError";
import type { Arms } from "../skins/api";
import * as api from "./api";

export interface Accounts extends api.AccountList {
  /** While the player is on Microsoft's page in the browser. */
  signingIn: boolean;
  /** Why the last try to sign in didn't work. */
  failed: string | null;
}

/** The accounts, the same on every page. */
let now: Accounts = { accounts: [], current: null, signingIn: false, failed: null };
const listeners = new Set<() => void>();
/** Goes up with every try to sign in, as only the last one counts. */
let tries = 0;

function set(change: Partial<Accounts>) {
  now = { ...now, ...change };
  for (const listener of [...listeners]) listener();
}

export async function loadAccounts() {
  set(await api.listAccounts());
  if (now.current) set(await api.refreshAccount());
}

/** Starts anew when it was going on already, for who closed the page. */
export async function signIn() {
  const mine = ++tries;
  set({ signingIn: true, failed: null });
  try {
    const list = await api.signIn();
    if (mine === tries) set({ ...list, signingIn: false });
  } catch (error) {
    if (mine !== tries) return;
    // Saying no on Microsoft's page is not a problem.
    const text = String(error);
    if (text === "This was cancelled") return set({ signingIn: false });
    noteError(text);
    set({ signingIn: false, failed: text });
  }
}

export async function cancelSignIn() {
  tries++;
  set({ signingIn: false, failed: null });
  await api.cancelSignIn();
}

export const chooseAccount = async (id: string) => set(await api.chooseAccount(id));
export const lookAtAccount = async (id: string) => set(await api.lookAtAccount(id));
export const wearSkin = async (id: string, png: string, arms: Arms) =>
  set(await api.wearSkin(id, png, arms));
export const wearCape = async (id: string, cape: string | null) =>
  set(await api.wearCape(id, cape));
export const signOut = async (id: string) => set(await api.signOut(id));

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export const accountsNow = () => now;
export const useAccounts = () => useSyncExternalStore(subscribe, () => now);
/** The account in use, if the player is signed in. */
export const inUse = ({ accounts, current }: api.AccountList) =>
  accounts.find((account) => account.id === current);
