import { useEffect, useRef, useState } from "react";
import type { Notice, ToPlay } from "./App";
import * as api from "./api";
import { downloads, useJobs } from "./downloads/downloads";
import { changing, type Task } from "./downloads/queue";
import { Glyph } from "./icons";
import { backUpPlayed } from "./history/api";
import { LowMemory } from "./LowMemory";
import { lookNow, stopped, usePlaying } from "./playing";
import { checkMemory, type MemoryCheck } from "./settings/api";
import { Confirm, Dialog } from "./ui";
import { playWorld } from "./worlds/api";

const playKey = (id: string) => `play ${id}`;

/**
 * Most of the time this takes a moment. The first time with a mod loader can take
 * minutes, and then it's in the download list. Worlds are backed up first.
 */
export function prepareToPlay<T>(pack: api.Pack, task: Pick<Task<T>, "work" | "done">) {
  return downloads.run({
    label: `Getting ${pack.name} ready to play`,
    key: playKey(pack.id),
    hide: "at first",
    work: async (onStep) => {
      const problem = await backUpPlayed(pack.id, "before", onStep);
      return { problem, result: await task.work(onStep) };
    },
    done: async ({ problem, result }) => {
      lookNow();
      await task.done?.(result);
      // No reason not to play, but the player has to know.
      if (problem) downloads.onFailure(`${problem} You can still play.`);
    },
  });
}

/**
 * What comes before playing: a warning if the PC is low on memory, and closing the
 * official launcher, because it only reads its list once.
 */
export function useLauncher(pack: api.Pack, onError: (error: unknown) => void) {
  const [next, setNext] = useState<(() => void) | null>(null);
  const [low, setLow] = useState<{ memory: MemoryCheck; ask: () => Promise<void> } | null>(null);
  const [busy, setBusy] = useState(false);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  }
  /**
   * Does nothing if the player changes their mind at one of the questions. The
   * launcher may stay open for only the pack itself, if it knows that already.
   */
  const whenClosed = (go: () => void, only: "the pack" | "a place" = "a place") =>
    run(async () => {
      const ask = async () => {
        if (await api.canCloseLauncher(only === "the pack" ? pack.id : null)) setNext(() => go);
        else go();
      };
      // If it can't be checked, that is no reason not to play.
      const memory = await checkMemory(pack.id).catch(() => null);
      if (memory && !memory.enough) setLow({ memory, ask });
      else await ask();
    });
  const close = (go: () => void) =>
    run(async () => {
      setNext(null);
      await api.closeLauncher();
      go();
    });

  const question = low ? (
    <LowMemory
      pack={pack}
      memory={low.memory}
      onPlay={() => {
        setLow(null);
        void run(low.ask);
      }}
      onClose={() => setLow(null)}
    />
  ) : next && (
    <Dialog title="Close the Minecraft Launcher?" onClose={() => setNext(null)}>
      <p>It can't pick up {pack.name} while it's open. Close it now? It opens again by itself.</p>
      <div className="buttons">
        <button onClick={() => setNext(null)}>Cancel</button>
        <button className="primary" onClick={() => void close(next)}>
          Close it and play
        </button>
      </div>
    </Dialog>
  );
  return { busy, whenClosed, question };
}

export const startingText = "Minecraft is starting. That can take a minute.";

/**
 * What to do in the official launcher to go straight to a world or a server. Without an
 * installation to pick, the game started by itself.
 */
export const pickText = (installation: string) =>
  `The Minecraft Launcher is opening. Pick “${installation}” next to its Play button, then press Play.`;

const placeNotice = (installation: string | null): Notice =>
  installation === null
    ? { text: startingText }
    : { text: pickText(installation), stay: true };

/** What to tell the player after pressing Play. */
function playNotice(pack: api.Pack, played: api.Played): Notice {
  switch (played) {
    case "started":
      return { text: startingText };
    case "started_offline":
      return {
        text: "Minecraft is starting without signing you in, as that didn't work. You can't join servers now.",
        stay: true,
      };
    case "launcher":
      return {
        text: `The Minecraft Launcher is opening with ${pack.name} selected. Just press Play there.`,
        stay: true,
      };
    case "launcher_was_open":
      return {
        text: `The Minecraft Launcher was open already. Pick “${pack.name}” next to its Play button if it isn't selected, then press Play.`,
        stay: true,
      };
  }
}

