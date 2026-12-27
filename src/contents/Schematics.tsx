import { useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { size } from "../history/words";
import { Glyph } from "../icons";
import { Confirm, Dialog, Problem } from "../ui";
import * as api from "./api";

/** The building plans in a pack, for the mods that open them. */
export function Schematics(props: {
  pack: Pack;
  schematics: api.Schematic[];
  /** Whether only some are shown, because of a search. */
  searching: boolean;
  onChanged: () => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, schematics, onNotice, onError } = props;
  const [copying, setCopying] = useState<api.Schematic | null>(null);
  const [removing, setRemoving] = useState<api.Schematic | null>(null);
  if (props.searching && schematics.length === 0) return null;

  async function remove({ path, name }: api.Schematic) {
    setRemoving(null);
    try {
      await api.removeSchematic(pack.id, path);
      onNotice({ text: `Removed ${name}` });
    } catch (error) {
      onError(error);
    }
    props.onChanged();
  }

  return (
    <section className="content-group" aria-label="Schematics">
      <h2>
        Schematics <span>{schematics.length}</span>
      </h2>
      {schematics.length === 0 && (
        <p className="hint">Drag building plans onto this window to use them in this pack.</p>
      )}
      <ul className="list">
        {schematics.map((plan) => (
          <li key={plan.path}>
            <div className="what">
              <strong>{plan.name}</strong>
              <span>
                {size(plan.size)} ·{" "}
                {plan.mods.length ? `for ${plan.mods.join(" and ")}` : "no mod in this pack opens it"}
              </span>
            </div>
            <button aria-label={`Copy ${plan.name} to another pack`} onClick={() => setCopying(plan)}>
              Copy to…
            </button>
            <button
              className="remove"
              aria-label={`Remove ${plan.name}`}
              title="Remove"
              onClick={() => setRemoving(plan)}
            >
              <Glyph name="bin" />
            </button>
          </li>
        ))}
      </ul>
      {copying && (
        <CopyTo
          pack={pack}
          plan={copying}
          onNotice={onNotice}
          onError={onError}
          onClose={() => setCopying(null)}
        />
      )}
      {removing && (
        <Confirm
          title={`Remove ${removing.name}?`}
          text="It moves to the Recycle Bin."
          action="Remove"
          onConfirm={() => void remove(removing)}
          onClose={() => setRemoving(null)}
        />
      )}
    </section>
  );
}

function CopyTo(props: {
  pack: Pack;
  plan: api.Schematic;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
  onClose: () => void;
}) {
  const { pack, plan, onNotice, onError, onClose } = props;
  const [targets, setTargets] = useState<{ id: string; name: string }[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    api.schematicTargets(pack.id, plan.path).then(
      (found) => current && setTargets(found),
      (error) => current && onError(error),
    );
    return () => {
      current = false;
    };
  }, [pack.id, plan.path, onError]);

  async function copy(to: { id: string; name: string }) {
    try {
      await api.copySchematic(pack.id, plan.path, to.id);
      onNotice({ text: `Copied ${plan.name} to ${to.name}` });
      onClose();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Dialog title={`Copy ${plan.name}`} onClose={onClose}>
      {targets?.length === 0 ? (
        <p>None of your other packs has a mod that opens it.</p>
      ) : (
        <div className="chips" role="group" aria-label="Packs">
          {targets?.map((to) => (
            <button key={to.id} onClick={() => void copy(to)}>
              {to.name}
            </button>
          ))}
        </div>
      )}
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={onClose}>Cancel</button>
      </div>
    </Dialog>
  );
}
