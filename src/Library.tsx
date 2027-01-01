import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import type { ExpectPack, Notice } from "./App";
import { loaderNames, type Pack } from "./api";
import { kindOf } from "./contentApi";
import { CrashNote } from "./crash/Crash";
import { Cover } from "./Cover";
import { NewPacks } from "./downloads/DownloadList";
import { DropOnPacks } from "./files/DropOnPacks";
import { Landscape } from "./covers/Landscape";
import { looks } from "./covers/looks";
import { duration } from "./history/words";
import { Glyph } from "./icons";
import { lastPack } from "./lastPack";
import * as library from "./library/api";
import { arrange, type Sort, sorts } from "./library/arrange";
import "./library/library.css";
import { PackMenu } from "./library/PackMenu";
import { useWaiting } from "./library/useWaiting";
import { PlayButton } from "./PlayButton";
import { JumpBackIn, usePlaces } from "./worlds/JumpBackIn";

function describe(pack: Pack) {
  const count = pack.files.filter((f) => kindOf(f) === "mod").length;
  const mods = count === 1 ? "1 mod" : `${count} mods`;
  return `${loaderNames[pack.loader]} ${pack.minecraft}, ${mods}`;
}

const SORT = "library-sort";

/** How it was when the player left it, so that nothing jumps when they come back. */
const lastShown = {
  info: null as Record<string, library.PackInfo> | null,
  times: {} as Record<string, number>,
  scrolled: 0,
};

function savedSort(): Sort {
  const saved = localStorage.getItem(SORT);
  return saved && saved in sorts ? (saved as Sort) : "name";
}

/** On packs that have something newer. */
function HasUpdates({ waiting }: { waiting: library.Waiting | null }) {
  if (!waiting?.modpack && !waiting?.files) return null;
  const { modpack, files } = waiting;
  return (
    <span className="has-updates">
      <Glyph name="lift" />
      {modpack ? "New version" : files === 1 ? "1 update" : `${files} updates`}
    </span>
  );
}