/** For a list of worlds or servers, which each have their own button to play. */
export function useStraightTo(
  pack: api.Pack,
  messages: { onNotice: (notice: Notice) => void; onError: (error: unknown) => void },
) {
  const launcher = useLauncher(pack, messages.onError);
  const jobs = useJobs();
  const [mine, setMine] = useState(0);
  const busy = launcher.busy || jobs.some((job) => job.id === mine);

  const start = (work: Task<string | null>["work"]) =>
    void launcher.whenClosed(() =>
      setMine(
        prepareToPlay(pack, {
          work,
          done: (installation) => messages.onNotice(placeNotice(installation)),
        }),
      ),
    );
  return { busy, change: changing(jobs, pack.id), start, question: launcher.question };
}

/** Starts the pack or hands it to the official launcher, and shows when its game is running. */
export function PlayButton(props: {
  pack: api.Pack;
  /** Play it right away, as a shortcut asks for. */
  play?: ToPlay | null;
  /** Only a small round button, for in a list of packs. */
  small?: boolean;
  onPlay?: () => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack } = props;
  const playing = usePlaying(pack.id);
  const [busy, setBusy] = useState(false);
  const launcher = useLauncher(pack, props.onError);
  const jobs = useJobs();
  const change = changing(jobs, pack.id);
  const preparing = jobs.find((job) => job.task.key === playKey(pack.id));
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => void (shown.current = false);
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      props.onError(error);
    } finally {
      setBusy(false);
    }
  }

  const play = (world: string | null) =>
    run(async () => {
      // The game would start with half of a change, or keep it from finishing.
      await downloads.until(() => !changing(downloads.jobs, pack.id));
      // Someone who went elsewhere doesn't expect a game anymore.
      if (!shown.current) return;
      await launcher.whenClosed(() => {
        prepareToPlay(pack, {
          work: async (onStep) =>
            world === null
              ? playNotice(pack, await api.play(pack.id, onStep))
              : placeNotice(await playWorld(pack.id, world, onStep)),
          done: props.onNotice,
        });
      }, world === null ? "the pack" : "a place");
    });
  /** The game was asked to close and didn't. */
  const [stuck, setStuck] = useState(false);
  useEffect(() => {
    if (!playing) setStuck(false);
  }, [playing]);
  const stop = () =>
    run(async () => {
      if (await api.stop(pack.id)) stopped(pack.id);
      else setStuck(true);
    });
  const force = () => {
    setStuck(false);
    void run(async () => {
      await api.forceStop(pack.id);
      stopped(pack.id);
    });
  };
  const question = stuck && playing && (
    <Confirm
      title="Force close Minecraft?"
      text="Minecraft hasn't closed. It may still be loading or saving your world. If it's frozen, you can force it to close, but anything it hasn't saved is lost."
      action="Force close"
      onConfirm={force}
      onClose={() => setStuck(false)}
    />
  );

  // Once is enough: every shortcut opens the page anew.
  const started = useRef(false);
  async function start() {
    if (!props.play || started.current) return;
    started.current = true;
    props.onPlay?.();
    const running = await api.playing().catch((): string[] => []);
    const already = downloads.jobs.some((job) => job.task.key === playKey(pack.id));
    if (!already && !running.includes(pack.id)) await play(props.play.world);
  }
  useEffect(() => void start(), [props.play]);

  if (playing && props.small) {
    return (
      <>
        <button
          className="play-small"
          aria-label={`Stop ${pack.name}`}
          title={busy ? "Stopping…" : "Playing now. Click to stop."}
          disabled={busy}
          onClick={() => void stop()}
        >
          <Glyph name="stop" />
        </button>
        {question}
      </>
    );
  }
  if (playing) {
    return (
      <>
        <span className="playing" role="status">
          Playing
        </span>
        <button className="big" disabled={busy} onClick={() => void stop()}>
          <Glyph name="stop" />
          {busy ? "Stopping…" : "Stop"}
        </button>
        {question}
      </>
    );
  }
  const starting = busy || launcher.busy;
  let text = "Play";
  if (busy && change) text = "Starts after download…";
  else if (starting || preparing) text = "Getting ready…";
  if (props.small) {
    return (
      <>
        <button
          className="primary play-small"
          aria-label={text === "Play" ? `Play ${pack.name}` : `${pack.name}: ${text}`}
          title={text}
          disabled={starting || preparing !== undefined}
          onClick={() => void play(null)}
        >
          <Glyph name="play" />
        </button>
        {launcher.question}
      </>
    );
  }
  return (
    <>
      <button
        className="primary big"
        disabled={starting || preparing !== undefined}
        title={busy ? change?.task.label : undefined}
        onClick={() => void play(null)}
      >
        <Glyph name="play" />
        {text}
      </button>
      {launcher.question}
    </>
  );
}
