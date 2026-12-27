import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { Notice } from "./App";
import { loaderNames, type Pack } from "./api";
import { downloads, useJob, waitingFor } from "./downloads/downloads";
import "./faster.css";
import { addFasterMods, type Faster, fasterMods } from "./fasterApi";
import { Glyph } from "./icons";
import { Dialog, Icon, Problem, Progress } from "./ui";

const KEY = "faster";

interface Props {
  pack: Pack;
  /** The menu that has the button, to close it. */
  menu?: string;
  onChange: (pack: Pack) => void;
  /** Called after a backup was made. */
  onBackup: () => void;
  onNotice: (notice: Notice) => void;
}

export function MakeFaster(props: Props) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button className="make-faster" popoverTarget={props.menu} popoverTargetAction="hide" onClick={() => setOpen(true)}>
        <Glyph name="bolt" />
        Make it faster
      </button>
      {/* Not inside the row of tabs, which has its own look for buttons. */}
      {open &&
        createPortal(<FasterMods {...props} onClose={() => setOpen(false)} />, document.body)}
    </>
  );
}

function FasterMods({ pack, onChange, onBackup, onNotice, onClose }: Props & { onClose: () => void }) {
  const [found, setFound] = useState<Faster | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const job = useJob(KEY, pack.id);
  const [error, setError] = useState("");

  useEffect(() => {
    const check = downloads.run({
      label: "Finding mods that fit",
      pack,
      check: true,
      hide: "after",
      key: KEY,
      work: (onStep) => fasterMods(pack.id, onStep),
      done: (result) => {
        setFound(result);
        setChosen(new Set(result.suggestions.map((s) => s.key)));
      },
      failed: (e) => setError(String(e)),
    });
    return () => downloads.cancel(check);
  }, [pack.id]);

  function toggle(key: string) {
    const next = new Set(chosen);
    if (!next.delete(key)) next.add(key);
    setChosen(next);
  }

  function add() {
    downloads.run({
      label: `Making ${pack.name} faster`,
      pack,
      work: (onStep) => addFasterMods(pack.id, [...chosen], onStep),
      done: ({ pack: faster }) => {
        onChange(faster);
        onBackup();
        onNotice({
          text: `Added ${chosen.size === 1 ? "1 mod" : `${chosen.size} mods`}. You can undo it under Updates.`,
        });
      },
    });
    onClose();
  }

  const some = found !== null && found.suggestions.length > 0;
  return (
    <Dialog title="Make it faster" onClose={onClose}>
      <div className="faster">
        {!found && !error && <Progress label={waitingFor(job) ?? "Finding mods that fit"} step={job?.step ?? null} />}
        {some && (
          <ul className="list">
            {found.suggestions.map((s) => (
              <li key={s.key}>
                <label>
                  <input
                    type="checkbox"
                    aria-label={s.title}
                    checked={chosen.has(s.key)}
                    onChange={() => toggle(s.key)}
                  />
                  <Icon url={s.icon_url} title={s.title} />
                  <span className="what">
                    <strong>{s.title}</strong>
                    <span className="description">{s.about}</span>
                    {s.also_adds.length > 0 && <span>Also adds {s.also_adds.join(", ")}</span>}
                  </span>
                </label>
              </li>
            ))}
          </ul>
        )}
        {found && !some && (
          <p>
            {found.have.length > 0
              ? "There is nothing more to add."
              : `No mods found for ${loaderNames[pack.loader]} ${pack.minecraft}.`}
          </p>
        )}
        {found && found.have.length > 0 && (
          <p className="have">
            <Glyph name="check" />
            In your pack: {found.have.join(", ")}
          </p>
        )}
        {found && found.left_out.length > 0 && (
          <details>
            <summary>Left out, because they clash ({found.left_out.length})</summary>
            <ul className="plain">
              {found.left_out.map((m) => (
                <li key={m.title}>
                  {m.title}: {m.reason}
                </li>
              ))}
            </ul>
          </details>
        )}
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
      </div>
      <div className="buttons">
        <button onClick={onClose}>
          {some ? "Cancel" : "Close"}
        </button>
        {some && (
          <button
            className="primary"
            disabled={chosen.size === 0}
            onClick={add}
          >
            Add {chosen.size} selected
          </button>
        )}
      </div>
    </Dialog>
  );
}
