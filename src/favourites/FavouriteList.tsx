import type { Notice } from "../App";
import { loaderNames, type Pack, type PackFile } from "../api";
import { ContentRow } from "../ContentRow";
import * as content from "../contentApi";
import type { Viewing } from "../modPage/ModPage";
import { useAddContent } from "../useAddContent";
import type { Item } from "./api";
import { useFavourites } from "./favourites";
import { useFit } from "./start";
import { Problem } from "../ui";

interface Props {
  pack: Pack;
  onChange: (pack: Pack) => void;
  onRemove: (file: PackFile) => void;
  onOpen: (page: Viewing) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

/** Every favourite, to add to a pack. */
export function FavouriteList(props: Props) {
  const { pack } = props;
  const all = useFavourites();
  const { fit, error } = useFit(all, pack.minecraft, pack.loader);
  if (all.length === 0) {
    return (
      <p className="none">
        You have no favourites yet. Press the heart next to a mod, resource pack or shader to keep
        it here.
      </p>
    );
  }
  return (
    <>
      {error && (
        <p className="none" role="alert">
          Packyard couldn't check which of these fit. <Problem text={error} />
        </p>
      )}
      {content.allKinds
        .map((kind) => ({ kind, items: all.filter((f) => f.kind === kind) }))
        .filter(({ items }) => items.length > 0)
        .map(({ kind, items }) => (
          <Group key={kind} {...props} kind={kind} items={items} fit={fit} />
        ))}
    </>
  );
}

function Group(
  props: Props & { kind: content.Kind; items: Item[]; fit: ReadonlySet<string> | null },
) {
  const { pack, kind, items, fit } = props;
  const { adding, start, question } = useAddContent(props);
  const target = `${kind === "mod" ? loaderNames[pack.loader] : "Minecraft"} ${pack.minecraft}`;
  return (
    <section className="content-group">
      <h2>
        {content.kinds[kind].title} <span>{items.length}</span>
      </h2>
      <ul className="list">
        {[...items]
          .sort((a, b) => a.title.localeCompare(b.title))
          .map((item) => {
            const fits = fit?.has(item.project_id);
            const inPack = pack.files.some((f) => f.project_id === item.project_id);
            return (
              <ContentRow
                key={item.project_id}
                {...props}
                item={item}
                facts={
                  !inPack && fits !== undefined && `${fits ? "Works with" : "No version for"} ${target}`
                }
                unavailable={fits === false}
                adding={adding(item.project_id)}
                onAdd={(onTrial) => void start(item, onTrial)}
              />
            );
          })}
      </ul>
      {question}
    </section>
  );
}
