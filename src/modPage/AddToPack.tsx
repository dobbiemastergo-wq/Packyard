import { useEffect, useState } from "react";
import { loaderNames, type Pack } from "../api";
import { type Kind, kinds } from "../contentApi";
import { type Item, whichFit } from "../favourites/api";
import { lastPack } from "../lastPack";
import { Dialog } from "../ui";

/** Asks which pack something goes in. */
export function AddToPack(props: {
  item: Item & { kind: Kind };
  packs: Pack[];
  onChoose: (pack: Pack) => void;
  onClose: () => void;
}) {
  const { item, packs } = props;
  /** By Minecraft version and mod loader. Without an answer, the player can still try. */
  const [fits, setFits] = useState<Record<string, boolean>>({});
  const target = ({ minecraft, loader }: Pack) =>
    `${item.kind === "mod" ? loaderNames[loader] : "Minecraft"} ${minecraft}`;

  useEffect(() => {
    let current = true;
    for (const [key, pack] of new Map(packs.map((p) => [target(p), p]))) {
      whichFit([item], pack.minecraft, pack.loader).then(
        (ids) => current && setFits((all) => ({ ...all, [key]: ids.length > 0 })),
        () => {},
      );
    }
    return () => {
      current = false;
    };
  }, []);

  // The one the player is busy with comes first.
  const recent = lastPack();
  const ordered = [...packs].sort((a, b) => Number(b.id === recent) - Number(a.id === recent));
  return (
    <Dialog title={`Add ${item.title} to which pack?`} onClose={props.onClose}>
      {packs.length === 0 && (
        <p>You have no packs yet. Make one first, and then add this {one(item.kind)} to it.</p>
      )}
      <ul className="which-pack">
        {ordered.map((pack) => {
          const has = pack.files.some((f) => f.project_id === item.project_id);
          const unavailable = fits[target(pack)] === false;
          return (
            <li key={pack.id}>
              <button disabled={has || unavailable} onClick={() => props.onChoose(pack)}>
                <strong>{pack.name}</strong>
                <span>
                  {has
                    ? "Already in this pack"
                    : `${unavailable ? "No version for " : ""}${target(pack)}`}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
      </div>
    </Dialog>
  );
}

const one = (kind: Kind) => kinds[kind].many.replace(/s$/, "");
