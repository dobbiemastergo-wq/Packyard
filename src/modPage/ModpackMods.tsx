import { useEffect, useState } from "react";
import { kinds } from "../contentApi";
import { Glyph } from "../icons";
import { Icon, Problem } from "../ui";
import * as api from "./api";
import type { Destination } from "./pages";

type Item = api.ModpackContents["items"][number];

const groups: { title: string; has: (item: Item) => boolean }[] = [
  { title: kinds.mod.title, has: (item) => item.kind === "mod" },
  { title: kinds.resourcepack.title, has: (item) => item.kind === "resourcepack" },
  { title: kinds.shader.title, has: (item) => item.kind === "shader" },
  { title: "Other", has: (item) => item.kind === null || item.kind === "modpack" },
];

/** Everything that a version of a modpack comes with. */
export function ModpackMods(props: {
  version: api.ModpackVersion;
  onGo: (to: Destination) => void;
  onLink: (link: string) => void;
}) {
  const { version } = props;
  const [contents, setContents] = useState<api.ModpackContents | null>(null);
  const [error, setError] = useState("");
  const [text, setText] = useState("");

  useEffect(() => {
    let current = true;
    api.modpackContents(version.id).then(
      (found) => current && setContents(found),
      (e) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [version.id]);

  if (error) {
    return (
      <p className="none" role="alert">
        <Problem text={error} />
      </p>
    );
  }
  if (!contents) return <p className="none">Loading…</p>;
  const { items, elsewhere } = contents;
  if (items.length + elsewhere.length === 0) {
    return <p className="none">Modrinth doesn't know what is in version {version.version_number}.</p>;
  }
  const search = text.trim().toLowerCase();
  const matches = (title: string) => title.toLowerCase().includes(search);
  const shown = groups
    .map(({ title, has }) => ({ title, all: items.filter((i) => has(i) && matches(i.title)) }))
    .filter(({ all }) => all.length > 0);
  const files = elsewhere.filter(matches);

  return (
    <>
      <div className="search">
        <Glyph name="search" />
        <input
          type="search"
          aria-label="Search this modpack"
          placeholder={`Search what is in version ${version.version_number}`}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
      </div>
      {shown.length + files.length === 0 && <p className="none">Nothing in it matches.</p>}
      {shown.map(({ title, all }) => (
        <section key={title} className="content-group">
          <h2>
            {title} <span>{all.length}</span>
          </h2>
          <ul className="contained">
            {all.map((item) => (
              <li key={item.project}>
                <button
                  onClick={() =>
                    item.kind
                      ? props.onGo({ ...item, kind: item.kind })
                      : props.onLink(`https://modrinth.com/project/${item.project}`)
                  }
                >
                  <Icon url={item.icon_url} title={item.title} />
                  <span>{item.title}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {files.length > 0 && (
        <section className="content-group">
          <h2>
            Not on Modrinth <span>{files.length}</span>
          </h2>
          <ul className="contained files">
            {files.map((name) => (
              <li key={name}>{name}</li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}
