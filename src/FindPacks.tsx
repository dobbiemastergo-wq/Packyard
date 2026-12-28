import { useEffect, useLayoutEffect, useRef, useState } from "react";
import * as api from "./api";
import "./findPacks.css";
import type { ExpectPack } from "./App";
import { type Run, runWith, useInstalls } from "./downloads/newPacks";
import { FromCollection } from "./favourites/FromCollection";
import { Glyph } from "./icons";
import { FoundPage } from "./modPage/FoundPage";
import { HitFacts } from "./modPage/MakerLink";
import { MakerPage } from "./modPage/MakerPage";
import type { Viewing } from "./modPage/ModPage";
import { OpenPage } from "./modPage/OpenPage";
import { type Destination, titleOf } from "./modPage/pages";
import * as packsApi from "./packsApi";
import { JobProgress } from "./downloads/DownloadList";
import { FilterChoices, SearchTools } from "./search/FilterTools";
import { useFilter } from "./search/filters";
import { PublicServers } from "./servers/PublicServers";
import { Icon } from "./ui";

/** Where to start looking, when the player already said what for. */
export interface FindStart {
  text?: string;
  /** A collection on Modrinth. */
  link?: string;
  /** Something whose page opens first. */
  page?: Destination;
  /** The pack that it was opened from, to go back to. */
  from?: api.Pack;
}

export function FindPacks(props: {
  start: FindStart;
  packs: api.Pack[];
  onBack: () => void;
  onOpenPack: (id: string) => void;
  /** Opens the page of a mod in a pack. */
  onVisit: (pack: string, page: Viewing) => void;
  expectPack: ExpectPack;
  onError: (error: unknown) => void;
}) {
  const { onError } = props;
  const [tab, setTab] = useState<"modrinth" | "servers" | "collection" | "app">(
    props.start.link ? "collection" : "modrinth",
  );
  const [versions, setVersions] = useState<string[]>([]);
  const [appPacks, setAppPacks] = useState<packsApi.AppPack[]>([]);

  useEffect(() => {
    packsApi.otherPacks().then(setAppPacks, onError);
    // Without the list, searching every version still works.
    api.minecraftVersions().then(setVersions, () => {});
  }, [onError]);

  const run = runWith(props.expectPack);

  // Pages lead to other pages, and going back leads to the one before.
  const { page, from } = props.start;
  const [pages, setPages] = useState<Destination[]>(page ? [page] : []);
  const viewing = pages.at(-1);
  const scrolled = useRef(0);
  function go(to: Destination) {
    if (pages.length === 0) scrolled.current = window.scrollY;
    setPages([...pages, to]);
  }
  // A page starts at its top, and going back returns to the same place in the list.
  useLayoutEffect(() => {
    window.scrollTo(0, viewing ? 0 : scrolled.current);
  }, [viewing]);
  const before = pages.at(-2);
  const toPack = !before && from;
  const opened = {
    back: before ? titleOf(before) : toPack ? toPack.name : "Find packs",
    onBack: () => (toPack ? props.onOpenPack(toPack.id) : setPages(pages.slice(0, -1))),
    onGo: go,
    onError,
  };

  return (
    // The rest is hidden behind a page, not gone, so a search is still there afterwards.
    <div className={viewing ? "behind-page" : undefined}>
      {viewing &&
        ("maker" in viewing ? (
          <MakerPage key={pages.length} maker={viewing.maker} {...opened} />
        ) : (
          <FoundPage
            key={pages.length}
            subject={viewing}
            packs={props.packs}
            run={run}
            onVisit={props.onVisit}
            {...opened}
          />
        ))}
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        Your packs
      </button>
      <h1>Find packs</h1>
      <div className="tabs page-tabs">
        <button aria-pressed={tab === "modrinth"} onClick={() => setTab("modrinth")}>
          On Modrinth
        </button>
        <button aria-pressed={tab === "servers"} onClick={() => setTab("servers")}>
          Servers
        </button>
        <button aria-pressed={tab === "collection"} onClick={() => setTab("collection")}>
          From a collection
        </button>
        {appPacks.length > 0 && (
          <button aria-pressed={tab === "app"} onClick={() => setTab("app")}>
            From other launchers ({appPacks.length})
          </button>
        )}
      </div>
      {/* Kept while the other tab shows, so the search is still there after a look around. */}
      <div hidden={tab !== "modrinth"}>
        <OnModrinth
          run={run}
          versions={versions}
          text={props.start.text ?? ""}
          onGo={go}
          onError={onError}
        />
      </div>
      {tab === "servers" && <PublicServers run={run} onError={onError} />}
      {tab === "collection" && (
        <FromCollection
          link={props.start.link ?? ""}
          versions={versions}
          expectPack={props.expectPack}
        />
      )}
      {tab === "app" && <FromApp packs={appPacks} mine={props.packs} run={run} />}
    </div>
  );
}