export function Library(props: {
  packs: Pack[];
  onOpen: (id: string) => void;
  onCreate: () => void;
  onImport: () => void;
  onFind: () => void;
  onUseCode: () => void;
  onCopied: (pack: Pack) => void;
  onDeleted: (pack: Pack) => void;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
  expectPack: ExpectPack;
}) {
  const { packs, onError } = props;
  const [found, setInfo] = useState(lastShown.info);
  const [text, setText] = useState("");
  const [sort, setSort] = useState(savedSort);
  const waiting = useWaiting(packs);
  const [times, setTimes] = useState(lastShown.times);
  const places = usePlaces(packs, onError);
  const info = found ?? {};

  const refresh = useCallback(async () => {
    try {
      lastShown.info = await library.library();
    } catch (error) {
      onError(error);
    }
    // After a problem the packs still show, without their groups.
    setInfo((now) => lastShown.info ?? now ?? {});
  }, [onError]);
  // Also after a pack was added or copied.
  useEffect(() => void refresh(), [refresh, packs]);
  // Comes later, because it takes a while with many packs. Without it, only the
  // times are missing.
  useEffect(() => {
    const load = () =>
      void library.playTimes().then(
        (now) => {
          lastShown.times = now;
          setTimes(now);
        },
        () => {},
      );
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [packs]);
  // Someone who looked at a pack comes back to the same place in the list.
  useLayoutEffect(() => {
    window.scrollTo(0, lastShown.scrolled);
    return () => void (lastShown.scrolled = window.scrollY);
  }, []);
  const total = packs.reduce((sum, pack) => sum + (times[pack.id] ?? 0), 0);

  const recent = lastPack();
  const featured = packs.find((pack) => pack.id === recent) ?? packs[0];
  const groups = arrange(packs, info, text, sort, times);
  const names = Object.values(info).flatMap((i) => i.group ?? []);
  const menu = (pack: Pack) => (
    <PackMenu
      pack={pack}
      info={info[pack.id]}
      groups={[...new Set(names)].sort()}
      canPin={packs.length > 1}
      onPinned={() => void refresh()}
      onCopied={props.onCopied}
      onGrouped={() => void refresh()}
      onDeleted={() => props.onDeleted(pack)}
      onError={onError}
      onChange={props.onChange}
      onNotice={props.onNotice}
      expectPack={props.expectPack}
    />
  );

  const buttons = (
    <div className="buttons">
      <button className="quiet" onClick={props.onImport}>
        <Glyph name="import" />
        Import a pack
      </button>
      <button className="quiet" onClick={props.onUseCode}>
        <Glyph name="share" />
        Use a code
      </button>
      <button onClick={props.onCreate}>
        <Glyph name="plus" />
        New pack
      </button>
      <button className={featured ? "" : "primary"} onClick={props.onFind}>
        <Glyph name="search" />
        Find packs
      </button>
    </div>
  );

  if (!featured) {
    return (
      <>
        <section className="hero">
          <div className="hero-art">
            <Landscape look={looks[0]} seed="first pack" />
          </div>
          <div className="feature-body">
            <div>
              <h1>No packs yet</h1>
              <p>Find one on Modrinth, bring yours over from another launcher, or start a new one.</p>
            </div>
            {buttons}
          </div>
        </section>
        <NewPacks />
      </>
    );
  }

  // One pack is the banner itself, which then says that it is yours.
  const alone = packs.length === 1;
  const heading = (
    <div className="heading">
      <div>
        <h2>Your packs</h2>
        {total >= 60 && <p className="total-time">Played for {duration(total)} in total</p>}
      </div>
      {buttons}
    </div>
  );

  return (
    <>
      <section className="hero" data-pack={featured.id}>
        <div className="hero-art">
          <Cover id={featured.id} />
        </div>
        <div className="feature-body">
          <div>
            {alone && <h2>Your pack</h2>}
            <h1>{featured.name}</h1>
            <p>
              {describe(featured)}
              {alone && total >= 60 && ` · Played for ${duration(total)}`}
            </p>
          </div>
          <div className="buttons">
            {menu(featured)}
            <button className="big" onClick={() => props.onOpen(featured.id)}>
              Open pack
            </button>
            <PlayButton pack={featured} onNotice={props.onNotice} onError={props.onError} />
          </div>
        </div>
      </section>
      <CrashNote
        key={featured.id}
        pack={featured}
        onOpen={() => props.onOpen(featured.id)}
        onError={onError}
      />
      {alone && (
        <>
          <div className="heading">{buttons}</div>
          <NewPacks />
        </>
      )}
      {/* What is above the packs, and their groups, would otherwise move them after they show. */}
      {found && places && (
        <>
          <JumpBackIn packs={packs} places={places} onNotice={props.onNotice} onError={props.onError} />
          {!alone && (
            <>
              {heading}
              <NewPacks />
              <div className="search-row">
                <div className="search">
                  <Glyph name="search" />
                  <input
                    type="search"
                    aria-label="Search your packs"
                    placeholder="Search your packs"
                    value={text}
                    onChange={(e) => setText(e.target.value)}
                  />
                </div>
                <select
                  aria-label="Sort packs by"
                  value={sort}
                  onChange={(e) => {
                    localStorage.setItem(SORT, e.target.value);
                    setSort(e.target.value as Sort);
                  }}
                >
                  {Object.entries(sorts).map(([key, label]) => (
                    <option key={key} value={key}>
                      {label}
                    </option>
                  ))}
                </select>
              </div>
              {groups.length === 0 && <p className="none">No pack matches “{text.trim()}”.</p>}
            </>
          )}
          {!alone &&
            groups.map((group) => (
              <section className="pack-group" key={group.pinned ? "pinned packs" : `group ${group.name}`}>
                {(group.name || groups.length > 1) && (
                  <h3>
                    {group.name || "Other packs"} <span>{group.packs.length}</span>
                  </h3>
                )}
                <div className="grid">
                  {group.packs.map((pack) => (
                    <div className="pack-card" key={pack.id} data-pack={pack.id}>
                      <button className="card" onClick={() => props.onOpen(pack.id)}>
                        <Cover id={pack.id} />
                        <strong>{pack.name}</strong>
                        <span>{describe(pack)}</span>
                        {sort === "time" && (
                          <span>
                            {times[pack.id] ? `Played for ${duration(times[pack.id])}` : "Not played yet"}
                          </span>
                        )}
                        <HasUpdates waiting={waiting(pack)} />
                      </button>
                      {menu(pack)}
                      <PlayButton
                        small
                        pack={pack}
                        onNotice={props.onNotice}
                        onError={props.onError}
                      />
                    </div>
                  ))}
                </div>
              </section>
            ))}
        </>
      )}
      <DropOnPacks
        packs={packs}
        onChange={props.onChange}
        onOpen={props.onOpen}
        onNotice={props.onNotice}
        onError={onError}
      />
    </>
  );
}
