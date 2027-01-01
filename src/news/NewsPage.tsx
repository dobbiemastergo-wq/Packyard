import { useEffect, useState } from "react";
import type { Pack } from "../api";
import { openLink } from "../modPage/api";
import * as moveApi from "../moveApi";
import * as api from "./api";
import "./news.css";
import { behind } from "./versions";

/** The news above the row of packs: one line of it in a normal window. */
const FIRST = 3;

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
  const card = (item: api.NewsItem) => (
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
  );
  return (
    <>
      <h1>News</h1>
      <h2 className="news-heading">From Mojang</h2>
      {news?.length === 0 && <p className="none">There is no news to show right now.</p>}
      <div className="news-grid">{news?.slice(0, FIRST).map(card)}</div>
      {newest && (
        <section aria-label="Newest Minecraft">
          <h2 className="news-heading">
            {older.length === 0
              ? `Minecraft ${newest} is the newest version`
              : `Minecraft ${newest} is out. Are your packs ready?`}
          </h2>
          {older.length === 0 ? (
            <p className="none">No pack of yours is on an older release.</p>
          ) : (
            <ul className="news-packs">
              {older.map((pack) => (
                <PackCheck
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
      {news && news.length > FIRST && (
        <div className="news-grid news-more">{news.slice(FIRST).map(card)}</div>
      )}
    </>
  );
}

/** One pack in the row. It checks the pack's mods, and then opens the pack. */
function PackCheck({ pack, newest, onOpen }: { pack: Pack; newest: string; onOpen: () => void }) {
  const [state, setState] = useState<"" | "checking" | { text: string }>("");

  async function check() {
    setState("checking");
    try {
      const target = { minecraft: newest, loader: pack.loader };
      setState({ text: ready(await moveApi.checkMove(pack.id, target, {}, () => {})) });
    } catch (error) {
      setState({ text: String(error) });
    }
  }

  const done = typeof state === "object";
  return (
    <li>
      <button
        title={done ? `Open ${pack.name}` : `Now on Minecraft ${pack.minecraft}`}
        disabled={state === "checking"}
        onClick={() => (done ? onOpen() : void check())}
      >
        {/* One piece of text, or the button's gap goes between its parts. */}
        <span>
          {pack.name} ·{" "}
          <span role="status">
            {done ? state.text : state === "checking" ? "checking…" : "check mods"}
          </span>
        </span>
      </button>
    </li>
  );
}
