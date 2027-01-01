import { type Account, wornSkin } from "../accounts/api";
import { listSkins, saveSkin, type Skin } from "./api";
import { sameLook } from "./pixels";
import { decode, encode } from "./png";

type Look = Pick<Skin, "png" | "arms">;

/** The skins that look like this one, with the same arms. */
export async function likeThis(worn: Look, skins: Skin[]): Promise<Skin[]> {
  const pixels = await decode(worn);
  const same = await Promise.all(
    skins.map(async (skin) => {
      if (skin.arms !== worn.arms) return false;
      // One that can't be read is not the same.
      const other = await decode(skin).catch(() => null);
      return other !== null && sameLook(pixels, other);
    }),
  );
  return skins.filter((_, i) => same[i]);
}

/** The last skin that was added by itself, so that it stays away once deleted. */
const added = (account: Account) => `added-skin:${account.id}`;
let before: Promise<unknown> = Promise.resolve();

/**
 * Saves the skin that an account wears now with the player's own skins, so that
 * wearing another one loses nothing. Gives null if it is there already.
 */
export function keepWorn(account: Account): Promise<Skin | null> {
  return inTurn(() => keep(account));
}

/** The same when the page opens, except for a skin that the player deleted since. */
export function addWorn(account: Account): Promise<Skin | null> {
  return inTurn(() => keep(account, localStorage.getItem(added(account))));
}

/** One at a time, as two at once would both save it. */
function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const mine = before.then(work, work);
  before = mine;
  return mine;
}

async function keep(account: Account, deleted?: string | null): Promise<Skin | null> {
  const worn = await wornSkin(account.id);
  if (!worn || worn.png === deleted) return null;
  const pixels = await decode(worn);
  const { skins } = await listSkins();
  if ((await likeThis(worn, skins)).length) return null;
  const taken = new Set(skins.map((skin) => skin.name));
  const usual = `${account.name}'s skin`;
  let name = usual;
  for (let n = 2; taken.has(name); n++) name = `${usual} ${n}`;
  const kept = await saveSkin(null, name, worn.arms, encode(pixels));
  localStorage.setItem(added(account), worn.png);
  return kept;
}
