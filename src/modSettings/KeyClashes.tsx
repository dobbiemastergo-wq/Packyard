import { useEffect, useRef, useState } from "react";
import type { Pack } from "../api";
import { Icon, Problem } from "../ui";
import * as api from "./api";
import { keyOf, readableKey } from "./keys";

const FINE = "keys-fine";
const nameOf = (clash: api.KeyClash) =>
  [clash.key, ...clash.uses.map((use) => use.id).sort()].join(" ");

/** The clashes that the player is happy with, in every pack. */
const fine = (): string[] => {
  try {
    return JSON.parse(localStorage.getItem(FINE) ?? "[]") as string[];
  } catch {
    return [];
  }
};
export const unsettled = (keys: api.Keys | null) => {
  const settled = fine();
  return (keys?.clashes ?? []).filter((clash) => !settled.includes(nameOf(clash)));
};

/** Keys that two mods use, with another key for one of them. */
export function KeyClashes(props: {
  pack: Pack;
  keys: api.Keys | null;
  onKeys: (keys: api.Keys) => void;
}) {
  const { keys } = props;
  const [, setSettled] = useState(0);
  const [asking, setAsking] = useState<string | null>(null);
  const [error, setError] = useState("");
  const clashes = unsettled(keys);
  if (!keys || !clashes.length) return null;

  async function change(use: api.KeyUse, from: string, to: string) {
    setAsking(null);
    setError("");
    try {
      props.onKeys(await api.changeKey(props.pack.id, use.id, from, to));
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <section className="key-clashes" aria-label="Keys that two mods use">
      <h2>{clashes.length === 1 ? "Two mods use the same key" : "Mods that use the same key"}</h2>
      <p>
        One press can then do both. Give one of them another key, or leave it if it works for you.
      </p>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <ul>
        {clashes.map((clash) => (
          <li key={nameOf(clash)}>
            <div className="key-clash">
              <kbd>{readableKey(clash.key)}</kbd>
              <button
                className="quiet"
                onClick={() => {
                  localStorage.setItem(FINE, JSON.stringify([...fine(), nameOf(clash)]));
                  setSettled((count) => count + 1);
                  props.onKeys({ ...keys });
                }}
              >
                Leave it
              </button>
            </div>
            {clash.uses.map((use) => (
              <div key={use.id} className="key-use">
                <Icon url={use.icon_url} title={use.title} />
                <div className="what">
                  <strong>{use.name}</strong>
                  <span>{use.title}</span>
                </div>
                {asking === use.id ? (
                  <PressKey
                    used={keys.used}
                    onKey={(to) => void change(use, clash.key, to)}
                    onClose={() => setAsking(null)}
                  />
                ) : (
                  <button
                    aria-label={`Change the key of ${use.name}`}
                    onClick={() => setAsking(use.id)}
                  >
                    Change key
                  </button>
                )}
              </div>
            ))}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Waits for the next key, and only takes one that does nothing yet. */
function PressKey(props: { used: string[]; onKey: (key: string) => void; onClose: () => void }) {
  const [problem, setProblem] = useState("");
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => button.current?.focus(), []);
  return (
    <button
      ref={button}
      className="pressing"
      aria-live="polite"
      onBlur={props.onClose}
      onKeyDown={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (e.code === "Escape") return props.onClose();
        const key = keyOf(e.code);
        if (!key) setProblem("The game doesn't know that key");
        else if (props.used.includes(key)) setProblem(`${readableKey(key)} is in use, try another`);
        else props.onKey(key);
      }}
    >
      {problem || "Press a key"}
    </button>
  );
}
