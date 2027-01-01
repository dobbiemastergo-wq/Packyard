import { fileOf } from "../api";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { isOn, type Kind } from "../contentApi";
import { Glyph } from "../icons";
import { Icon } from "../ui";
import { useAddContent } from "../useAddContent";
import * as api from "./api";
import { fold, type Group } from "./fold";
import { arrange, bringsAlong, card, isDrawn, missingFrom, neededFor, optionalFor } from "./layout";

interface Props {
  pack: Pack;
  project: string;
  kind: Kind;
  title: string;
  onOpen: (project: api.Related) => void;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

/** What a mod needs, what that needs in turn, and what else it says about other mods. */
export function Dependencies(props: Props) {
  const { pack, project, kind, title, onError } = props;
  const [map, setMap] = useState<api.DependencyMap | null>(null);
  const [failed, setFailed] = useState(false);
  // It goes by the versions in the pack, so it can change with those.
  useEffect(() => {
    let current = true;
    setFailed(false);
    api.dependencyMap(pack.id, project, kind).then(
      (found) => current && setMap(found),
      (error) => {
        if (!current) return;
        setFailed(true);
        onError(error);
      },
    );
    return () => {
      current = false;
    };
  }, [pack.id, pack.files, project, kind, onError]);

  if (!map) {
    return <p className="none">{failed ? "This couldn't be loaded." : "Making the map…"}</p>;
  }
  const from = map.projects[0]?.id;
  const clashesWith = (id: string) =>
    map.links.some((l) => l.from === from && l.to === id && l.kind === "incompatible");
  const clashes = map.projects.filter((p) => p.available && clashesWith(p.id));
  const hasMap = map.links.some(isDrawn);
  return (
    <div className="dependencies">
      <section className="mod-panel">
        <h2>What it needs</h2>
        {hasMap ? (
          <>
            <p className="map-key">
              <span>
                <i /> Needed, added for you
              </span>
              <span>
                <i className="optional" /> Optional, not added unless you choose it
              </span>
              {map.links.some((l) => l.kind === "embedded") && (
                <span>
                  <i className="embedded" /> Already inside the mod
                </span>
              )}
            </p>
            <Map {...props} map={map} />
          </>
        ) : (
          map.elsewhere.length === 0 && <p>{title} works without any other mods.</p>
        )}
        {map.elsewhere.length > 0 && (
          <p>It also needs {map.elsewhere.join(" and ")}, which isn't on Modrinth.</p>
        )}
      </section>
      {clashes.length > 0 && (
        <section className="mod-panel">
          <h2>Doesn't work with</h2>
          <Clashes {...props} all={clashes} />
        </section>
      )}
    </div>
  );
}

function Map(props: Props & { map: api.DependencyMap }) {
  const { map, pack } = props;
  const needed = useMemo(() => neededFor(map), [map]);
  const [pointed, setLit] = useState<string | null>(null);
  const start = map.projects[0].id;
  const optional = useMemo(() => optionalFor(map), [map]);
  const inPack = (id: string) => fileOf(pack, id);
  const missing = missingFrom(map, (id) => {
    const file = inPack(id);
    return file !== undefined && isOn(file);
  });
  const missingIds = [...missing.keys()].join(" ");
  const { groups, places, lines, width, height } = useMemo(() => {
    const kept = missingIds.split(" ");
    const { map: smaller, groups } = fold(map, (id) => kept.includes(id));
    return { groups, ...arrange(smaller) };
  }, [map, missingIds]);
  // One that is only in the list below has nothing to light up on the map.
  const lit = pointed && places.has(pointed) ? pointed : null;
  const [open, setOpen] = useState<string | null>(null);
  const opened = groups.find((g) => g.id === open);
  const { scroll, zoom } = useZoom(width);
  const titleOf = (id?: string) => map.projects.find((p) => p.id === id)?.title;
  // What an optional one needs is only added together with that one.
  const comesAlong = (l: api.Link) => l.kind === "required" && needed.has(l.from);
  const look = (l: api.Link) => {
    if (l.kind === "embedded") return "embedded";
    return comesAlong(l) ? "required" : "optional";
  };
  const touches = (l: api.Link) => l.from === lit || l.to === lit;
  const near = new Set(lines.filter(touches).flatMap((l) => [l.from, l.to]));

  const isChoice = (p: api.Related) =>
    map.links.some((l) => l.from === start && l.to === p.id && l.kind === "optional");

  function state(p: api.Related): [string, keyof typeof glyphs | null] {
    const file = inPack(p.id);
    const owner = missing.get(p.id);
    if (file && isOn(file)) return ["In your pack", "good"];
    if (file) return ["Switched off", owner ? "bad" : null];
    if (p.id === start) return ["This one", null];
    if (!p.available) return ["No version for this pack", null];
    if (owner) return ["Missing", "bad"];
    if (needed.has(p.id)) return ["Comes along", null];
    if (isChoice(p)) return ["Optional", null];
    const holder = map.links.findLast((l) => l.to === p.id && l.kind === "embedded");
    if (holder) return [`Inside ${titleOf(holder.from)}`, null];
    return [`Comes with ${titleOf(optional.get(p.id))}`, null];
  }

  function mod(p: api.Related, note?: string) {
    const [text, mark] = state(p);
    const owner = missing.get(p.id);
    const isWanted = owner !== undefined || isChoice(p);
    const canAdd = !inPack(p.id) && p.available && p.kind && isWanted;
    return (
      <>
        <button
          className="map-card"
          disabled={p.id === start || !p.has_page}
          title={owner ? `${titleOf(owner)} needs ${p.title}` : `${p.title}: ${note ?? text}`}
          onFocus={() => setLit(p.id)}
          onBlur={() => setLit(null)}
          onClick={() => props.onOpen(p)}
        >
          <Icon url={p.icon_url} title={p.title} />
          <span>
            <strong>{p.title}</strong>
            <small className={mark ?? ""}>
              {mark && <Glyph name={glyphs[mark]} />}
              <span>{note ?? text}</span>
            </small>
          </span>
        </button>
        {canAdd && <Add {...props} related={p} kind={p.kind!} />}
      </>
    );
  }

  function group(g: Group) {
    const pictures = g.members.filter((p) => p.icon_url).slice(0, 4);
    return (
      <button
        className="map-card"
        aria-expanded={g === opened}
        onFocus={() => setLit(g.id)}
        onBlur={() => setLit(null)}
        onClick={() => setOpen(g === opened ? null : g.id)}
      >
        <span className="icon pile">
          {(pictures.length ? pictures : g.members.slice(0, 4)).map((p) => (
            <Icon key={p.id} url={p.icon_url} title={p.title} />
          ))}
        </span>
        <span>
          <strong>{groupTitle(g)}</strong>
          <small>
            <span>{g === opened ? "Shown below" : "Show them"}</span>
          </small>
        </span>
      </button>
    );
  }

  /** What an optional one brings along isn't on the map when it is in a group. */
  function noteFor(p: api.Related) {
    if (state(p)[0] !== "Optional") return undefined;
    const brings = bringsAlong(map, p.id).filter((id) => !needed.has(id) && !inPack(id));
    if (brings.length === 0) return undefined;
    return `Brings ${brings.length === 1 ? titleOf(brings[0]) : `${brings.length} more`}`;
  }

  const cards: [string, ReactNode][] = [
    ...map.projects.map((p): [string, ReactNode] => [p.id, places.has(p.id) && mod(p)]),
    ...groups.map((g): [string, ReactNode] => [g.id, group(g)]),
  ];
  return (
    <>
      <div className="map-scroll" ref={scroll}>
        <div className={`map ${lit ? "lit" : ""}`} style={{ width, height: height + 14, zoom }}>
          <svg width={width} height={height + 14} aria-hidden>
            {lines.map((l) => (
              <path
                key={`${l.from} ${l.to} ${l.kind}`}
                className={`${look(l)} ${touches(l) ? "near" : ""}`}
                d={l.path}
              />
            ))}
          </svg>
          <ul>
            {cards.map(([id, content]) => {
              const place = places.get(id);
              if (!place) return null;
              return (
                <li
                  key={id}
                  className={`${id === start ? "start" : ""} ${near.has(id) ? "near" : ""}`}
                  style={{ left: place.x, top: place.y, width: card.width, height: card.height }}
                  onPointerEnter={() => setLit(id)}
                  onPointerLeave={() => setLit(null)}
                >
                  {content}
                </li>
              );
            })}
          </ul>
        </div>
      </div>
      {opened && (
        <section className="map-group" key={opened.id} ref={showIt}>
          <h3>{groupTitle(opened)}</h3>
          <ul>
            {[...opened.members]
              .sort((a, b) => Number(b.available) - Number(a.available))
              .map((p) => (
                <li key={p.id} style={{ height: card.height }}>
                  {mod(p, noteFor(p))}
                </li>
              ))}
          </ul>
        </section>
      )}
    </>
  );
}

const showIt = (part: HTMLElement | null) => part?.scrollIntoView({ block: "nearest" });

function groupTitle({ kind, members }: Group) {
  if (kind === "optional") return `${members.length} optional mods`;
  return kind === "embedded" ? `${members.length} mods inside` : `${members.length} needed mods`;
}

/** Makes a map that is too wide somewhat smaller, as long as it can still be read. */
function useZoom(width: number) {
  const scroll = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(Infinity);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) => setRoom(entry.contentRect.width));
    observer.observe(scroll.current!);
    return () => observer.disconnect();
  }, []);
  return { scroll, zoom: Math.min(1, Math.max(0.8, room / width)) };
}

const glyphs = { good: "check", bad: "warning" } as const;

function Add(props: Props & { related: api.Related; kind: Kind }) {
  const { related } = props;
  const { adding, start, question } = useAddContent(props);
  const { busy } = adding(related.id);
  const { id, title, icon_url } = related;
  return (
    <>
      <button
        className="map-add"
        aria-label={busy ? `Adding ${title}` : `Add ${title}`}
        title={busy ? "Adding…" : "Add to pack"}
        disabled={busy}
        onClick={() => void start({ project_id: id, title, icon_url })}
      >
        <Glyph name={busy ? "more" : "plus"} />
      </button>
      {question}
    </>
  );
}

function Clashes(props: Props & { all: api.Related[] }) {
  return (
    <ul className="others">
      {props.all.map((p) => {
        const isIn = [fileOf(props.pack, p.id)].some((f) => f !== undefined && isOn(f));
        return (
          <li key={p.id}>
            <button onClick={() => props.onOpen(p)}>
              <Icon url={p.icon_url} title={p.title} />
              {p.title}
              {isIn && (
                <small className="bad">
                  <Glyph name="warning" />
                  In your pack
                </small>
              )}
            </button>
          </li>
        );
      })}
    </ul>
  );
}
