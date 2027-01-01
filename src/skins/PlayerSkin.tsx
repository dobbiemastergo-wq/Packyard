import { type FormEvent, useState } from "react";
import { Dialog, Problem } from "../ui";
import * as api from "./api";

/** Copies the skin that a player wears now. */
export function PlayerSkin(props: {
  onClose: () => void;
  onFound: (skin: api.WornSkin) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await props.onFound(await api.playerSkin(name));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  }

  return (
    <Dialog title="Copy a player's skin" onClose={props.onClose}>
      <form onSubmit={(e) => void submit(e)}>
        <label>
          Player name
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            maxLength={25}
            spellCheck={false}
            autoFocus
          />
        </label>
        <p>Type your own name to start from the skin you wear now.</p>
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons" data-keep={busy || undefined}>
          <button type="button" onClick={props.onClose}>
            Cancel
          </button>
          <button className="primary" disabled={busy || !name.trim()}>
            {busy ? "Looking…" : "Copy skin"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
