import { useCallback, useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { isOn, kindOf, neededBy, switchFiles } from "../contentApi";
import type { Related } from "../modPage/api";
import { Status } from "../ui";
import { useAddContent } from "../useAddContent";
import * as api from "./api";
import "./crash.css";
import { explanation, type Fix, fixes, headline, movedVersion } from "./words";

/** The page hears this when a game that it was showing has stopped. */
export const GAME_ENDED = "game-ended";

/** How the last game crashed, if it did. */
export function useCrash(pack: Pack | undefined, onError: (error: unknown) => void) {
  const [found, setFound] = useState<{ pack: string; crash: api.Crash | null } | null>(null);
  const id = pack?.id;

  const refresh = useCallback(async () => {
    if (!id) return;
    try {
      setFound({ pack: id, crash: await api.lastCrash(id) });
    } catch (error) {
      onError(error);
    }
  }, [id, onError]);

  // The game runs outside the app, so look again when the player comes back.
  useEffect(() => {
    void refresh();
    const again = () => void refresh();
    window.addEventListener("focus", again);
    window.addEventListener(GAME_ENDED, again);
    return () => {
      window.removeEventListener("focus", again);
      window.removeEventListener(GAME_ENDED, again);
    };
  }, [refresh, pack]);

  const crash = found?.pack === id ? (found?.crash ?? null) : null;
  return { crash, refresh };
}

export type Crashing = ReturnType<typeof useCrash>;

const hasMods = (pack: Pack) => pack.files.some((f) => kindOf(f) === "mod" && isOn(f));

/** Fixes that this pack can have. */
const possible = (pack: Pack, crash: api.Crash) =>
  fixes(crash).filter((fix) => fix.do !== "find" || hasMods(pack));

/** Explains the last crash on top of the pack, whatever tab is open. */
export function CrashReport(props: {
  pack: Pack;
  crashing: Crashing;
  disabled: boolean;
  /** Whether there is a setup from a game that didn't crash to go back to. */
  worked: boolean;
  onWorked: () => void;
  /** Fixes that other parts of the page do. */
  onUndo: (backup: NonNullable<api.Crash["undo"]>) => void;
  onCheckUpdates: () => void;
  onFindMod: () => void;
  onAddMore: () => void;
  onSettings: () => void;
  onMemory: () => void;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, onError } = props;
  const { crash, refresh } = props.crashing;
  const [busy, setBusy] = useState(false);
  const adding = useAddContent({ ...props, kind: "mod" });

  // Undefined until it is known.
  const [missing, setMissing] = useState<Related | null | undefined>(undefined);
  const cause = crash?.cause;
  const [by, id] = cause?.kind === "missing" && !cause.off ? [cause.by, cause.id] : [];
  useEffect(() => {
    if (!by || !id) return;
    let current = true;
    setMissing(undefined);
    // Without internet the player can still look for it later.
    api.missingMod(pack.id, by, id).then(
      (found) => current && setMissing(found),
      () => current && setMissing(null),
    );
    return () => void (current = false);
  }, [pack.id, by, id]);

  if (!crash) return null;

  async function run(work: () => Promise<void>) {
    setBusy(true);
    try {
      await work();
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  }

  const file = (mod: api.CrashMod) => pack.files.find((f) => f.path === mod.path);
  const alongWith = (mod: api.CrashMod) => {
    const own = file(mod);
    return own ? neededBy(pack, [own]) : [];
  };
  const names = (titles: string[]) => new Intl.ListFormat("en-GB").format(titles);

  const flip = (mod: api.CrashMod, on: boolean) =>
    run(async () => {
      const others = on ? [] : alongWith(mod);
      const paths = [mod.path, ...others.map((f) => f.path)];
      const { pack: after, also } = await switchFiles(pack.id, paths, on);
      const all = [mod.title, ...others.map((f) => f.title), ...also];
      props.onChange(after);
      props.onNotice({
        text: `${names(all)} ${all.length === 1 ? "is" : "are"} ${on ? "on" : "off"}. Press Play to try again.`,
      });
    });

  const give = (memory: number) =>
    run(async () => {
      await api.giveMemory(pack.id, memory);
      props.onMemory();
      await refresh();
      props.onNotice({ text: `${pack.name} may now use ${memory} GB. Press Play to try again.` });
    });

  const reset = (mod: api.CrashMod) =>
    run(async () => {
      await api.resetModSettings(pack.id, mod.path);
      await api.dismissCrash(pack.id, crash.at);
      await refresh();
      props.onNotice({
        text: `${mod.title} starts with fresh settings. Press Play to try again.`,
      });
    });

  const hide = () =>
    run(async () => {
      await api.dismissCrash(pack.id, crash.at);
      await refresh();
    });

  function button(fix: Fix): { text: string; onClick: () => void; waiting?: boolean } {
    switch (fix.do) {
      case "undo":
        return {
          text: crash && movedVersion(crash) ? "Undo version change" : "Undo last update",
          onClick: () => crash?.undo && props.onUndo(crash.undo),
        };
      case "add": {
        if (!missing) {
          const waiting = missing === undefined;
          return { text: waiting ? "Looking for it…" : "Look for it", waiting, onClick: props.onAddMore };
        }
        const { busy } = adding.adding(missing.id);
        return {
          text: busy ? `Adding ${missing.title}…` : `Add ${missing.title}`,
          waiting: busy,
          onClick: () => void adding.start({ ...missing, project_id: missing.id }),
        };
      }
      case "updates":
        return { text: "Check for updates", onClick: props.onCheckUpdates };
      case "find":
        return { text: "Find the broken mod", onClick: props.onFindMod };
      case "settings":
        return { text: "Open pack settings", onClick: props.onSettings };
      case "memory":
        return { text: `Give it ${fix.memory} GB`, onClick: () => void give(fix.memory) };
      case "reset":
        return { text: `Reset ${fix.mod.title}'s settings`, onClick: () => void reset(fix.mod) };
      case "on":
        return { text: `Switch ${fix.mod.title} on`, onClick: () => void flip(fix.mod, true) };
      case "off":
        return { text: `Switch ${fix.mod.title} off`, onClick: () => void flip(fix.mod, false) };
    }
  }

  const all = possible(pack, crash);
  const off = all.find((fix) => fix.do === "off");
  const others = off?.do === "off" ? alongWith(off.mod) : [];
  return (
    <section className="crash" aria-label="Crash">
      <div className="crash-top">
        <Status kind="bad" text="Crashed" />
        <button className="quiet" disabled={busy} onClick={() => void hide()}>
          Hide
        </button>
      </div>
      {adding.question}
      <h2>{headline(crash)}</h2>
      <p role="status">{explanation(crash)}</p>
      {off?.do === "off" && others.length > 0 && (
        <p>
          {names(others.map((f) => f.title))} {others.length === 1 ? "needs" : "need"}{" "}
          {off.mod.title}, so switching {off.mod.title} off switches{" "}
          {others.length === 1 ? "it" : "them"} off too.
        </p>
      )}
      {crash.details && (
        <details>
          <summary>Show the error</summary>
          <pre className="error-text">{crash.details}</pre>
        </details>
      )}
      <div className="buttons">
        {props.worked && (
          <button disabled={busy || props.disabled} onClick={props.onWorked}>
            Go back to when it worked
          </button>
        )}
        {all.map((fix, i) => {
          const { text, onClick, waiting } = button(fix);
          return (
            <button
              key={fix.do}
              className={i === 0 ? "primary" : ""}
              disabled={busy || waiting || props.disabled}
              onClick={onClick}
            >
              {text}
            </button>
          );
        })}
      </div>
    </section>
  );
}

/** Tells on the page with all packs that the last game crashed. */
export function CrashNote(props: {
  pack: Pack;
  onOpen: () => void;
  onError: (error: unknown) => void;
}) {
  const { crash } = useCrash(props.pack, props.onError);
  if (!crash) return null;
  return (
    <section className="crash-note" aria-label="Crash">
      <div>
        <Status kind="bad" text="Crashed" />
        <p>{explanation(crash)}</p>
      </div>
      <button onClick={props.onOpen}>Fix it</button>
    </section>
  );
}
