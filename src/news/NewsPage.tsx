import { useEffect, useState } from "react";
import type { Pack } from "../api";
import { openLink } from "../modPage/api";
import * as moveApi from "../moveApi";
import * as api from "./api";
import "./news.css";
import { behind } from "./versions";

const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "long", year: "numeric" });

/** What a check found, in a few words. */
export function ready({ mods }: Pick<moveApi.MoveReport, "mods">) {
  const out = mods.filter((m) => m.fate === "left_out").length;
  if (out === 0) return "Its mods are ready";
  return out === 1 ? "1 mod isn't ready yet" : `${out} mods aren't ready yet`;
}

export function NewsPage(props: {
  packs: Pack[];
  versions: string[];
  onSeen: () => void;
  onOpenPack: (id: string) => void;
  onError: (error: unknown) => void;
}) {
  const { versions, onSeen, onError } = props;
  const [news, setNews] = useState<api.NewsItem[] | null>(null);
  useEffect(() => {
    api.news().then(setNews, (error) => {
      setNews([]);
      onError(error);
    });
  }, [onError]);
  useEffect(onSeen, [onSeen]);

  const newest = versions[0];
  const older = behind(props.packs, versions);
  return (
    <>
      <h1>News</h1>
      {newest && (
        <section aria-label="Newest Minecraft">
          <h2 className="news-heading">Minecraft {newest} is the newest version</h2>
          {older.length === 0 ? (
            <p className="none">No pack of yours is on an older release.</p>
          ) : (
            <ul className="list">
              {older.map((pack) => (
                <PackRow
                  key={pack.id}
                  pack={pack}
                  newest={newest}
                  onOpen={() => props.onOpenPack(pack.id)}
                />
              ))}
            </ul>
          )}
        </section>
      )}
      <h2 className="news-heading">From Mojang</h2>
      {news?.length === 0 && <p className="none">There is no news to show right now.</p>}
      <div className="news-grid">
        {news?.map((item) => (
          <button
            key={item.link + item.title}
            className="card news-item"
            onClick={() => void openLink(item.link).catch(onError)}
          >
            {item.picture && <img src={item.picture} alt="" />}
            <strong>{item.title}</strong>
            <span>{item.text}</span>
            {item.date && <small>{day.format(new Date(item.date))}</small>}
          </button>
        ))}
      </div>
    </>
  );
}

function PackRow({ pack, newest, onOpen }: { pack: Pack; newest: string; onOpen: () => void }) {
  const [state, setState] = useState<"" | "checking" | { text: string }>("");

  async function check() {
    setState("checking");
    try {
      const target = { minecraft: newest, loader: pack.loader };
      setState({ text: ready(await moveApi.checkMove(pack.id, target, () => {})) });
    } catch (error) {
      setState({ text: String(error) });
    }
  }

  return (
    <li>
      <div className="what">
        <strong>{pack.name}</strong>
        <span role="status">
          {typeof state === "object" ? state.text : `Minecraft ${pack.minecraft}`}
        </span>
      </div>
      <button disabled={state !== ""} onClick={() => void check()}>
        {state === "checking" ? "Checking…" : "Check mods"}
      </button>
      <button aria-label={`Open ${pack.name}`} onClick={onOpen}>
        Open
      </button>
    </li>
  );
}
