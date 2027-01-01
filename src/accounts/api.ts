import { invoke } from "@tauri-apps/api/core";
import type { Arms, WornSkin } from "../skins/api";

export interface Account {
  id: string;
  name: string;
  arms: Arms;
  /** The PNG of the skin they wear, as base64. */
  skin: string | null;
  /** The capes that the account owns. */
  capes: Cape[];
  /** Why it can't be used until the player does something about it. */
  problem: "sign_in" | "not_owned" | null;
}

export interface Cape {
  id: string;
  name: string;
  /** A PNG as base64, if it could be loaded. */
  image: string | null;
  worn: boolean;
}

export interface AccountList {
  accounts: Account[];
  /** The id of the account in use. There is one whenever there are accounts. */
  current: string | null;
}

export const listAccounts = () => invoke<AccountList>("list_accounts");
/** Opens the browser, and takes until the player is done there. */
export const signIn = () => invoke<AccountList>("sign_in");
export const cancelSignIn = () => invoke<void>("cancel_sign_in");
/** Gets the newest name and skin of the account in use. */
export const refreshAccount = () => invoke<AccountList>("refresh_account");
export const chooseAccount = (id: string) => invoke<AccountList>("choose_account", { id });
/** Gets the skin and capes as they are now. */
export const lookAtAccount = (id: string) => invoke<AccountList>("look_at_account", { id });
/** The skin as it is now, or null if there is none. */
export const wornSkin = (id: string) => invoke<WornSkin | null>("worn_skin", { id });
export const wearSkin = (id: string, png: string, arms: Arms) =>
  invoke<AccountList>("wear_skin", { id, png, arms });
/** Null wears none. */
export const wearCape = (id: string, cape: string | null) =>
  invoke<AccountList>("wear_cape", { id, cape });
export const signOut = (id: string) => invoke<AccountList>("sign_out", { id });
