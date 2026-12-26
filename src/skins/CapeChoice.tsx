import { type FormEvent, useRef, useState } from "react";
import { Dialog } from "../ui";
import * as api from "./api";
import type { Pixels } from "./pixels";
import { decodeCape, readCape } from "./png";
import { capes } from "./readyMade";

export interface Cape {
  name: string;
  pixels: Pixels;
}

/** Tries a cape on the preview. It isn't part of the skin. */
export function CapeChoice(props: {
  cape: Cape | null;
  onChange: (cape: Cape | null) => void;
  onError: (error: unknown) => void;
}) {
  const { cape } = props;
  const [asking, setAsking] = useState(false);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const own = cape && !capes.some((c) => c.name === cape.name);

  function choose(value: string) {
    if (value === "file") return file.current?.click();
    if (value === "player") return setAsking(true);
    const found = capes.find((c) => c.name === value);
    props.onChange(found ? { name: found.name, pixels: found.pixels() } : null);
  }

  async function copy(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      const worn = await api.playerCape(name);
      props.onChange({ name: `${worn.name}'s cape`, pixels: await decodeCape(worn.png) });
      setAsking(false);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="skin-row">
      <span>Cape</span>
      <select
        aria-label="Try a cape"
        value={cape?.name ?? ""}
        onChange={(e) => choose(e.target.value)}
      >
        <option value="">None</option>
        {capes.map((c) => (
          <option key={c.name}>{c.name}</option>
        ))}
        {own && <option>{cape.name}</option>}
        <option value="file">From a file…</option>
        <option value="player">From a player…</option>
      </select>
      <input
        ref={file}
        type="file"
        accept="image/png"
        hidden
        onChange={(e) => {
          const chosen = e.target.files?.[0];
          e.target.value = "";
          if (!chosen) return;
          readCape(chosen).then(
            (pixels) => props.onChange({ name: chosen.name.replace(/\.png$/i, ""), pixels }),
            props.onError,
          );
        }}
      />
      {asking && (
        <Dialog title="Try a player's cape" onClose={() => setAsking(false)}>
          <form onSubmit={(e) => void copy(e)}>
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
            {error && (
              <p className="error" role="alert">
                {error}
              </p>
            )}
            <div className="buttons">
              <button type="button" onClick={() => setAsking(false)}>
                Cancel
              </button>
              <button className="primary" disabled={busy || !name.trim()}>
                {busy ? "Looking…" : "Try it on"}
              </button>
            </div>
          </form>
        </Dialog>
      )}
    </div>
  );
}
