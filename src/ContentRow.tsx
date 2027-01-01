import { fileOf } from "./api";
import type { ReactNode } from "react";
import type { Pack, PackFile } from "./api";
import { JobProgress } from "./downloads/DownloadList";
import type { Job } from "./downloads/queue";
import type { Item } from "./favourites/api";
import { Heart } from "./favourites/Heart";
import { Glyph } from "./icons";
import type { Viewing } from "./modPage/ModPage";
import { OpenPage } from "./modPage/OpenPage";
import { Icon } from "./ui";

/** Something on Modrinth, with buttons to add it to a pack or remove it. */
export function ContentRow(props: {
  pack: Pack;
  item: Item;
  description?: string;
  facts: ReactNode;
  /** There is no version for this pack. */
  unavailable?: boolean;
  adding: { busy: boolean; job: Job | undefined };
  onAdd: (onTrial: boolean) => void;
  /** Asks before it removes the file. */
  onRemove: (file: PackFile) => void;
  onOpen: (page: Viewing) => void;
  onError: (error: unknown) => void;
}) {
  const { item, adding } = props;
  const { project_id: project, kind, title, icon_url } = item;
  const file = fileOf(props.pack, project);
  return (
    <li>
      <Icon url={icon_url} title={title} />
      <div className="what">
        <OpenPage title={title} onOpen={() => props.onOpen({ project, kind, title, icon_url })} />
        {props.description !== undefined && (
          <span className="description">{props.description}</span>
        )}
        {adding.job ? (
          <JobProgress job={adding.job} />
        ) : (
          <span>
            {file && (
              <>
                <span className="have">
                  <Glyph name="check" />
                  In your pack
                </span>
                {props.facts && " · "}
              </>
            )}
            {props.facts}
          </span>
        )}
      </div>
      <Heart item={item} onError={props.onError} />
      {file ? (
        <button
          className="remove"
          aria-label={`Remove ${title}`}
          title="Remove"
          onClick={() => props.onRemove(file)}
        >
          <Glyph name="bin" />
        </button>
      ) : (
        <>
          {kind === "mod" && (
            <button
              className="try"
              aria-label={`Try ${title}`}
              disabled={adding.busy || props.unavailable}
              onClick={() => props.onAdd(true)}
            >
              Try
            </button>
          )}
          <button
            className="primary"
            aria-label={`Add ${title}`}
            disabled={adding.busy || props.unavailable}
            onClick={() => props.onAdd(false)}
          >
            {adding.busy ? "Adding…" : "Add"}
          </button>
        </>
      )}
    </li>
  );
}
