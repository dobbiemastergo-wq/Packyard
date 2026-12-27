import { type FormEvent, useEffect, useMemo, useState } from "react";
import type { ExpectPack } from "../App";
import * as api from "../api";
import { kinds } from "../contentApi";
import { Glyph } from "../icons";
import { LoaderVersion, useLoaderVersion } from "../LoaderVersion";
import { Icon, Problem, Progress } from "../ui";
import { loaderChoices, useLoaders } from "../useLoaders";
import { type Collection, findCollection } from "./api";
import "./favourites.css";
import { startPack, useFit } from "./start";

/** Turns a collection on Modrinth into a pack. */
export function FromCollection(props: {
  /** A link that the player already gave. */
  link: string;
  versions: string[];
  expectPack: ExpectPack;
}) {
  const [link, setLink] = useState(props.link);
  const [found, setFound] = useState<Collection | null>(null);
  const [error, setError] = useState("");

  // Looks it up as soon as the link is pasted, and ignores answers that arrive too late.
  useEffect(() => {
    setFound(null);
    setError("");
    if (!link.trim()) return;
    let current = true;
    const timer = setTimeout(() => {
      findCollection(link).then(
        (collection) => current && setFound(collection),
        (e) => current && setError(String(e)),
      );
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [link]);

  return (
    <>
      <div className="search">
        <Glyph name="search" />
        <input
          type="search"
          aria-label="Link to a collection"
          placeholder="Paste the link to a collection on Modrinth"
          value={link}
          onChange={(e) => setLink(e.target.value)}
          spellCheck={false}
          autoFocus
        />
      </div>
      {!link.trim() && (
        <p className="none">
          A collection is a list of mods that someone made on Modrinth. Packyard turns it into a
          pack, with everything those mods need.
        </p>
      )}
      {link.trim() && !found && !error && <Progress label="Looking up the collection" step={null} />}
      {error && (
        <p className="none" role="alert">
          <Problem text={error} />
        </p>
      )}
      {found && <ChooseMods key={link} {...props} collection={found} />}
    </>
  );
}

function ChooseMods(props: {
  collection: Collection;
  versions: string[];
  expectPack: ExpectPack;
}) {
  const { collection, versions } = props;
  const { items, suggested } = collection;
  const [name, setName] = useState(collection.name.slice(0, 80));
  const [chosenVersion, setMinecraft] = useState(suggested?.[0] ?? "");
  const minecraft = chosenVersion || versions[0] || "";
  const [picked, setPicked] = useState<api.Loader>(suggested?.[1] ?? "fabric");
  const { loader, exists, checking } = useLoaders(minecraft, picked);
  const [loaderVersion, setLoaderVersion] = useLoaderVersion(minecraft, loader);
  const [off, setOff] = useState<ReadonlySet<string>>(new Set());
  const { fit, error } = useFit(items, minecraft, loader);
  // If it can't be checked, making the pack still leaves out what doesn't fit.
  const fits = (id: string) => (fit ? fit.has(id) : error !== null);
  const chosen = items.filter((i) => fits(i.project_id) && !off.has(i.project_id));
  // What fits comes first, in the same order.
  const sorted = useMemo(
    () => (fit ? [...items].sort((a, b) => +fit.has(b.project_id) - +fit.has(a.project_id)) : items),
    [items, fit],
  );
  const listed = versions.includes(minecraft) || !minecraft ? versions : [minecraft, ...versions];

  function toggle(id: string) {
    const next = new Set(off);
    if (!next.delete(id)) next.add(id);
    setOff(next);
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    startPack(props.expectPack, name, minecraft, loader, chosen, loaderVersion || undefined, {
      id: collection.id,
      name: collection.name,
      // Also the ones left unticked: only what is added later is news.
      seen: items.map((i) => i.project_id),
    });
  }

  if (items.length === 0) {
    return <p className="none">There are no mods, resource packs or shaders in this collection.</p>;
  }
  return (
    <form className="collection" onSubmit={submit}>
      <section className="collection-head">
        <Icon url={collection.icon_url} title={collection.name} />
        <div>
          <h2>{collection.name}</h2>
          <p>{collection.description}</p>
        </div>
      </section>
      <div className="collection-target">
        <label>
          Name
          <input value={name} onChange={(e) => setName(e.target.value)} maxLength={80} />
        </label>
        <label>
          Minecraft version
          <select value={minecraft} onChange={(e) => setMinecraft(e.target.value)}>
            {listed.map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
        <label>
          Mod loader
          <select value={loader} onChange={(e) => setPicked(e.target.value as api.Loader)}>
            {loaderChoices
              .filter((c) => exists(c.loader))
              .map((c) => (
                <option key={c.loader} value={c.loader}>
                  {api.loaderNames[c.loader]}
                </option>
              ))}
          </select>
        </label>
        <LoaderVersion
          minecraft={minecraft}
          loader={loader}
          value={loaderVersion}
          onChange={setLoaderVersion}
        />
        <button className="primary" disabled={checking || (!fit && !error) || !name.trim() || !chosen.length}>
          {fit || error ? `Make pack with ${chosen.length}` : "Checking what fits…"}
        </button>
      </div>
      <p className="collection-fit" role="status">
        {fit &&
          `${fit.size} of ${items.length} work with ${api.loaderNames[loader]} ${minecraft}. What they need is added too.`}
        {error && (
          <Problem
            text={`Packyard couldn't check what fits, so it leaves out what doesn't. ${error}`}
          />
        )}
        {collection.others > 0 &&
          ` ${collection.others === 1 ? "1 other project" : `${collection.others} other projects`} in this collection can't be in a pack.`}
      </p>
      <p className="collection-fit">
        The pack keeps following this collection, and offers you mods that are added to it later.
      </p>
      <ul className="list">
        {sorted.map((item) => {
          const id = item.project_id;
          return (
            <li key={id} className={fit && !fits(id) ? "off" : undefined}>
              <label>
                <input
                  type="checkbox"
                  aria-label={item.title}
                  checked={!off.has(id) && (!fit || fits(id))}
                  disabled={!fits(id)}
                  onChange={() => toggle(id)}
                />
                <Icon url={item.icon_url} title={item.title} />
                <span className="what">
                  <strong>{item.title}</strong>
                  <span>
                    {fit && !fits(id)
                      ? `No version for ${item.kind === "mod" ? api.loaderNames[loader] : "Minecraft"} ${minecraft}`
                      : kinds[item.kind].title.replace(/s$/, "")}
                  </span>
                </span>
              </label>
            </li>
          );
        })}
      </ul>
    </form>
  );
}
