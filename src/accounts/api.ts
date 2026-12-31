import { invoke } from "@tauri-apps/api/core";
import type { Arms } from "../skins/api";

export interface Account {
  id: string;
  name: string;
  arms: Arms;
  /** The PNG of the skin they wear, as base64. */
  skin: string | null;
  /** Why it can't be used until the player does something about it. */
  problem: "sign_in" | "not_owned" | null;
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
export const signOut = (id: string) => invoke<AccountList>("sign_out", { id });
