import { useEffect, useState } from "react";
import type { Notice } from "../App";
import { listPacks, type Pack, type PackFile } from "../api";
import { neededBy } from "../contentApi";
import { downloads } from "../downloads/downloads";
import { size } from "../history/words";
import { Dialog, Problem, Status } from "../ui";
import * as api from "./api";
import { list, touched } from "./removal";
import "./trying.css";

/** Asks before a file is removed, or before a trial is undone. */
export function RemoveFile(props: {
  pack: Pack;
  /** One, or several that were selected together. */
  files: Pick<PackFile, "path" | "title">[];
  /** Ends a trial: what the mod brought goes too, and it only asks if there is something to know. */
  undo?: boolean;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
  onClose: () => void;
}) {
  const { pack, files, undo = false, onChange, onNotice, onError, onClose } = props;
  const [answer, setAnswer] = useState<{ along: boolean; removal: api.Removal } | null>(null);
  const [failed, setFailed] = useState("");
  /** Whether what needs the file goes too. */
  const [along, setAlong] = useState(true);
  const [withExtras, setWithExtras] = useState(true);
  /** Nothing until the player chooses. */
  const [backUp, setBackUp] = useState<boolean | null>(null);

  const several = files.length > 1;
  const name = several ? `${files.length} mods` : files[0].title;
  const chosen = files.map((f) => f.path);
  /** The same for the same files, also when the list is made again. */
  const key = chosen.join("\n");

  const found = answer?.removal ?? null;
  const checking = !failed && answer?.along !== along;
  const own = pack.files.filter((f) => chosen.includes(f.path));
  const needing = found?.dependents ?? neededBy(pack, own).map((f) => f.path);
  const titlesOf = (paths: string[]) =>
    paths.map((p) => pack.files.find((f) => f.path === p)?.title ?? p);
  const dependents = titlesOf(needing);
  const titles = titlesOf(found?.extras ?? []);
  const pathsToRemove = [
    ...chosen,
    ...(along ? needing : []),
    ...(withExtras ? (found?.extras ?? []) : []),
  ];

  function remove(saveWorlds: boolean) {
    onClose();
    const paths = pathsToRemove;
    const worlds = found && saveWorlds ? touched(found, paths).worlds : [];
    const folders = worlds.map((w) => w.folder);
    downloads.run({
      label: `Removing ${name}`,
      pack,
      hide: "at first",
      work: (onStep) => api.removeFiles(pack.id, paths, folders, onStep),
      done: (changed) => {
        onChange(changed);
        const more = paths.length - chosen.length;
        const others = more > 0 ? ` and ${more} more` : "";
        const saved = worlds.length ? ` ${list(worlds.map((w) => w.name))} backed up.` : "";
        onNotice({ text: `${undo ? "Undone. " : ""}Removed ${name}${others}.${saved}` });
      },
      failed: (error) => {
        onError(error);
        // Some of the files may be gone already.
        listPacks().then(
          (now) => {
            const changed = now.packs.find((p) => p.id === pack.id);
            if (changed) onChange(changed);
          },
          () => {},
        );
      },
    });
  }

  useEffect(() => {
    let current = true;
    api.checkRemoval(pack.id, chosen, along).then(
      (removal) => current && setAnswer({ along, removal }),
      (error) => current && setFailed(String(error)),
    );
    return () => {
      current = false;
    };
  }, [pack.id, key, along]);

  const nothingToAsk = undo && found?.worlds.length === 0 && dependents.length === 0;
  useEffect(() => {
    if (nothingToAsk) remove(false);
    // Only once, when it is clear that there is nothing to ask.
  }, [nothingToAsk]);

  const { worlds, loses } = found
    ? touched(found, pathsToRemove)
    : { worlds: [], loses: false };
  const saving = backUp ?? loses;
  const action = undo ? "Undo" : "Remove";
  return (
    <Dialog title={`${action} ${name}?`} onClose={onClose}>
      <div className="removal">
        {several && <p>{list(files.map((f) => f.title))}.</p>}
        {dependents.length > 0 && (
          <label>
            <input type="checkbox" checked={along} onChange={(e) => setAlong(e.target.checked)} />
            <span>Also remove {list(dependents)}, which won't work without {several ? "them" : "it"}.</span>
          </label>
        )}
        {!found && !failed && <p role="status">Checking your worlds…</p>}
        {failed && (
          <p className="error">
            Your worlds couldn't be checked. <Problem text={failed} />
          </p>
        )}
        {titles.length > 0 &&
          (undo ? (
            <p>Also removes {list(titles)}.</p>
          ) : (
            <label>
              <input
                type="checkbox"
                checked={withExtras}
                onChange={(e) => setWithExtras(e.target.checked)}
              />
              <span>Also remove {list(titles)}. Nothing else needs {titles.length > 1 ? "them" : "it"}.</span>
            </label>
          ))}
        {worlds.length > 0 && (
          <section>
            {loses ? (
              <Status kind="careful" text="Your worlds will lose things" />
            ) : (
              <strong>Your worlds</strong>
            )}
            <p>
              You played {list(worlds.map((w) => w.name))} with it.
              {loses && " Its blocks and items disappear there."}
            </p>
            <label>
              <input
                type="checkbox"
                checked={saving}
                onChange={(e) => setBackUp(e.target.checked)}
              />
              <span>
                Back up {worlds.length > 1 ? `these ${worlds.length} worlds` : "this world"} first (
                {size(worlds.reduce((sum, w) => sum + w.size, 0))})
              </span>
            </label>
          </section>
        )}
      </div>
      <div className="buttons">
        <button onClick={onClose}>
          Cancel
        </button>
        <button
          className="danger"
          disabled={checking}
          onClick={() => remove(saving)}
        >
          {action}
        </button>
      </div>
    </Dialog>
  );
}
