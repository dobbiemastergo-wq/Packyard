import { useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack, PackFile } from "../api";
import { ContentRow } from "../ContentRow";
import { type Kind, kinds } from "../contentApi";
import type { Item } from "../favourites/api";
import { useFit } from "../favourites/start";
import { Glyph } from "../icons";
import { Icon, Problem } from "../ui";
import { useAddContent } from "../useAddContent";
import * as api from "./api";
import "./modPage.css";
import { OpenPage } from "./OpenPage";
import type { Destination } from "./pages";
import { pictureAddress } from "./pictures";

const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const order: api.PageKind[] = ["mod", "modpack", "resourcepack", "shader"];
const titles = {
  modpack: "Modpacks",
  mod: kinds.mod.title,
  resourcepack: kinds.resourcepack.title,
  shader: kinds.shader.title,
};
const facts = (made: Made) => `${count.format(made.downloads)} downloads`;

type Made = api.Maker["projects"][number];

/** What is needed to add things from the page to a pack. */
interface InPack {
  pack: Pack;
  onChange: (pack: Pack) => void;
  /** Asks before it removes the file. */
  onRemove: (file: PackFile) => void;
  onNotice: (notice: Notice) => void;
}

/** Everything that one person or group made. */
export function MakerPage(props: {
  maker: api.MakerRef;
  /** Where the button to go back leads. */
  back: string;
  onBack: () => void;
  onGo: (to: Destination) => void;
  /** When the page was opened from a pack. */
  inPack?: InPack;
  onError: (error: unknown) => void;
}) {
  const { onError, onGo, inPack } = props;
  const { kind, id } = props.maker;
  const [maker, setMaker] = useState<api.Maker | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let current = true;
    api.findMaker(kind, id).then(
      (found) => current && setMaker(found),
      (e) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [kind, id]);

  const name = maker?.name ?? props.maker.name;
  const total = maker?.projects.reduce((sum, p) => sum + p.downloads, 0) ?? 0;
  const groups = order
    .map((kind) => ({ kind, all: maker?.projects.filter((p) => p.kind === kind) ?? [] }))
    .filter(({ all }) => all.length > 0);

  return (
    <div className="mod-page">
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        {props.back}
      </button>
      <section className="mod-head maker-head">
        <Icon url={pictureAddress(maker?.icon_url ?? props.maker.icon_url)} title={name} />
        <div className="mod-about">
          <h1>{name}</h1>
          <p>{maker?.about}</p>
          <p className="facts">{maker && `${count.format(total)} downloads in total`}</p>
        </div>
        <button
          onClick={() => void api.openLink(`https://modrinth.com/${kind}/${id}`).catch(onError)}
        >
          Open on Modrinth
        </button>
      </section>
      {error ? (
        <p className="none" role="alert">
          <Problem text={error} />
        </p>
      ) : (
        !maker && <p className="none">Loading…</p>
      )}
      {maker && groups.length === 0 && <p className="none">There is nothing here for a pack.</p>}
      {groups.map(({ kind, all }) => (
        <section key={kind} className="content-group">
          <h2>
            {titles[kind]} <span>{all.length}</span>
          </h2>
          {inPack && kind !== "modpack" ? (
            <ForPack {...inPack} kind={kind} all={all} onGo={onGo} onError={onError} />
          ) : (
            <ul className="list">
              {all.map((made) => (
                <li key={made.project_id}>
                  <Icon url={made.icon_url} title={made.title} />
                  <div className="what">
                    <OpenPage
                      title={made.title}
                      onOpen={() => onGo({ ...made, project: made.project_id })}
                    />
                    <span className="description">{made.description}</span>
                    <span>{facts(made)}</span>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      ))}
      {maker && maker.others > 0 && (
        <p className="none">
          {maker.others === 1 ? "1 more project" : `${maker.others} more projects`} can't be in a
          pack, such as a server plugin. Open the page on Modrinth to see{" "}
          {maker.others === 1 ? "it" : "them"}.
        </p>
      )}
    </div>
  );
}

/** The ones of one kind, with buttons to add them to the pack. */
function ForPack(
  props: InPack & {
    kind: Kind;
    all: Made[];
    onGo: (to: Destination) => void;
    onError: (error: unknown) => void;
  },
) {
  const { pack, kind, all } = props;
  const items: Item[] = all.map(({ project_id, title, icon_url }) => ({
    project_id,
    kind,
    title,
    icon_url,
  }));
  const { fit } = useFit(items, pack.minecraft, pack.loader);
  const { adding, start, question } = useAddContent(props);
  return (
    <>
      <ul className="list">
        {all.map((made, i) => {
          const unavailable = fit !== null && !fit.has(made.project_id);
          return (
            <ContentRow
              key={made.project_id}
              {...props}
              item={items[i]}
              description={made.description}
              facts={`${facts(made)}${unavailable ? " · No version for this pack" : ""}`}
              unavailable={unavailable}
              adding={adding(made.project_id)}
              onAdd={(onTrial) => void start(items[i], onTrial)}
              onOpen={props.onGo}
            />
          );
        })}
      </ul>
      {question}
    </>
  );
}
