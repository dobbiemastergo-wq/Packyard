import { useEffect, useState } from "react";
import type { Account } from "../accounts/api";
import type { Skin } from "./api";
import { likeThis } from "./keepWorn";

/** The ids of the skins that the account wears now: one, or also its copies. */
export function useWorn(account: Account | undefined, skins: Skin[] | null): string[] {
  const [worn, setWorn] = useState<string[]>([]);
  const { skin: png, arms } = account ?? {};
  useEffect(() => {
    let current = true;
    const found = png && arms && skins ? likeThis({ png, arms }, skins) : Promise.resolve([]);
    found.then(
      (same) => current && setWorn(same.map((skin) => skin.id)),
      () => current && setWorn([]),
    );
    return () => {
      current = false;
    };
  }, [png, arms, skins]);
  return worn;
}
