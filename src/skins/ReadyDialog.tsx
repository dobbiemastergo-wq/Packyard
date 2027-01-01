import { useMemo, useState } from "react";
import { Dialog } from "../ui";
import type { Arms, Skin } from "./api";
import { ArmChoice } from "./ArmChoice";
import { encode } from "./png";
import { draw, readyMade } from "./readyMade";
import { SkinPicture } from "./SkinView";

/** Skins that come with Packyard, to wear as they are or to paint on. */
export function ReadyMade(props: {
  onClose: () => void;
  onAdd: (skin: Skin) => Promise<void>;
  onError: (error: unknown) => void;
}) {
  const [arms, setArms] = useState<Arms>("classic");
  const skins = useMemo<Skin[]>(
    () =>
      readyMade.map((skin) => ({
        id: `ready-${skin.name}-${arms}`,
        name: skin.name,
        arms,
        png: encode(draw(skin, arms)),
      })),
    [arms],
  );
  const [busy, setBusy] = useState(false);

  return (
    <Dialog title="Ready-made skins" onClose={props.onClose}>
      <div className="skin-row">
        <span>Arms</span>
        <ArmChoice arms={arms} onChange={setArms} />
      </div>
      <div className="skin-grid ready-skins">
        {skins.map((skin) => (
          <button
            key={skin.name}
            className="card"
            disabled={busy}
            aria-label={`Add ${skin.name}`}
            onClick={() => {
              setBusy(true);
              void props.onAdd(skin).finally(() => setBusy(false));
            }}
          >
            <SkinPicture skin={skin} onError={props.onError} />
            <strong>{skin.name}</strong>
          </button>
        ))}
      </div>
      <div className="buttons" data-keep={busy || undefined}>
        <button onClick={props.onClose}>Close</button>
      </div>
    </Dialog>
  );
}
