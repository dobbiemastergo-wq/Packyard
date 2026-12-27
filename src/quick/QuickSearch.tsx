import { type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { loaderNames, type Pack, type SearchHit } from "../api";
import * as content from "../contentApi";
import type { FindStart } from "../FindPacks";
import { Glyph } from "../icons";
import { leave } from "../leave";
import { lastPack } from "../lastPack";
import type { Viewing } from "../modPage/ModPage";
import { searchModpacks } from "../packsApi";
import { appSettings, packSettings } from "../settings/settingsList";
import type { SettingsTab } from "../settings/SettingsPage";
import { Icon } from "../ui";
import { find, isCollection, startsWords } from "./find";
import "./quick.css";

/** Somewhere the player can go, or something they can start. */
export interface Place {
  title: string;
  /** Other words that find it. */
  also?: string;
  icon: Parameters<typeof Glyph>[0]["name"];
  go: () => void;
}

interface Entry {
  key: string;
  title: string;
  detail: string;
  picture: ReactNode;
  go: () => void;
}

interface Section {
  title: string;
  entries: Entry[];
}

interface Online {
  /** What was searched for. */
  text: string;
  hits: { hit: SearchHit; kind: content.Kind }[];
  modpacks: SearchHit[];
  error: string | null;
}

const noFilter = { categories: [], sort: null };
/** How many of each kind to show, so that all of it fits on the screen. */
const SHOWN: Record<content.Kind, number> = { mod: 5, resourcepack: 2, shader: 2 };
const MODPACKS = 3;
const PACKS = 5;
const SETTINGS = 5;

interface Props {
  packs: Pack[];
  /** The pack that is open. Without one, mods are looked up for the last one. */
  open: Pack | undefined;
  places: Place[];
  onOpen: (pack: string) => void;
  onPlay: (pack: string) => void;
  onVisit: (pack: string, page: Viewing) => void;
  /** Both by the title of the setting. */
  onPackSetting: (pack: string, title: string) => void;
  onAppSetting: (tab: SettingsTab, title: string) => void;
  onFindPacks: (start: FindStart) => void;
}

/** The button in the bar, and the search that it and Ctrl+K open. */
export function QuickSearch(props: Props) {
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    function onKey(event: globalThis.KeyboardEvent) {
      const isIt = event.ctrlKey && !event.altKey && !event.shiftKey;
      if (!isIt || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      if (event.repeat) return;
      // Whatever another window asks has to be answered first.
      setSearching((now) => !now && !document.querySelector("dialog[open]"));
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <>
      <button className="quick-open" aria-label="Quick search" onClick={() => setSearching(true)}>
        <Glyph name="search" />
        <span>Search</span>
        <kbd>Ctrl K</kbd>
      </button>
      {searching && <Search {...props} onClose={() => setSearching(false)} />}
    </>
  );
}

function Search(props: Props & { onClose: () => void }) {
  const { packs, onClose } = props;
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const target = props.open ?? packs.find((p) => p.id === lastPack()) ?? packs[0];
  const link = isCollection(text);
  const online = useOnline(link ? "" : text.trim(), target);

  useEffect(() => dialog.current?.showModal(), []);
  useLayoutEffect(() => {
    const box = dialog.current!;
    return () => leave(box);
  }, []);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [at]);

  const sections = link
    ? [collection(text, props)]
    : [...onThisPc(text, target, props), ...onModrinth(online, target, props)];
  const shown = sections.filter((section) => section.entries.length > 0);
  const entries = shown.flatMap((section) => section.entries);
  const selected = entries[Math.min(at, entries.length - 1)];

  function choose(entry: Entry | undefined) {
    if (!entry) return;
    onClose();
    entry.go();
  }

  function onKeyDown(event: KeyboardEvent) {
    const now = Math.min(at, entries.length - 1);
    if (event.key === "ArrowDown") setAt((now + 1) % entries.length || 0);
    else if (event.key === "ArrowUp") setAt((now - 1 + entries.length) % entries.length || 0);
    else if (event.key === "Enter" && !event.nativeEvent.isComposing) choose(selected);
    else return;
    event.preventDefault();
  }

  const waiting = !link && text.trim().length > 1 && online?.text !== text.trim();
  return (
    <dialog
      ref={dialog}
      className="quick"
      aria-label="Quick search"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      // Everything inside it is in another element, so this is a click beside it.
      onMouseDown={(e) => e.target === dialog.current && onClose()}
    >
      <div className="quick-box">
        <div className="quick-input">
          <Glyph name="search" />
          <input
            role="combobox"
            aria-label="Quick search"
            aria-expanded
            aria-controls="quick-results"
            aria-activedescendant={selected && `quick-${selected.key}`}
            placeholder="Search packs, mods and pages"
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setAt(0);
            }}
            onKeyDown={onKeyDown}
            spellCheck={false}
            autoFocus
          />
        </div>
        <div className="quick-results" id="quick-results" role="listbox" aria-label="Results" ref={list}>
          {shown.map((section) => (
            <div key={section.title} role="group" aria-label={section.title}>
              <h3 aria-hidden>{section.title}</h3>
              {section.entries.map((entry) => (
                <div
                  key={entry.key}
                  id={`quick-${entry.key}`}
                  className="quick-entry"
                  role="option"
                  aria-selected={entry === selected}
                  onMouseMove={() => setAt(entries.indexOf(entry))}
                  onClick={() => choose(entry)}
                >
                  {entry.picture}
                  <strong>{entry.title}</strong>
                  <span>{entry.detail}</span>
                </div>
              ))}
            </div>
          ))}
          <p className="quick-note" role="status">
            {waiting
              ? "Searching Modrinth…"
              : online?.error
                ? `Packyard couldn't search Modrinth. ${online.error}`
                : entries.length === 0 && "Nothing found."}
          </p>
        </div>
      </div>
    </dialog>
  );
}

