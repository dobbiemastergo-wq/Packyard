import { useState } from "react";
import type { Notice } from "../App";
import { inUse, useAccounts, wearSkin } from "../accounts/accounts";
import type { Account } from "../accounts/api";
import type { Arms } from "./api";

export interface Wear {
  /** Nothing if nobody is signed in. */
  account: Account | undefined;
  busy: boolean;
  /** Puts a skin on the account. */
  put: (name: string, png: string, arms: Arms) => Promise<void>;
}

export function useWear(props: {
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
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
        await wearSkin(account.id, png, arms);
        props.onNotice({
          text: `${account.name} wears ${name} now. If you're playing, join again to see it.`,
        });
      } catch (error) {
        props.onError(error);
      } finally {
        setBusy(false);
      }
    },
  };
}
