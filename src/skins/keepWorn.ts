import { type Account, wornSkin } from "../accounts/api";
import { listSkins, saveSkin, type Skin } from "./api";
import { sameLook } from "./pixels";
import { decode, encode } from "./png";

/**
 * Saves the skin that an account wears now with the player's own skins, so that
 * wearing another one loses nothing. Gives null if it is there already.
 */
export async function keepWorn(account: Account): Promise<Skin | null> {
  const worn = await wornSkin(account.id);
  if (!worn) return null;
  const pixels = await decode(worn);
  const { skins } = await listSkins();
  for (const { png } of skins) {
    // One that can't be read is not the same.
    const other = await decode({ png, arms: worn.arms }).catch(() => null);
    if (other && sameLook(pixels, other)) return null;
  }
  const taken = new Set(skins.map((skin) => skin.name));
  const usual = `${account.name}'s skin`;
  let name = usual;
  for (let n = 2; taken.has(name); n++) name = `${usual} ${n}`;
  return saveSkin(null, name, worn.arms, encode(pixels));
}
