import { useEffect, useMemo, useState } from "react";
import type { Notice } from "./App";
import * as api from "./api";
import "./content.css";
import * as content from "./contentApi";
import { ContentRow } from "./ContentRow";
import { FavouriteList } from "./favourites/FavouriteList";
import { Glyph } from "./icons";
import type { MakerRef } from "./modPage/api";
import { HitFacts } from "./modPage/MakerLink";
import type { Viewing } from "./modPage/ModPage";
import { FilterChoices, SearchTools } from "./search/FilterTools";
import { useFilter } from "./search/filters";
import { useAddContent } from "./useAddContent";

interface Props {
  pack: api.Pack;
  onChange: (pack: api.Pack) => void;
  /** Asks before it removes the file. */
  onRemove: (file: api.PackFile) => void;
  onOpen: (page: Viewing) => void;
  onMaker: (maker: MakerRef) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

export function FindMods(props: Props) {
  // Without a mod loader, only resource packs do something.
  const kinds = props.pack.loader === "vanilla" ? (["resourcepack"] as const) : content.allKinds;
  const [picked, setPicked] = useState<content.Kind | "favourites">("mod");
  const favourites = picked === "favourites";
  const kind = kinds.find((k) => k === picked) ?? kinds[0];
  return (
    <>
      <div className="tabs kinds" role="group" aria-label="What to find">
        {kinds.map((k) => (
          <button key={k} aria-pressed={!favourites && k === kind} onClick={() => setPicked(k)}>
            {content.kinds[k].title}
          </button>
        ))}
        <button aria-pressed={favourites} onClick={() => setPicked("favourites")}>
          Favourites
        </button>
      </div>
      {favourites ? <FavouriteList {...props} /> : <Results key={kind} kind={kind} {...props} />}
    </>
  );
}

/** A search on Modrinth, also for the add-ons of one mod. */
export function Results(
  props: Props & { kind: content.Kind; addonTo?: { project: string; title: string } },
) {
  const { pack, kind, onError } = props;
  const [text, setText] = useState("");
  const [page, setPage] = useState<api.SearchPage | null>(null);
  const [searching, setSearching] = useState(true);
  const filtering = useFilter(kind);
  const addonTo = props.addonTo?.project;
  const filter = useMemo(
    () => ({ ...filtering.filter, addon_to: addonTo }),
    [filtering.filter, addonTo],
  );
  const { adding, start, question } = useAddContent(props);
  const { minecraft, loader } = pack;
  const many = props.addonTo ? `add-ons for ${props.addonTo.title}` : content.kinds[kind].many;

  // Search shortly after typing stops, and ignore answers that arrive too late.
  useEffect(() => {
    let current = true;
    setSearching(true);
    const timer = setTimeout(() => {
      content
        .searchContent(kind, text, { minecraft, loader }, filter, 0)
        .then((result) => current && setPage(result))
        .catch((error) => current && onError(error))
        .finally(() => current && setSearching(false));
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [kind, text, minecraft, loader, filter, onError]);

  async function more() {
    if (!page) return;
    setSearching(true);
    try {
      const next = await content.searchContent(kind, text, pack, filter, page.hits.length);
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
            aria-label={`Search ${many}`}
            placeholder={`Search ${!props.addonTo && kind === "mod" ? `${api.loaderNames[loader]} mods` : many} for ${minecraft} on Modrinth`}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <SearchTools filtering={filtering} />
      </div>
      <FilterChoices filtering={filtering} />
      {page?.hits.length === 0 && !searching && (
        <p className="none">
          No {many} found for this Minecraft version{kind === "mod" && " and loader"}
          {filtering.count > 0 && " with these filters"}.
        </p>
      )}
      <ul className="list" aria-busy={searching}>
        {page?.hits.map((hit) => (
          <ContentRow
            key={hit.project_id}
            {...props}
            item={{ ...hit, kind }}
            description={hit.description}
            facts={<HitFacts hit={hit} onMaker={props.onMaker} />}
            adding={adding(hit.project_id)}
            onAdd={(onTrial) => void start(hit, onTrial)}
          />
        ))}
      </ul>
      {page && page.hits.length < page.total_hits && (
        <button className="more" disabled={searching} onClick={() => void more()}>
          {searching ? "Loading…" : "Show more"}
        </button>
      )}
      {question}
    </>
  );
}