const glyph = (name: Place["icon"]) => (
  <span className="quick-glyph">
    <Glyph name={name} />
  </span>
);

function collection(link: string, props: Props): Section {
  return {
    title: "On Modrinth",
    entries: [
      {
        key: "collection",
        title: "Make a pack from this collection",
        detail: "",
        picture: glyph("plus"),
        go: () => props.onFindPacks({ link: link.trim() }),
      },
    ],
  };
}

function onThisPc(text: string, target: Pack | undefined, props: Props): Section[] {
  const { packs, places } = props;
  const search = text.trim();
  // The one the player is busy with comes first.
  const ordered = target ? [target, ...packs.filter((p) => p !== target)] : packs;
  const details = (pack: Pack) => `${loaderNames[pack.loader]} ${pack.minecraft}`;
  const found = find(ordered, search, (p) => p.name).slice(0, PACKS);
  // One is enough, unless the player asks for it.
  const plays = find(ordered, search, (p) => `Play ${p.name}`);
  const playable = plays.slice(0, /^play/i.test(search) ? PACKS : 1);
  const files = target?.files.filter((f) => f.project_id && content.kindOf(f)) ?? [];
  const settings = { title: "Settings", entries: findSettings(search, target, props) };
  // With "ram" the player means the setting, also when a pack is called Framed.
  const names = [...packs.map((p) => p.name), ...files.map((f) => f.title), ...places.map((p) => p.title)];
  const last = names.some((name) => startsWords(name, search));
  return [
    ...(last ? [] : [settings]),
    {
      title: "Your packs",
      entries: [
        ...found.map((pack) => ({
          key: `open-${pack.id}`,
          title: pack.name,
          detail: details(pack),
          picture: glyph("folder"),
          go: () => props.onOpen(pack.id),
        })),
        ...playable.map((pack) => ({
          key: `play-${pack.id}`,
          title: `Play ${pack.name}`,
          detail: details(pack),
          picture: glyph("play"),
          go: () => props.onPlay(pack.id),
        })),
      ],
    },
    {
      title: `In ${target?.name}`,
      entries: search
        ? find(files, search, (f) => f.title)
            .slice(0, PACKS)
            .map((file) => ({
              key: `file-${file.project_id}`,
              title: file.title,
              detail: file.version_number ?? "",
              picture: <Icon url={file.icon_url} title={file.title} />,
              go: () =>
                props.onVisit(target!.id, {
                  project: file.project_id!,
                  kind: content.kindOf(file)!,
                  title: file.title,
                  icon_url: file.icon_url,
                }),
            }))
        : [],
    },
    {
      title: "Go to",
      entries: find(places, search, (p) => `${p.title} ${p.also ?? ""}`).map((place) => ({
        key: `place-${place.title.replaceAll(" ", "-")}`,
        title: place.title,
        detail: "",
        picture: glyph(place.icon),
        go: place.go,
      })),
    },
    ...(last ? [settings] : []),
  ];
}

