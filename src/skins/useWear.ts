import { useState } from "react";
import type { Notice } from "../App";
import { inUse, useAccounts, wearSkin } from "../accounts/accounts";
import type { Account } from "../accounts/api";
import type { Arms, Skin } from "./api";
import { keepWorn } from "./keepWorn";

export interface Wear {
  /** Nothing if nobody is signed in. */
  account: Account | undefined;
  busy: boolean;
  /** Puts a skin on the account, after saving the one it replaces. */
  put: (name: string, png: string, arms: Arms) => Promise<void>;
}

export function useWear(props: {
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
  /** The skin that was worn before, when it wasn't saved yet. */
  onKept: (skin: Skin) => void;
}): Wear {
  const account = inUse(useAccounts());
  const [busy, setBusy] = useState(false);
  return {
    account,
    busy,
    async put(name, png, arms) {
      if (!account) return;
      setBusy(true);
      try {
        const kept = await keepWorn(account);
        if (kept) props.onKept(kept);
        await wearSkin(account.id, png, arms);
        const saved = kept ? ` Your old skin is saved as ${kept.name}.` : "";
        props.onNotice({
          text: `${account.name} wears ${name} now.${saved} If you're playing, join again to see it.`,
        });
      } catch (error) {
        props.onError(error);
      } finally {
        setBusy(false);
      }
    },
  };
}
