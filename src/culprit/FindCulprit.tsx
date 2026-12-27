import { useCallback, useEffect, useRef, useState } from "react";
import type { Notice } from "../App";
import { loaderNames, type Pack } from "../api";
import { Cover } from "../Cover";
import { listWorlds, type World } from "../history/api";
import { size } from "../history/words";
import { Glyph } from "../icons";
import { PlayButton } from "../PlayButton";
import { Dialog, Icon, Problem, Progress } from "../ui";
import * as api from "./api";
import "./culprit.css";
import { explanation, headline, names } from "./words";

/** The search in a pack. It is `undefined` until that is known. */
export function useSearch(id: string, onError: (error: unknown) => void) {
  const [search, setSearch] = useState<api.Search | null | undefined>(undefined);
  const refresh = useCallback(async () => {
    try {
      setSearch(await api.currentSearch(id));
    } catch (error) {
      onError(error);
    }
  }, [id, onError]);
  useEffect(() => void refresh(), [refresh]);
  return { search, setSearch, refresh };
}

type Searching = ReturnType<typeof useSearch>;

export function StartSearch(props: { pack: Pack; searching: Searching; onClose: () => void }) {
  const { pack, searching, onClose } = props;
  const [worlds, setWorlds] = useState<World[]>([]);
  const [world, setWorld] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    listWorlds(pack.id).then(
      (all) => setWorlds(all.filter((w) => w.here)),
      (e) => setError(String(e)),
    );
  }, [pack.id]);

  async function start() {
    setBusy(true);
    setError("");
    try {
      searching.setSearch(await api.startSearch(pack.id, world || null));
      onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
      // It may have started, and only have failed to get the first try ready.
      void searching.refresh();
    }
  }

  return (
    <Dialog title="Find the broken mod" onClose={() => !busy && onClose()}>
      <p>
        Some mods go off, you play, and you say if it still happens. After a few tries only the
        broken mod is left.
      </p>
      <label className="culprit-world">
        Try it in
        <select value={world} disabled={busy} onChange={(e) => setWorld(e.target.value)}>
          <option value="">A new test world</option>
          {worlds.map((w) => (
            <option key={w.folder} value={w.folder}>
              A copy of {w.name} ({size(w.size)})
            </option>
          ))}
        </select>
      </label>
      <p className="culprit-safe">
        <Glyph name="check" />
        Your own worlds are put away until you're done, because a world can lose things when mods
        are off. Test worlds are thrown away after every try.
      </p>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button disabled={busy} onClick={onClose}>
          Cancel
        </button>
        <button className="primary" disabled={busy} onClick={() => void start()}>
          {busy ? "Getting ready…" : "Start"}
        </button>
      </div>
    </Dialog>
  );
}

