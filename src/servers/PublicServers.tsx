import { useEffect, useState } from "react";
import { JobProgress } from "../downloads/DownloadList";
import { type Run, useInstalls } from "../downloads/newPacks";
import { Glyph } from "../icons";
import { Icon } from "../ui";
import * as api from "./api";

const count = new Intl.NumberFormat("en-GB");

/** Who is on it, and what it is played with. */
export function about({ players, content }: api.PublicServer) {
  const played =
    content.kind === "modpack" ? `Modpack: ${content.name}` : `Minecraft ${content.minecraft}`;
  return players === null ? played : `${count.format(players)} playing · ${played}`;
}

export function PublicServers({ run, onError }: { run: Run; onError: (error: unknown) => void }) {
  const installing = useInstalls();
  const [text, setText] = useState("");
  const [page, setPage] = useState<api.ServerPage | null>(null);
  const [searching, setSearching] = useState(true);

  // Search shortly after typing stops, and ignore answers that arrive too late.
  useEffect(() => {
    let current = true;
    setSearching(true);
    const timer = setTimeout(() => {
      api
        .publicServers(text, 0)
        .then((result) => current && setPage(result))
        .catch((error) => current && onError(error))
        .finally(() => current && setSearching(false));
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text, onError]);

  async function more() {
    if (!page) return;
    setSearching(true);
    try {
      const next = await api.publicServers(text, page.next);
      setPage((now) =>
        // The search may have changed while this was loading.
        now === page ? { ...next, hits: [...page.hits, ...next.hits] } : now,
      );
    } catch (error) {
      onError(error);
    } finally {
      setSearching(false);
    }
  }

  return (
    <>
      <p className="none">
        Adding a server makes a pack with what it needs, and the server in its list. These are the
        servers listed on Modrinth.
      </p>
      <div className="search-row">
        <div className="search">
          <Glyph name="search" />
          <input
            type="search"
            aria-label="Search servers"
            placeholder="Search servers"
            value={text}
            onChange={(e) => setText(e.target.value)}
            autoFocus
          />
        </div>
      </div>
      {page?.hits.length === 0 && !searching && <p className="none">No servers found.</p>}
      <ul className="list" aria-busy={searching}>
        {page?.hits.map((server) => {
          const key = `server/${server.project_id}`;
          const job = installing(key);
          return (
            <li key={server.project_id}>
              <Icon url={server.icon_url} title={server.name} />
              <div className="what">
                <strong>{server.name}</strong>
                <span className="description">{server.summary}</span>
                {job ? <JobProgress job={job} /> : <span>{about(server)}</span>}
              </div>
              <button
                className="primary"
                aria-label={`Add ${server.name}`}
                disabled={job !== undefined}
                onClick={() =>
                  run({
                    label: `Adding ${server.name}`,
                    key,
                    icon: server.icon_url,
                    work: (onStep) => api.addPublicServer(server, onStep),
                  })
                }
              >
                {job ? "Adding…" : "Add"}
              </button>
            </li>
          );
        })}
      </ul>
      {page && page.next < page.total_hits && (
        <button className="more" disabled={searching} onClick={() => void more()}>
          {searching ? "Loading…" : "Show more"}
        </button>
      )}
    </>
  );
}
