import { useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { JobProgress } from "../downloads/DownloadList";
import { kinds } from "../contentApi";
import { openLink } from "../modPage/api";
import { Icon, Problem } from "../ui";
import { useAddContent } from "../useAddContent";
import { type CollectionNews, collectionNews, collectionSeen, type Item, stopFollowing } from "./api";
import { fileOf } from "../api";
import "./favourites.css";
import { newsText, waitingText } from "./words";

interface Props {
  pack: Pack;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

export type Followed = ReturnType<typeof useCollection>;

/** What was added to the collection that this pack follows, if it follows one. */
export function useCollection(pack: Pack, onError: (error: unknown) => void) {
  const [found, setFound] = useState<{ id: string; news: CollectionNews | null } | null>(null);
  const [skipped, setSkipped] = useState<ReadonlySet<string>>(new Set());

  // Again after a change of the pack, because that changes what is new and what fits.
  useEffect(() => {
    let current = true;
    collectionNews(pack.id).then(
      (news) => current && setFound({ id: pack.id, news }),
      // The rest of the page works without it.
      () => {},
    );
    return () => {
      current = false;
    };
  }, [pack.id, pack.minecraft, pack.loader, pack.files.length]);

  const news = found?.id === pack.id ? found.news : null;
  const offers = (news?.items ?? []).filter(
    (item) =>
      !skipped.has(item.project_id) && !fileOf(pack, item.project_id),
  );

  return {
    news,
    offers,
    skip(items: readonly Item[]) {
      const ids = items.map((i) => i.project_id);
      setSkipped((before) => new Set([...before, ...ids]));
      collectionSeen(pack.id, ids).catch(onError);
    },
    stop() {
      stopFollowing(pack.id).then(() => setFound(null), onError);
    },
  };
}

/** A line at the top of the pack when there is something to choose. */
export function CollectionBanner({ followed, onShow }: { followed: Followed; onShow: () => void }) {
  const { news, offers } = followed;
  if (!news || !offers.length) return null;
  return (
    <section className="collection-news" role="status">
      <p>{newsText(news.name, offers)}</p>
      <button onClick={onShow}>Have a look</button>
    </section>
  );
}

export function CollectionSection(props: Props & { followed: Followed }) {
  const { news, offers } = props.followed;
  if (!news) return null;
  return (
    <section className="update-section">
      <div className="update-heading">
        <div>
          <h2>From the collection {news.name}</h2>
          {!news.problem && (
            <p>
              {offers.length
                ? "These were added to it after you made this pack."
                : "Nothing new to add. Packyard looks again when you open this pack."}
              {news.waiting > 0 && ` ${waitingText(news.waiting)}`}
            </p>
          )}
        </div>
        <div className="buttons">
          <button className="quiet" onClick={() => void openLink(news.link).catch(props.onError)}>
            Open on Modrinth
          </button>
          <button className="quiet" onClick={props.followed.stop}>
            Stop following
          </button>
        </div>
      </div>
      {news.problem && (
        <p role="alert">
          <Problem text={news.problem} />
        </p>
      )}
      {offers.length > 0 && (
        <ul className="list update-list">
          {offers.map((item) => (
            <Offer key={item.project_id} {...props} item={item} />
          ))}
        </ul>
      )}
    </section>
  );
}

function Offer(props: Props & { followed: Followed; item: Item }) {
  const { item } = props;
  const { project_id, kind, title, icon_url } = item;
  const content = useAddContent({ ...props, kind });
  const { busy, job } = content.adding(project_id);
  return (
    <li>
      <Icon url={icon_url} title={title} />
      <div className="what">
        <strong>{title}</strong>
        {job ? (
          <JobProgress job={job} />
        ) : (
          <span>{kinds[kind].title.replace(/s$/, "")}</span>
        )}
      </div>
      <button
        className="quiet"
        aria-label={`Don't offer ${title} again`}
        disabled={busy}
        onClick={() => props.followed.skip([item])}
      >
        No thanks
      </button>
      <button
        className="primary"
        aria-label={`Add ${title}`}
        disabled={busy}
        onClick={() => void content.start({ project_id, title, icon_url })}
      >
        Add
      </button>
      {content.question}
    </li>
  );
}