interface SearchProps {
  pack: Pack;
  search: api.Search;
  searching: Searching;
  onChange: (pack: Pack) => void;
  onBack: () => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

/** Takes the place of the pack's page for as long as the search goes on. */
export function CulpritSearch(props: SearchProps) {
  const { pack } = props;
  return (
    <>
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        Your packs
      </button>
      <section className="feature compact">
        <Cover id={pack.id} />
        <div className="feature-body">
          <div>
            <h1>{pack.name}</h1>
            <p>
              Minecraft {pack.minecraft} · {loaderNames[pack.loader]} {pack.loader_version}
            </p>
          </div>
        </div>
      </section>
      <Steps {...props} />
    </>
  );
}

function Steps(props: SearchProps) {
  const { pack, search, searching } = props;
  const [busy, setBusy] = useState("");
  const heading = useRef<HTMLHeadingElement>(null);

  async function work(label: string, job: () => Promise<void>) {
    setBusy(label);
    try {
      await job();
      heading.current?.focus();
    } catch (error) {
      props.onError(error);
      await searching.refresh();
    } finally {
      setBusy("");
    }
  }

  const next = (job: () => Promise<api.Search>) =>
    void work("Getting the next try ready", async () => searching.setSearch(await job()));
  const answer = (given: api.Answer) => next(() => api.answerSearch(pack.id, given));
  const end = (switchOff: boolean) =>
    void work("Putting everything back", async () => {
      const off = [...search.found, ...search.dependents];
      props.onChange(await api.endSearch(pack.id, switchOff));
      searching.setSearch(null);
      props.onNotice({
        text: switchOff
          ? `${names(off)} ${off.length === 1 ? "is" : "are"} off. Everything else is back as it was.`
          : "Everything is back as it was",
      });
    });

  if (busy) return <Progress label={busy} step={null} />;
  if (search.ending || !search.ready) {
    return (
      <section className="culprit">
        <h2>{search.ending ? "Not everything is back yet" : "The next try isn't ready yet"}</h2>
        <p>Close Minecraft and any window that shows this pack's folder.</p>
        <div className="buttons">
          {!search.ending && (
            <button onClick={() => end(false)}>Stop and put everything back</button>
          )}
          <button
            className="primary"
            onClick={() => (search.ending ? end(search.switch_off) : next(() => api.resumeSearch(pack.id)))}
          >
            Try again
          </button>
        </div>
      </section>
    );
  }

  const done = search.step === "found" || search.step === "not_a_mod";
  const canSwitchOff = done && search.found.length > 0;
  return (
    <section className="culprit">
      <div className="culprit-top">
        <span>{done ? `Done after ${search.played} ${search.played === 1 ? "try" : "tries"}` : `Try ${search.played + 1}`}</span>
        {search.played > 0 && (
          <button className="quiet" onClick={() => next(() => api.undoAnswer(pack.id))}>
            <Glyph name="undo" />
            Change my last answer
          </button>
        )}
      </div>
      {!done && (
        <progress
          aria-label="How far the search is"
          value={search.played}
          max={search.played + search.left}
        />
      )}
      <div>
        <h2 ref={heading} tabIndex={-1}>
          {headline(search)}
        </h2>
        <p>{explanation(search)}</p>
      </div>

      {done ? (
        <>
          <Mods mods={search.found} />
          <Mods mods={search.one_of} />
          {search.dependents.length > 0 && (
            <p>
              {names(search.dependents)} {search.dependents.length === 1 ? "needs" : "need"} it, so{" "}
              {search.dependents.length === 1 ? "that goes" : "those go"} off too.
            </p>
          )}
          <div className="buttons">
            <button className={canSwitchOff ? "" : "primary"} onClick={() => end(false)}>
              {canSwitchOff ? "Leave it on" : "Put everything back"}
            </button>
            {canSwitchOff && (
              <button className="primary" onClick={() => end(true)}>
                Switch {search.found.length + search.dependents.length === 1 ? "it" : "them"} off
              </button>
            )}
          </div>
        </>
      ) : (
        <>
          <ol className="culprit-steps">
            <li>
              <div>
                <strong>Play</strong>
                <span>
                  {search.world
                    ? `Use the copy of ${search.world}. It's the only world there.`
                    : "Make a new world if you need one."}
                </span>
              </div>
              <PlayButton pack={pack} onNotice={props.onNotice} onError={props.onError} />
            </li>
            <li>
              <div>
                <strong>Does it still happen?</strong>
                <span>Close Minecraft first.</span>
              </div>
              <div className="buttons">
                <button onClick={() => answer("happens")}>Yes, still broken</button>
                <button onClick={() => answer("fine")}>No, it's fine</button>
                <button className="quiet" onClick={() => answer("other")}>
                  Something else went wrong
                </button>
              </div>
            </li>
          </ol>
          <details>
            <summary>Off for this try ({search.off.length})</summary>
            <Mods mods={search.off} />
          </details>
          <button className="quiet culprit-stop" onClick={() => end(false)}>
            Stop and put everything back
          </button>
        </>
      )}
    </section>
  );
}

function Mods({ mods }: { mods: api.SearchedMod[] }) {
  if (mods.length === 0) return null;
  return (
    <ul className="culprit-mods">
      {mods.map((m, i) => (
        <li key={i}>
          <Icon url={m.icon_url} title={m.title} />
          <strong>{m.title}</strong>
        </li>
      ))}
    </ul>
  );
}
