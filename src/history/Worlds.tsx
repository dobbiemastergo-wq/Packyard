import { useCallback, useEffect, useState } from "react";
import type { Pack } from "../api";
import { useJobs } from "../downloads/downloads";
import { changing } from "../downloads/queue";
import { Glyph } from "../icons";
import { useLauncher, useStraightTo } from "../PlayButton";
import { Progress } from "../ui";
import { playWorld } from "../worlds/api";
import { FromLauncher } from "../worlds/FromLauncher";
import { WithFriends } from "../worlds/WithFriends";
import { WorldDialog } from "../worlds/WorldDialog";
import { WorldIcon } from "../worlds/WorldIcon";
import * as api from "./api";
import { type SectionProps, useFresh } from "./HistoryPage";
import { size, when } from "./words";

export function Worlds(
  props: SectionProps & { onChange: (pack: Pack) => void; onAddMap: () => void },
) {
  const { pack, onNotice, onError } = props;
  const load = useCallback(() => api.listWorlds(pack.id), [pack.id]);
  const [worlds, refresh, waits] = useFresh(load, onError, `worlds ${pack.id}`);
  const [openFolder, setOpenFolder] = useState<string | null>(null);
  const [withFriends, setWithFriends] = useState<api.World | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [theirs, setTheirs] = useState<api.LauncherWorld[]>([]);
  const [choosing, setChoosing] = useState(false);
  useEffect(() => {
    let current = true;
    // Without the official launcher there is nothing to offer.
    api.launcherWorlds(pack.id).then((found) => current && setTheirs(found), () => {});
    return () => void (current = false);
  }, [pack.id, pack.minecraft]);
  const straight = useStraightTo(pack, props);
  const launcher = useLauncher(pack, onError);
  const change = changing(useJobs(), pack.id);
  const waiting = busy !== null || straight.busy || launcher.busy || change !== undefined;

  async function work(label: string, job: () => Promise<string>) {
    setOpenFolder(null);
    setBusy(label);
    try {
      onNotice({ text: await job() });
    } catch (error) {
      onError(error);
    } finally {
      setBusy(null);
      void refresh();
    }
  }

  const open = worlds?.find((w) => w.folder === openFolder);
  const here = worlds?.filter((w) => w.here) ?? [];
  const gone = worlds?.filter((w) => !w.here) ?? [];

  const list = (some: api.World[]) => (
    <ul className="list world-list">
      {some.map((world) => (
        <li key={world.folder}>
          <WorldIcon
            pack={pack.id}
            folder={world.folder}
            name={world.name}
            lastPlayed={world.last_played}
            gone={!world.here}
          />
          <div className="what">
            <strong>{world.name}</strong>
            <span>
              {[
                world.mode,
                // Only worth a look when it isn't the pack's own.
                world.minecraft && world.minecraft !== pack.minecraft && `Minecraft ${world.minecraft}`,
                size(world.size),
                world.last_played !== null && `Played ${when(world.last_played)}`,
              ]
                .filter(Boolean)
                .join(" · ")}
            </span>
          </div>
          {world.can_play && (
            <button
              aria-label={`Play ${world.name}`}
              disabled={waiting}
              title={change?.task.label}
              onClick={() => straight.start((onStep) => playWorld(pack.id, world.folder, onStep))}
            >
              <Glyph name="play" />
              Play
            </button>
          )}
          {world.for_friends && (
            <button
              aria-label={`Play ${world.name} with friends`}
              disabled={waiting}
              title={change?.task.label}
              onClick={() => setWithFriends(world)}
            >
              With friends
            </button>
          )}
          <button
            className={world.here ? "quiet" : undefined}
            aria-label={`${world.here ? "More for" : "Bring back"} ${world.name}`}
            disabled={busy !== null}
            onClick={() => setOpenFolder(world.folder)}
          >
            {world.here ? "More" : "Bring back"}
          </button>
        </li>
      ))}
    </ul>
  );

  return (
    <section className={waits ? "history-section waits" : "history-section"}>
      <div className="worlds-heading">
        <h2>Worlds</h2>
        <div className="buttons">
          {theirs.length > 0 && (
            <button title="Copy worlds that you made without Packyard" onClick={() => setChoosing(true)}>
              From normal Minecraft
            </button>
          )}
          <button title="A zip or folder with a world in it" onClick={props.onAddMap}>
            <Glyph name="import" />
            Add a map
          </button>
        </div>
      </div>
      {busy && <Progress label={busy} step={null} />}
      {here.length > 0 && list(here)}
      {here.length > 0 && !here.some((w) => w.can_play) && (
        <p>Going straight to a world from here needs Minecraft 1.20 or newer.</p>
      )}
      {worlds && here.length === 0 && (
        <p className="none">Worlds you make in this pack show up here. You can also drag a downloaded map onto this
          window: a zip, or its folder.</p>
      )}
      {gone.length > 0 && (
        <>
          <p>No longer in this pack, but there is still a backup:</p>
          {list(gone)}
        </>
      )}
      {open && (
        <WorldDialog
          key={open.folder}
          pack={pack}
          world={open}
          work={work}
          onRefresh={() => void refresh()}
          onNotice={onNotice}
          onClose={() => setOpenFolder(null)}
        />
      )}
      {choosing && (
        <FromLauncher
          pack={pack}
          worlds={theirs}
          onAdded={() => void refresh()}
          onNotice={onNotice}
          onClose={() => setChoosing(false)}
        />
      )}
      {withFriends && (
        <WithFriends
          pack={pack}
          world={withFriends}
          whenClosed={launcher.whenClosed}
          onChange={props.onChange}
          onNotice={onNotice}
          onClose={() => setWithFriends(null)}
        />
      )}
      {straight.question}
      {launcher.question}
    </section>
  );
}
