import { useCallback } from "react";
import type { Pack } from "../api";
import { useFresh } from "../history/HistoryPage";
import { Glyph } from "../icons";
import { useStraightTo } from "../PlayButton";
import { ago } from "../servers/ago";
import { recentServers } from "../servers/api";
import { type Messages, ServerRow } from "../servers/Servers";
import { playWorld, type RecentWorld, recentWorlds } from "./api";
import { WorldIcon } from "./WorldIcon";

const MOST = 6;

function WorldRow(props: { pack: Pack; world: RecentWorld; about: string } & Messages) {
  const { pack, world } = props;
  const { busy, change, start, question } = useStraightTo(pack, props);
  return (
    <li>
      <WorldIcon
        pack={pack.id}
        folder={world.folder}
        name={world.name}
        lastPlayed={world.last_played}
      />
      <div className="what">
        <strong>{world.name}</strong>
        <span>{props.about}</span>
      </div>
      <button
        className="go"
        aria-label={`Play ${world.name}`}
        disabled={busy || change !== undefined}
        title={change?.task.label}
        onClick={() => start((onStep) => playWorld(pack.id, world.folder, onStep))}
      >
        <Glyph name="play" />
        {busy ? "Getting ready…" : "Play"}
      </button>
      {question}
    </li>
  );
}

/** The worlds and servers that were played last, in any pack. Null until that is known. */
export function usePlaces(packs: Pack[], onError: (error: unknown) => void) {
  const ids = packs.map((pack) => pack.id).join();
  const load = useCallback(async () => {
    const orNone = <T,>(places: Promise<T[]>) =>
      places.catch((error: unknown): T[] => {
        onError(error);
        return [];
      });
    const [worlds, servers] = await Promise.all([orNone(recentWorlds()), orNone(recentServers())]);
    return [
      ...worlds.map((world) => ({ ...world, world, server: null })),
      ...servers.map((server) => ({ ...server, world: null, server })),
    ].sort((a, b) => (b.last_played ?? 0) - (a.last_played ?? 0));
    // Also when a pack was added or deleted.
  }, [ids, onError]);
  return useFresh(load, onError, "played last")[0];
}

export function JumpBackIn(
  props: { packs: Pack[]; places: NonNullable<ReturnType<typeof usePlaces>> } & Messages,
) {
  const { packs, places, ...messages } = props;
  const rows = places
    .flatMap((place) => {
      const pack = packs.find((p) => p.id === place.pack_id);
      return pack ? [{ ...place, pack }] : [];
    })
    .slice(0, MOST);
  if (!rows.length) return null;
  return (
    <section aria-label="Jump back in">
      <div className="heading">
        <h2>Jump back in</h2>
      </div>
      <ul className="list jump-list">
        {rows.map(({ pack, world, server, last_played }) => {
          const about = `${pack.name} · ${ago(last_played ?? 0)}`;
          return world ? (
            <WorldRow
              key={`${pack.id}/${world.folder}`}
              {...{ pack, world, about }}
              {...messages}
            />
          ) : (
            <ServerRow
              key={`${pack.id} ${server.address}`}
              {...{ pack, server, about }}
              {...messages}
            />
          );
        })}
      </ul>
    </section>
  );
}
