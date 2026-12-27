import { useCallback, useEffect, useRef, useState } from "react";
import type { Notice } from "../App";
import type { Pack, SearchHit, SearchPage } from "../api";
import { JobProgress } from "../downloads/DownloadList";
import { downloads, useJobs } from "../downloads/downloads";
import { isActive } from "../downloads/queue";
import type { World } from "../history/api";
import { Glyph } from "../icons";
import { openLink } from "../modPage/api";
import { FilterChoices, SearchTools } from "../search/FilterTools";
import { useFilter } from "../search/filters";
import "../trying/trying.css";
import { Dialog, Icon, Problem } from "../ui";
import * as api from "./api";

/** The data packs in one world, and those on Modrinth to add. */
export function DataPacks(props: {
  pack: Pack;
  world: World;
  onRemove: (dataPack: api.DataPack) => void;
  /** Only for when this isn't on screen any more, because it covers the notices. */
  onNotice: (notice: Notice) => void;
}) {
  const { pack, world } = props;
  const { minecraft } = pack;
  const [have, setHave] = useState<api.DataPack[] | null>(null);
  const [message, setMessage] = useState<Notice | null>(null);
  const [text, setText] = useState("");
  const [page, setPage] = useState<SearchPage | null>(null);
  const [searching, setSearching] = useState(true);
  const filtering = useFilter("datapack");
  const { filter } = filtering;
  const jobs = useJobs();

  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => void (shown.current = false);
  }, []);
  const say = (notice: Notice) => (shown.current ? setMessage : props.onNotice)(notice);
  const fail = useCallback((e: unknown) => setMessage({ text: String(e), bad: true }), []);

  const refresh = useCallback(
    () => api.listDataPacks(pack.id, world.folder).then(setHave, fail),
    [pack.id, world.folder, fail],
  );
  useEffect(() => void refresh(), [refresh]);

  // Search shortly after typing stops, and ignore answers that arrive too late.
  useEffect(() => {
    let current = true;
    setSearching(true);
    const timer = setTimeout(() => {
      api
        .searchDataPacks(text, minecraft, filter, 0)
        .then((result) => current && setPage(result))
        .catch((error) => current && fail(error))
        .finally(() => current && setSearching(false));
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text, minecraft, filter, fail]);

  async function more() {
    if (!page) return;
    setSearching(true);
    try {
      const next = await api.searchDataPacks(text, minecraft, filter, page.hits.length);
      setPage((now) =>
        // The search may have changed while this was loading.
        now === page ? { ...next, hits: [...page.hits, ...next.hits] } : now,
      );
    } catch (error) {
      fail(error);
    } finally {
      setSearching(false);
    }
  }

  const keyOf = (project: string) => `data pack ${world.folder}/${project}`;
  function add({ project_id, title, icon_url }: SearchHit) {
    setMessage(null);
    downloads.run({
      label: `Adding ${title} to ${world.name}`,
      pack,
      icon: icon_url,
      key: keyOf(project_id),
      work: (onStep) => api.addDataPack(pack.id, world.folder, project_id, onStep),
      done: async (added) => {
        const also = added.also_added.length ? `, with ${added.also_added.join(" and ")}` : "";
        const result = [`Added ${title}${also}. It works the next time you open ${world.name}.`];
        say({ text: [...result, ...added.notes].join(" ") });
        await refresh();
      },
      failed: (error) => say({ text: String(error), bad: true }),
    });
  }

  return (
    <>
      <p>
        A data pack changes only this world. It can change it for good, so make a backup first if
        you're not sure.
      </p>
      {message && (
        <p className={message.bad ? "error" : "good"} role={message.bad ? "alert" : "status"}>
          <Problem text={message.text} />
        </p>
      )}
      {have && have.length > 0 && (
        <>
          <h3>In this world</h3>
          <ul className="list" aria-label="In this world">
            {have.map((dataPack) => (
              <li key={dataPack.file}>
                <Icon url={dataPack.icon_url} title={dataPack.title} />
                <div className="what">
                  <Title title={dataPack.title} project={dataPack.project_id} onError={fail} />
                  <span>
                    {[dataPack.version, !dataPack.on && "Switched off in the game"]
                      .filter(Boolean)
                      .join(" · ") || "Not from Modrinth"}
                  </span>
                </div>
                <button
                  className="remove"
                  aria-label={`Remove ${dataPack.title}`}
                  title="Remove"
                  onClick={() => props.onRemove(dataPack)}
                >
                  <Glyph name="bin" />
                </button>
              </li>
            ))}
          </ul>
          <h3>Add more</h3>
        </>
      )}
      <div className="search-row">
        <div className="search">
          <Glyph name="search" />
          <input
            type="search"
            aria-label="Search data packs"
            placeholder={`Search data packs for ${minecraft}`}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <SearchTools filtering={filtering} />
      </div>
      <FilterChoices filtering={filtering} />
      {page?.hits.length === 0 && !searching && (
        <p>
          No data packs found for this Minecraft version
          {filtering.count > 0 && " with these filters"}.
        </p>
      )}
      <ul className="list" aria-busy={searching} aria-label="On Modrinth">
        {page?.hits.map((hit) => {
          const job = jobs.find(
            (j) =>
              isActive(j) && j.task.pack?.id === pack.id && j.task.key === keyOf(hit.project_id),
          );
          const added = have?.some((dataPack) => dataPack.project_id === hit.project_id);
          return (
            <li key={hit.project_id}>
              <Icon url={hit.icon_url} title={hit.title} />
              <div className="what">
                <Title title={hit.title} project={hit.project_id} onError={fail} />
                <span className="description">{hit.description}</span>
                {job && <JobProgress job={job} />}
              </div>
              <button
                className={added ? "" : "primary"}
                aria-label={`${added ? "Added" : "Add"} ${hit.title}`}
                disabled={added || job !== undefined}
                onClick={() => add(hit)}
              >
                {added ? "Added" : job ? "Adding…" : "Add"}
              </button>
            </li>
          );
        })}
      </ul>
      {page && page.hits.length < page.total_hits && (
        <button className="more" disabled={searching} onClick={() => void more()}>
          {searching ? "Loading…" : "Show more"}
        </button>
      )}
    </>
  );
}

function Title(props: {
  title: string;
  project: string | null;
  onError: (error: unknown) => void;
}) {
  const { title, project } = props;
  if (!project) return <strong>{title}</strong>;
  const url = `https://modrinth.com/datapack/${project}`;
  return (
    <button
      className="title-link"
      title="Open its page on Modrinth"
      onClick={() => void openLink(url).catch(props.onError)}
    >
      {title}
    </button>
  );
}

export function RemoveDataPack(props: {
  pack: Pack;
  world: World;
  dataPack: api.DataPack;
  onRemoved: () => void;
  onClose: () => void;
}) {
  const { pack, world, dataPack } = props;
  const [backUp, setBackUp] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function remove() {
    setBusy(true);
    setError("");
    try {
      await api.removeDataPack(pack.id, world.folder, dataPack.file, backUp);
      props.onRemoved();
      props.onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <Dialog title={`Remove ${dataPack.title}?`} onClose={() => !busy && props.onClose()}>
      <div className="removal">
        <p>
          It goes out of {world.name}. What it already changed may stay, and things that it added
          can disappear.
        </p>
        <label>
          <input
            type="checkbox"
            checked={backUp}
            disabled={busy}
            onChange={(e) => setBackUp(e.target.checked)}
          />
          <span>Back up this world first</span>
        </label>
      </div>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button disabled={busy} onClick={props.onClose}>
          Cancel
        </button>
        <button className="danger" disabled={busy} onClick={() => void remove()}>
          {busy ? "Removing…" : "Remove"}
        </button>
      </div>
    </Dialog>
  );
}