/** Settings of the pack come before the ones for all packs. */
function findSettings(search: string, target: Pack | undefined, props: Props): Entry[] {
  if (!search) return [];
  const all = [
    ...(target ? packSettings : []).map(({ title, also }) => ({
      key: `pack-setting-${title.replaceAll(" ", "-")}`,
      title,
      also,
      detail: target!.name,
      go: () => props.onPackSetting(target!.id, title),
    })),
    ...appSettings.map(({ title, also, tab }) => ({
      key: `app-setting-${title.replaceAll(" ", "-")}`,
      title,
      also,
      detail: tab === "minecraft" ? "For all packs" : "Packyard",
      go: () => props.onAppSetting(tab, title),
    })),
  ];
  const textOf = (setting: (typeof all)[number]) => `${setting.title} ${setting.also}`;
  return find(all, search, textOf)
    .filter((setting) => startsWords(textOf(setting), search))
    .slice(0, SETTINGS)
    .map(({ also: _, ...setting }) => ({ ...setting, picture: glyph("filter") }));
}

function onModrinth(online: Online | null, target: Pack | undefined, props: Props): Section[] {
  if (!online) return [];
  const have = new Set(target?.files.map((f) => f.project_id));
  return [
    {
      title: `On Modrinth, for ${target?.name}`,
      entries: online.hits
        // Those are in the list of the pack itself.
        .filter(({ hit }) => !have.has(hit.project_id))
        .map(({ hit, kind }) => ({
          key: `hit-${hit.project_id}`,
          title: hit.title,
          detail: hit.description,
          picture: <Icon url={hit.icon_url} title={hit.title} />,
          go: () =>
            props.onVisit(target!.id, {
              project: hit.project_id,
              kind,
              title: hit.title,
              icon_url: hit.icon_url,
            }),
        })),
    },
    {
      title: "Modpacks on Modrinth",
      entries: online.modpacks.map((hit) => ({
        key: `modpack-${hit.project_id}`,
        title: hit.title,
        detail: hit.description,
        picture: <Icon url={hit.icon_url} title={hit.title} />,
        go: () =>
          props.onFindPacks({
            page: {
              project: hit.project_id,
              kind: "modpack",
              title: hit.title,
              icon_url: hit.icon_url,
            },
          }),
      })),
    },
  ];
}

/** Searches shortly after typing stops. The last results stay until there are new ones. */
function useOnline(text: string, target: Pack | undefined) {
  const [online, setOnline] = useState<Online | null>(null);
  const { minecraft, loader } = target ?? {};
  useEffect(() => {
    if (text.length < 2) return setOnline(null);
    let current = true;
    const timer = setTimeout(async () => {
      // Without a mod loader, only resource packs do something.
      const kinds =
        !minecraft || !loader ? [] : loader === "vanilla" ? (["resourcepack"] as const) : content.allKinds;
      try {
        const [modpacks, ...pages] = await Promise.all([
          searchModpacks(text, null, noFilter, 0),
          ...kinds.map((kind) =>
            content.searchContent(kind, text, { minecraft: minecraft!, loader: loader! }, noFilter, 0),
          ),
        ]);
        const hits = pages.flatMap((page, i) =>
          page.hits.slice(0, SHOWN[kinds[i]]).map((hit) => ({ hit, kind: kinds[i] })),
        );
        if (current) setOnline({ text, hits, modpacks: modpacks.hits.slice(0, MODPACKS), error: null });
      } catch (error) {
        if (current) setOnline({ text, hits: [], modpacks: [], error: String(error) });
      }
    }, 250);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text, minecraft, loader]);
  return online;
}