function OnModrinth(props: {
  run: Run;
  versions: string[];
  /** What to search for at first. */
  text: string;
  onGo: (to: Destination) => void;
  onError: (error: unknown) => void;
}) {
  const installing = useInstalls();
  const { onError, versions } = props;
  const [text, setText] = useState(props.text);
  const [minecraft, setMinecraft] = useState<string | null>(null);
  const [page, setPage] = useState<api.SearchPage | null>(null);
  const [searching, setSearching] = useState(true);
  const filtering = useFilter("modpack");
  const { filter } = filtering;

  // Search shortly after typing stops, and ignore answers that arrive too late.
  useEffect(() => {
    let current = true;
    setSearching(true);
    const timer = setTimeout(() => {
      packsApi
        .searchModpacks(text, minecraft, filter, 0)
        .then((result) => current && setPage(result))
        .catch((error) => current && onError(error))
        .finally(() => current && setSearching(false));
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text, minecraft, filter, onError]);

  async function more() {
    if (!page) return;
    setSearching(true);
    try {
      const next = await packsApi.searchModpacks(text, minecraft, filter, page.hits.length);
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
      <div className="search-row">
        <div className="search">
          <Glyph name="search" />
          <input
            type="search"
            aria-label="Search modpacks"
            placeholder="Search modpacks on Modrinth"
            value={text}
            onChange={(e) => setText(e.target.value)}
            autoFocus
          />
        </div>
        <select
          aria-label="Minecraft version"
          value={minecraft ?? ""}
          onChange={(e) => setMinecraft(e.target.value || null)}
        >
          <option value="">Any Minecraft version</option>
          {versions.map((v) => (
            <option key={v}>{v}</option>
          ))}
        </select>
        <SearchTools filtering={filtering} />
      </div>
      <FilterChoices filtering={filtering} />
      {page?.hits.length === 0 && !searching && <p className="none">No modpacks found.</p>}
      <ul className="list" aria-busy={searching}>
        {page?.hits.map((hit) => {
          const job = installing(hit.project_id);
          return (
            <li key={hit.project_id}>
              <Icon url={hit.icon_url} title={hit.title} />
              <div className="what">
                <OpenPage
                  title={hit.title}
                  onOpen={() =>
                    props.onGo({ ...hit, project: hit.project_id, kind: "modpack", minecraft })
                  }
                />
                <span className="description">{hit.description}</span>
                {job ? (
                  <JobProgress job={job} />
                ) : (
                  <span>
                    <HitFacts hit={hit} onMaker={(maker) => props.onGo({ maker })} />
                  </span>
                )}
              </div>
              <button
                className="primary"
                aria-label={`Install ${hit.title}`}
                disabled={job !== undefined}
                onClick={() =>
                  props.run({
                    label: `Installing ${hit.title}`,
                    key: hit.project_id,
                    icon: hit.icon_url,
                    work: (onStep) => packsApi.installModpack(hit.project_id, minecraft, null, onStep),
                  })
                }
              >
                {job ? "Installing…" : "Install"}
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

function FromApp(props: { packs: packsApi.AppPack[]; mine: api.Pack[]; run: Run }) {
  const copying = useInstalls();
  const apps = [...new Set(props.packs.map((pack) => pack.app))];
  return (
    <>
      <p className="none">
        This copies a pack with its worlds and settings. The one in the other launcher stays as it
        is.
      </p>
      {apps.map((app) => (
        <section key={app} className="other-launcher" aria-label={packsApi.otherApps[app]}>
          <h2>{packsApi.otherApps[app]}</h2>
          <ul className="list">
            {props.packs
              .filter((pack) => pack.app === app)
              .map((pack) => (
                <AppPackRow
                  key={pack.folder}
                  pack={pack}
                  copied={props.mine.some(
                    (own) =>
                      own.name === pack.name &&
                      own.minecraft === pack.minecraft &&
                      own.loader === pack.loader,
                  )}
                  job={copying(`${app}/${pack.folder}`)}
                  run={props.run}
                />
              ))}
          </ul>
        </section>
      ))}
    </>
  );
}

function AppPackRow(props: {
  pack: packsApi.AppPack;
  /** Packyard has a pack like it, most likely an earlier copy. */
  copied: boolean;
  job: ReturnType<ReturnType<typeof useInstalls>>;
  run: Run;
}) {
  const { pack, job } = props;
  return (
    <li>
      <Icon url={null} title={pack.name} />
      <div className="what">
        <strong>{pack.name}</strong>
        {job ? (
          <JobProgress job={job} />
        ) : (
          <span>
            {pack.loader ? api.loaderNames[pack.loader] : "Minecraft"} {pack.minecraft}
            {/* Packs can share a name, but never a folder. */}
            {pack.folder !== pack.name && ` · folder ${pack.folder}`}
            {props.copied && " · already in your packs"}
          </span>
        )}
      </div>
      {pack.loader ? (
        <button
          className={props.copied ? undefined : "primary"}
          aria-label={`Copy ${pack.name}`}
          disabled={job !== undefined}
          onClick={() =>
            props.run({
              label: `Copying ${pack.name}`,
              key: `${pack.app}/${pack.folder}`,
              work: (onStep) => packsApi.bringOver(pack, onStep),
            })
          }
        >
          {job ? "Copying…" : props.copied ? "Copy again" : "Copy"}
        </button>
      ) : (
        <span className="no-loader">Unknown mod loader</span>
      )}
    </li>
  );
}
